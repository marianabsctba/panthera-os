//! Placa de som AC97: microfone e alto-falante.
//!
//! A placa lê e grava a memória sozinha (DMA). Por isso ela só tem permissão para isso enquanto
//! há som, e só conhece os endereços dos blocos fixos daqui.
use core::cell::UnsafeCell;
use core::ptr;

use crate::cpu::{escrever_porta, escrever_porta16, escrever_porta32, ler_porta, ler_porta16, ler_porta32};

/// Blocos da roda que a placa percorre.
const BLOCOS: usize = 32;
/// Amostras de um canal em cada bloco: 64 ms.
pub const AMOSTRAS: usize = 1024;
/// Esquerda e direita.
const VALORES: usize = AMOSTRAS * 2;
/// Pulsos de 5 ms sem nenhum bloco pronto antes de desistir da placa.
const PACIENCIA: u64 = 600;

// Registros dos canais de DMA, a partir do começo de cada canal.
const LISTA: u16 = 0x00;
const ATUAL: u16 = 0x04;
const ULTIMO: u16 = 0x05;
const ESTADO: u16 = 0x06;
const CONTROLE: u16 = 0x0B;
const PARADO: u16 = 1;
const LIGAR: u8 = 1;
const REINICIAR: u8 = 2;

const COMANDO: u32 = 0x04;
/// Atender às portas, sem acesso próprio à memória.
const SO_PORTAS: u32 = 1;
const COM_DMA: u32 = 1 | 1 << 2;

#[repr(C, align(4096))]
struct Memoria {
    lista: [[u32; 2]; BLOCOS],
    blocos: [[i16; VALORES]; BLOCOS],
}

struct Compartilhada(UnsafeCell<Memoria>);
// SAFETY: há uma só `Placa`, e só ela acessa a memória, sempre por ponteiros voláteis.
unsafe impl Sync for Compartilhada {}
static MEMORIA: Compartilhada = Compartilhada(UnsafeCell::new(Memoria { lista: [[0; 2]; BLOCOS], blocos: [[0; VALORES]; BLOCOS] }));

#[derive(Clone, Copy, PartialEq, Eq)]
pub enum Canal {
    Microfone = 0x00,
    AltoFalante = 0x10,
}

pub struct Placa {
    /// Endereço na configuração PCI.
    pci: u32,
    misturador: u16,
    dma: u16,
    /// Canal ligado agora.
    canal: Option<Canal>,
    /// Próximo bloco a colher ou a encher.
    proximo: usize,
    /// Quando um bloco ficou pronto pela última vez.
    ultimo_sinal: u64,
}

fn configuracao(dispositivo: u32, registro: u32) -> u32 {
    // SAFETY: as portas de configuração PCI são usadas só por este módulo.
    unsafe {
        escrever_porta32(0xCF8, 1 << 31 | dispositivo << 8 | registro);
        ler_porta32(0xCFC)
    }
}

fn configurar(dispositivo: u32, registro: u32, valor: u32) {
    // SAFETY: idem. Só a placa de som encontrada é configurada.
    unsafe {
        escrever_porta32(0xCF8, 1 << 31 | dispositivo << 8 | registro);
        escrever_porta32(0xCFC, valor);
    }
}

fn bloco(i: usize) -> *mut i16 {
    // SAFETY: só calcula o endereço, dentro da memória da placa.
    unsafe { (&raw mut (*MEMORIA.0.get()).blocos[i]).cast() }
}

impl Placa {
    /// Procura a placa no barramento principal. Só pode ser chamada uma vez.
    pub fn procurar() -> Option<Self> {
        const AC97: u32 = 0x2415_8086;
        let pci = (0..256).find(|d| configuracao(*d, 0) == AC97)?;
        let porta = |registro| match configuracao(pci, registro) {
            // O bit mais baixo diz que é um endereço de porta.
            v if v & 1 == 1 && (0x100..0x1_0000).contains(&(v & !3)) => Some((v & !3) as u16),
            _ => None,
        };
        let p = Self { pci, misturador: porta(0x10)?, dma: porta(0x14)?, canal: None, proximo: 0, ultimo_sinal: 0 };
        let memoria = MEMORIA.0.get() as u64;
        if memoria + size_of::<Memoria>() as u64 > 1 << 32 {
            return None;
        }
        configurar(pci, COMANDO, SO_PORTAS);
        // SAFETY: as portas são da placa encontrada, e só este módulo as usa.
        unsafe {
            escrever_porta32(p.dma + 0x2C, 2);
            // Volume cheio, sem mudo, e microfone como entrada.
            for (registro, valor) in [(0x00, 0), (0x02, 0), (0x18, 0x0808), (0x0E, 0x0008), (0x1A, 0), (0x1C, 0)] {
                escrever_porta16(p.misturador + registro, valor);
            }
            let extras = ler_porta16(p.misturador + 0x2A);
            escrever_porta16(p.misturador + 0x2A, extras | 1);
        }
        Some(p)
    }

    pub fn parada(&self) -> bool {
        self.canal.is_none()
    }

    fn porta(&self, registro: u16) -> u16 {
        self.dma + self.canal.map_or(0, |c| c as u16) + registro
    }

    /// Liga um canal. No alto-falante, `encher` já prepara os primeiros blocos.
    pub fn ligar(&mut self, canal: Canal, agora: u64) -> bool {
        self.parar();
        self.canal = Some(canal);
        self.proximo = 0;
        self.ultimo_sinal = agora;
        for i in 0..BLOCOS {
            // SAFETY: a placa está parada, e o endereço foi conferido em `procurar`.
            unsafe {
                (&raw mut (*MEMORIA.0.get()).lista[i]).write_volatile([bloco(i) as u32, VALORES as u32]);
            }
        }
        let taxa = match canal {
            Canal::Microfone => 0x32,
            Canal::AltoFalante => 0x2C,
        };
        // SAFETY: as portas são da placa, e só este módulo as usa.
        let aceitou = unsafe {
            escrever_porta16(self.misturador + taxa, voz::TAXA as u16);
            escrever_porta(self.porta(CONTROLE), REINICIAR);
            escrever_porta32(self.porta(LISTA), MEMORIA.0.get() as u32);
            escrever_porta(self.porta(ULTIMO), BLOCOS as u8 - 1);
            ler_porta16(self.misturador + taxa) == voz::TAXA as u16
        };
        if !aceitou {
            self.parar();
            return false;
        }
        configurar(self.pci, COMANDO, COM_DMA);
        if canal == Canal::Microfone {
            self.andar();
        }
        true
    }

    /// Manda a placa começar.
    pub fn andar(&self) {
        // SAFETY: as portas são da placa, e a lista aponta só para os blocos daqui.
        unsafe { escrever_porta(self.porta(CONTROLE), LIGAR) };
    }

    /// Desliga o canal, tira da placa o acesso à memória e apaga o que ficou nela.
    pub fn parar(&mut self) {
        if self.canal.is_some() {
            // SAFETY: as portas são da placa.
            unsafe {
                escrever_porta(self.porta(CONTROLE), 0);
                escrever_porta(self.porta(CONTROLE), REINICIAR);
            }
        }
        configurar(self.pci, COMANDO, SO_PORTAS);
        self.canal = None;
        (0..BLOCOS).for_each(apagar);
    }

    fn atual(&self) -> usize {
        // SAFETY: as portas são da placa.
        unsafe { ler_porta(self.porta(ATUAL)) as usize % BLOCOS }
    }

    /// Diz se a placa deixou de responder.
    pub fn sumiu(&self, agora: u64) -> bool {
        agora - self.ultimo_sinal > PACIENCIA
    }

    /// Tira um bloco do microfone, com os dois lados somados em um. `false` se não há bloco pronto.
    pub fn colher(&mut self, destino: &mut [i16; AMOSTRAS], agora: u64) -> bool {
        if self.canal != Some(Canal::Microfone) || self.atual() == self.proximo {
            return false;
        }
        let origem = bloco(self.proximo);
        for (i, a) in destino.iter_mut().enumerate() {
            // SAFETY: dentro do bloco, que a placa já terminou de gravar.
            let (e, d) = unsafe { (origem.add(i * 2).read_volatile(), origem.add(i * 2 + 1).read_volatile()) };
            *a = ((e as i32 + d as i32) / 2) as i16;
        }
        apagar(self.proximo);
        // SAFETY: as portas são da placa. O bloco volta para a roda, e ela não alcança o próximo
        // que falta colher.
        unsafe { escrever_porta(self.porta(ULTIMO), self.proximo as u8) };
        self.proximo = (self.proximo + 1) % BLOCOS;
        self.ultimo_sinal = agora;
        true
    }

    /// Diz se cabe mais um bloco no alto-falante. Um fica sempre vago, para a placa nunca alcançar
    /// o que está sendo escrito.
    pub fn cabe(&self) -> bool {
        self.canal == Some(Canal::AltoFalante) && (self.proximo + 2) % BLOCOS != self.atual()
    }

    /// Blocos entregues ao alto-falante e ainda não tocados.
    pub fn na_fila(&self) -> usize {
        (self.proximo + BLOCOS - self.atual()) % BLOCOS
    }

    /// Põe um bloco na fila do alto-falante.
    pub fn tocar(&mut self, amostras: &[i16; AMOSTRAS], agora: u64) {
        let destino = bloco(self.proximo);
        for (i, a) in amostras.iter().enumerate() {
            // SAFETY: dentro do bloco, que a placa não está lendo.
            unsafe {
                destino.add(i * 2).write_volatile(*a);
                destino.add(i * 2 + 1).write_volatile(*a);
            }
        }
        // SAFETY: as portas são da placa.
        unsafe { escrever_porta(self.porta(ULTIMO), self.proximo as u8) };
        self.proximo = (self.proximo + 1) % BLOCOS;
        self.ultimo_sinal = agora;
    }

    /// Diz se o alto-falante já tocou tudo o que recebeu.
    pub fn calou(&self) -> bool {
        // SAFETY: as portas são da placa.
        unsafe { ler_porta16(self.porta(ESTADO)) & PARADO != 0 }
    }
}

fn apagar(i: usize) {
    // SAFETY: o bloco inteiro é da placa, que não o está usando.
    unsafe { ptr::write_bytes(bloco(i), 0, VALORES) };
}
