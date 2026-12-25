//! Controlador USB (xHCI): teclados, mouses, hubs e o pendrive do sistema.
//!
//! O controlador lê e grava a memória sozinho (DMA), mas só conhece os quadros reservados aqui.
//! Não há interrupções: a fila de avisos é consultada a cada pulso.
use core::cell::UnsafeCell;
use core::sync::atomic::{fence, Ordering};

use usb::armazenamento::{self as arm, Comando};
use usb::descritor::{self as desc, Interface, Ponta};
use usb::mouse::{Mapa as MapaDoMouse, Movimento};
use usb::teclado::Teclado;

use crate::memoria::{Mapa, Permissao, Quadros, PAGINA};
use crate::pci;
use crate::relogio::esperar_us;

const CONTROLADORES: usize = 4;
/// Quadros que cada controlador recebe de uma vez. Aparelhos ligados depois saem daqui.
const RESERVA: usize = 256;
const APARELHOS: usize = 16;
const FUNCOES: usize = 4;
/// Pedidos em cada anel. O último é a volta para o começo.
const ANEL: usize = PAGINA / 16;
/// Páginas da área de dados do pendrive.
const PAGINAS_DE_DADOS: usize = 8;
/// Setores que cabem em um pedido ao pendrive.
pub const LOTE: usize = PAGINAS_DE_DADOS * PAGINA / 512;

// Tipos de pedido.
const NORMAL: u32 = 1;
const PREPARO: u32 = 2;
const DADOS: u32 = 3;
const DESFECHO: u32 = 4;
const VOLTA: u32 = 6;
const LIGAR_VAGA: u32 = 9;
const DESLIGAR_VAGA: u32 = 10;
const ENDERECAR: u32 = 11;
const CONFIGURAR: u32 = 12;
const AVALIAR: u32 = 13;
const REINICIAR_PONTA: u32 = 14;
const POR_COMECO: u32 = 16;
// Tipos de aviso.
const DE_TRANSFERENCIA: u32 = 32;
const DE_COMANDO: u32 = 33;
const DE_PORTA: u32 = 34;

const CERTO: u8 = 1;
const CURTO: u8 = 13;

// Estado das portas.
const LIGADO: u32 = 1;
const HABILITADA: u32 = 1 << 1;
const REINICIO: u32 = 1 << 4;
const COM_ENERGIA: u32 = 1 << 9;
const MUDANCAS: u32 = 0x7F << 17;
/// O que pode ser regravado sem mudar nada.
const NEUTROS: u32 = 0x0E00_C200;

type Aviso = [u32; 4];

#[derive(Clone, Copy)]
struct Anel {
    base: u64,
    proximo: usize,
    ciclo: u32,
}

impl Anel {
    fn novo(base: u64) -> Self {
        // SAFETY: a base é um quadro zerado, reservado para este anel.
        unsafe { por(base + ((ANEL - 1) * 16) as u64, [base as u32, (base >> 32) as u32, 0, VOLTA << 10 | 2]) };
        Self { base, proximo: 0, ciclo: 1 }
    }

    /// Acrescenta um pedido e devolve o endereço dele.
    fn por(&mut self, [a, b, c, d]: [u32; 4]) -> u64 {
        let lugar = self.base + (self.proximo * 16) as u64;
        // SAFETY: o índice fica dentro do anel, e o controlador só lê o pedido depois do ciclo.
        unsafe { por(lugar, [a, b, c, d | self.ciclo]) };
        self.proximo += 1;
        if self.proximo == ANEL - 1 {
            let volta = self.base + ((ANEL - 1) * 16) as u64;
            // SAFETY: idem, no último lugar.
            unsafe { por(volta, [self.base as u32, (self.base >> 32) as u32, 0, VOLTA << 10 | 2 | self.ciclo]) };
            (self.proximo, self.ciclo) = (0, self.ciclo ^ 1);
        }
        lugar
    }

    /// Onde o controlador deve continuar.
    fn agora(&self) -> u64 {
        (self.base + (self.proximo * 16) as u64) | self.ciclo as u64
    }
}

/// Grava um pedido, com o bit de ciclo por último.
///
/// # Safety
/// O endereço precisa ser de um anel deste módulo.
unsafe fn por(lugar: u64, [a, b, c, d]: [u32; 4]) {
    let p = lugar as *mut u32;
    // SAFETY: garantido pelo chamador.
    unsafe {
        p.write_volatile(a);
        p.add(1).write_volatile(b);
        p.add(2).write_volatile(c);
        fence(Ordering::SeqCst);
        p.add(3).write_volatile(d);
    }
    fence(Ordering::SeqCst);
}

#[derive(Clone, Copy)]
enum Papel {
    Teclado(Teclado),
    Mouse(MapaDoMouse),
    Pendrive { etiqueta: u32, setores: u32, saida: (u8, Anel) },
    Hub,
}

/// Uma função de um aparelho, com a ponta por onde ela recebe dados.
#[derive(Clone, Copy)]
struct Funcao {
    papel: Papel,
    ponta: u8,
    pacote: u16,
    anel: Anel,
    dados: u64,
}

#[derive(Clone, Copy)]
struct Aparelho {
    vaga: u8,
    porta: u8,
    controle: Anel,
    funcoes: [Option<Funcao>; FUNCOES],
}

/// De onde um aparelho pende.
#[derive(Clone, Copy)]
struct Galho {
    porta: u8,
    rota: u32,
    fundo: u8,
    velocidade: u32,
    /// Vaga e porta do hub rápido que traduz para aparelhos lentos.
    tradutor: (u8, u8),
}

struct Controlador {
    base: u64,
    operacao: u64,
    execucao: u64,
    campainha: u64,
    contexto: usize,
    portas: u8,
    /// Quadros reservados, em posições seguidas.
    reserva: u64,
    livres: [bool; RESERVA],
    vagas: u64,
    comandos: Anel,
    avisos: Anel,
    aparelhos: [Option<Aparelho>; APARELHOS],
    /// Aviso que alguém está esperando, e o que chegou.
    esperado: u64,
    chegou: Option<Aviso>,
    mudou: bool,
    vivo: bool,
}

/// O que veio dos teclados e mouses.
pub enum Sinal {
    /// Byte no formato de um teclado antigo.
    Tecla(u8),
    Mouse(Movimento),
}

struct Todos(UnsafeCell<[Option<Controlador>; CONTROLADORES]>);
// SAFETY: há um só processador, o kernel roda sem interrupções, e só `com_todos` abre a célula.
unsafe impl Sync for Todos {}
static TODOS: Todos = Todos(UnsafeCell::new([const { None }; CONTROLADORES]));

fn com_todos<R>(f: impl FnOnce(&mut [Option<Controlador>; CONTROLADORES]) -> R) -> R {
    // SAFETY: as funções públicas deste módulo não chamam umas às outras por dentro de `f`.
    f(unsafe { &mut *TODOS.0.get() })
}

/// Lê um registrador do controlador.
///
/// # Safety
/// O endereço precisa estar na área mapeada do controlador.
unsafe fn ler(endereco: u64) -> u32 {
    // SAFETY: garantido pelo chamador.
    unsafe { (endereco as *const u32).read_volatile() }
}

/// Escreve em um registrador do controlador.
///
/// # Safety
/// Idem, e o valor não pode apontar para memória que não seja deste módulo.
unsafe fn escrever(endereco: u64, valor: u32) {
    fence(Ordering::SeqCst);
    // SAFETY: garantido pelo chamador.
    unsafe { (endereco as *mut u32).write_volatile(valor) };
}

/// # Safety
/// Idem.
unsafe fn escrever64(endereco: u64, valor: u64) {
    // SAFETY: garantido pelo chamador.
    unsafe {
        escrever(endereco, valor as u32);
        escrever(endereco + 4, (valor >> 32) as u32);
    }
}

fn esperar(ms: usize, mut pronto: impl FnMut() -> bool) -> bool {
    for _ in 0..2000 {
        if pronto() {
            return true;
        }
        core::hint::spin_loop();
    }
    (0..ms * 20).any(|_| {
        esperar_us(50);
        pronto()
    })
}

/// Encontra os controladores e toma posse deles. Precisa vir antes de o mapa do kernel ser
/// copiado para os processos.
pub fn mapear(mapa: &mut Mapa, quadros: &mut Quadros) -> usize {
    const XHCI: u32 = 0x0C_03_30;
    let mut n = 0;
    for lugar in pci::todos().filter(|l| pci::ler(*l, 8) >> 8 == XHCI) {
        if n == CONTROLADORES {
            break;
        }
        let Some((base, tamanho)) = area(lugar) else { continue };
        if mapa.mapear_kernel(quadros, base, tamanho, Permissao::Dispositivo).is_err() {
            continue;
        }
        let Some(reserva) = quadros.reservar(RESERVA) else { break };
        com_todos(|t| t[n] = Controlador::anotar(base, tamanho as u64, reserva));
        n += com_todos(|t| t[n].is_some()) as usize;
    }
    n
}

/// Endereço e tamanho da área de registradores.
fn area(lugar: pci::Lugar) -> Option<(u64, usize)> {
    const PONTEIRO: u32 = 0x10;
    let antes = pci::ler(lugar, PONTEIRO);
    let de_64 = antes >> 1 & 3 == 2;
    let alto = if de_64 { pci::ler(lugar, PONTEIRO + 4) } else { 0 };
    let comando = pci::ler(lugar, pci::COMANDO) & 0xFFFF;
    // Escrever tudo ligado e ler de volta revela o tamanho.
    pci::escrever(lugar, pci::COMANDO, comando & !7);
    pci::escrever(lugar, PONTEIRO, u32::MAX);
    let mascara = pci::ler(lugar, PONTEIRO) & !15;
    pci::escrever(lugar, PONTEIRO, antes);
    // Memória e DMA ligados, interrupção antiga desligada.
    pci::escrever(lugar, pci::COMANDO, comando & !1 | 6 | 1 << 10);
    let (base, tamanho) = ((alto as u64) << 32 | (antes & !15) as u64, (!mascara).wrapping_add(1) as usize);
    let certo = antes & 1 == 0 && base != 0 && (PAGINA..=1 << 20).contains(&tamanho);
    certo.then_some((base, tamanho))
}

/// Liga os controladores e reconhece o que estiver conectado.
pub fn ligar() {
    com_todos(|t| {
        for c in t.iter_mut().flatten() {
            c.vivo = c.ligar().is_some();
            if c.vivo {
                // Aparelhos levam um tempo para aparecer depois da energia.
                esperar_us(150_000);
                c.olhar_portas();
            }
        }
    });
}

/// Entrega o que os teclados e mouses mandaram. Chamado a cada pulso.
pub fn colher(mut f: impl FnMut(Sinal)) {
    com_todos(|t| {
        for c in t.iter_mut().flatten().filter(|c| c.vivo) {
            c.colher(&mut f);
        }
    });
}

pub fn tem_mouse() -> bool {
    com_todos(|t| {
        let funcoes = t.iter().flatten().flat_map(|c| c.aparelhos.iter().flatten()).flat_map(|a| a.funcoes.iter().flatten());
        funcoes.into_iter().any(|f| matches!(f.papel, Papel::Mouse(_)))
    })
}

/// Endereço de um pendrive: controlador, aparelho e função.
#[derive(Clone, Copy, PartialEq, Eq)]
pub struct Pendrive(usize, usize, usize, u8);

/// Pendrives conectados, com a quantidade de setores.
pub fn pendrives() -> impl Iterator<Item = (Pendrive, u32)> {
    (0..CONTROLADORES * APARELHOS * FUNCOES).filter_map(|n| {
        let (c, a, f) = (n / (APARELHOS * FUNCOES), n / FUNCOES % APARELHOS, n % FUNCOES);
        com_todos(|t| {
            let aparelho = t[c].as_ref()?.aparelhos[a].as_ref()?;
            match aparelho.funcoes[f].as_ref()?.papel {
                Papel::Pendrive { setores, .. } => Some((Pendrive(c, a, f, aparelho.vaga), setores)),
                _ => None,
            }
        })
    })
}

impl Pendrive {
    /// Lê setores seguidos. O destino pode ter até [`LOTE`] setores.
    pub fn ler(self, setor: u32, destino: &mut [u8]) -> bool {
        self.pedir(Comando::Ler(setor, (destino.len() / 512) as u16), |d| destino.copy_from_slice(&d[..destino.len()]))
    }

    /// Grava setores seguidos, no mesmo limite.
    pub fn gravar(self, setor: u32, origem: &[u8]) -> bool {
        self.com(|c, a, f| {
            // SAFETY: a área de dados é só deste pendrive, e o tamanho foi conferido.
            unsafe { area_de_dados(c.dados(a, f)?)[..origem.len()].copy_from_slice(origem) };
            c.repetir(a, f, Comando::Gravar(setor, (origem.len() / 512) as u16))
        })
    }

    pub fn confirmar(self) -> bool {
        // Alguns pendrives não conhecem o comando e já gravam na hora.
        self.com(|c, a, f| c.repetir(a, f, Comando::Confirmar).or_else(|| c.repetir(a, f, Comando::Pronto)))
    }

    fn pedir(self, comando: Comando, com_dados: impl FnOnce(&[u8])) -> bool {
        self.com(|c, a, f| {
            c.repetir(a, f, comando)?;
            // SAFETY: a transferência já terminou.
            com_dados(unsafe { area_de_dados(c.dados(a, f)?) });
            Some(())
        })
    }

    fn com(self, f: impl FnOnce(&mut Controlador, usize, usize) -> Option<()>) -> bool {
        com_todos(|t| {
            let c = t[self.0].as_mut()?;
            // Arrancado e trocado por outro aparelho: não é mais o mesmo.
            let o_mesmo = c.vivo && c.aparelhos[self.1].as_ref()?.vaga == self.3;
            if o_mesmo { f(c, self.1, self.2) } else { None }
        })
        .is_some()
    }
}

/// # Safety
/// `base` precisa ser a área de um pendrive, sem transferência em andamento nem outra referência.
unsafe fn area_de_dados<'a>(base: u64) -> &'a mut [u8] {
    // SAFETY: garantido pelo chamador.
    unsafe { core::slice::from_raw_parts_mut(base as *mut u8, PAGINAS_DE_DADOS * PAGINA) }
}

/// Um pedaço de memória que o aparelho preencheu.
fn copiar<const N: usize>(endereco: u64) -> [u8; N] {
    // SAFETY: os endereços são de quadros reservados, com mais do que `N` bytes.
    unsafe { (endereco as *const [u8; N]).read_volatile() }
}

impl Controlador {
    fn anotar(base: u64, tamanho: u64, reserva: u64) -> Option<Self> {
        // SAFETY: a área acabou de ser mapeada.
        let (cap, portas, contas, campainha, execucao) =
            unsafe { (ler(base) & 0xFF, ler(base + 4) >> 24, ler(base + 0x10), ler(base + 0x14) & !3, ler(base + 0x18) & !31) };
        let dentro = |n: u32| n as u64 + 0x1000 <= tamanho;
        if cap < 0x20 || portas == 0 || !dentro(campainha) || !dentro(execucao) || cap as u64 + 0x400 + portas as u64 * 16 > tamanho {
            return None;
        }
        // Sem endereços de 64 bits, a reserva precisa estar nos primeiros 4 GB.
        if contas & 1 == 0 && reserva + (RESERVA * PAGINA) as u64 > 1 << 32 {
            return None;
        }
        soltar_do_firmware(base, tamanho, contas >> 16);
        let vazio = Anel { base: 0, proximo: 0, ciclo: 1 };
        Some(Self {
            base,
            operacao: base + cap as u64,
            execucao: base + execucao as u64,
            campainha: base + campainha as u64,
            contexto: if contas & 4 != 0 { 64 } else { 32 },
            portas: portas as u8,
            reserva,
            livres: [true; RESERVA],
            vagas: 0,
            comandos: vazio,
            avisos: vazio,
            aparelhos: [None; APARELHOS],
            esperado: 0,
            chegou: None,
            mudou: false,
            vivo: false,
        })
    }

    /// Entrega quadros seguidos e zerados.
    fn quadros(&mut self, quantos: usize) -> Option<u64> {
        let i = (0..=RESERVA - quantos).find(|i| self.livres[*i..][..quantos].iter().all(|l| *l))?;
        self.livres[i..][..quantos].fill(false);
        let endereco = self.reserva + (i * PAGINA) as u64;
        // SAFETY: os quadros são deste controlador e não estão em uso.
        unsafe { (endereco as *mut u8).write_bytes(0, quantos * PAGINA) };
        Some(endereco)
    }

    fn devolver(&mut self, endereco: u64, quantos: usize) {
        let i = (endereco - self.reserva) as usize / PAGINA;
        self.livres[i..][..quantos].fill(true);
    }

    fn op(&self, registro: u64) -> u32 {
        // SAFETY: a área de operação cabe no que foi mapeado.
        unsafe { ler(self.operacao + registro) }
    }

    fn por_op(&self, registro: u64, valor: u32) {
        // SAFETY: idem. Os endereços gravados são sempre da reserva.
        unsafe { escrever(self.operacao + registro, valor) }
    }

    fn ligar(&mut self) -> Option<()> {
        const ORDEM: u64 = 0;
        const ESTADO: u64 = 4;
        self.por_op(ORDEM, 0);
        esperar(100, || self.op(ESTADO) & 1 != 0);
        self.por_op(ORDEM, 2);
        esperar_us(1000);
        // Reiniciado e pronto.
        if !esperar(1000, || self.op(ORDEM) & 2 == 0 && self.op(ESTADO) & 1 << 11 == 0) || self.op(8) & 1 == 0 {
            return None;
        }
        // SAFETY: registradores de capacidade, no começo da área mapeada.
        let (vagas, rascunhos) = unsafe { (ler(self.base + 4) & 0xFF, ler(self.base + 8)) };
        self.por_op(0x38, vagas.min(APARELHOS as u32 * 2));
        self.vagas = self.quadros(1)?;
        let rascunhos = ((rascunhos >> 21 & 31) << 5 | rascunhos >> 27) as usize;
        if rascunhos > 0 {
            if rascunhos > RESERVA / 2 {
                return None;
            }
            let lista = self.quadros(1)?;
            for i in 0..rascunhos {
                let q = self.quadros(1)?;
                // SAFETY: a lista tem um quadro inteiro, com espaço para 512 endereços.
                unsafe { (lista as *mut u64).add(i).write_volatile(q) };
            }
            // SAFETY: a primeira vaga é reservada aos rascunhos.
            unsafe { (self.vagas as *mut u64).write_volatile(lista) };
        }
        self.comandos = Anel::novo(self.quadros(1)?);
        // O anel de avisos não tem volta: o controlador conhece o tamanho dele.
        self.avisos = Anel { base: self.quadros(1)?, proximo: 0, ciclo: 1 };
        let tabela = self.quadros(1)?;
        let interrupcao = self.execucao + 0x20;
        // SAFETY: a tabela tem uma entrada, que aponta para o anel de avisos. Os registradores são
        // do primeiro interruptor, que existe sempre.
        unsafe {
            (tabela as *mut u64).write_volatile(self.avisos.base);
            (tabela as *mut u64).add(1).write_volatile(ANEL as u64);
            escrever64(self.operacao + 0x30, self.vagas);
            escrever64(self.operacao + 0x18, self.comandos.base | 1);
            escrever(interrupcao + 8, 1);
            escrever64(interrupcao + 0x18, self.avisos.base);
            escrever64(interrupcao + 0x10, tabela);
        }
        self.por_op(ORDEM, 1);
        esperar(100, || self.op(ESTADO) & 1 == 0).then_some(())
    }

    // Avisos.

    /// Trata os avisos que chegaram.
    fn atender(&mut self) {
        for _ in 0..ANEL {
            let lugar = self.avisos.base + (self.avisos.proximo * 16) as u64;
            // SAFETY: o índice fica dentro do anel de avisos.
            let ultimo = unsafe { ler(lugar + 12) };
            if ultimo & 1 != self.avisos.ciclo {
                break;
            }
            fence(Ordering::SeqCst);
            // SAFETY: idem.
            let aviso = unsafe { [ler(lugar), ler(lugar + 4), ler(lugar + 8), ultimo] };
            self.avisos.proximo += 1;
            if self.avisos.proximo == ANEL {
                (self.avisos.proximo, self.avisos.ciclo) = (0, self.avisos.ciclo ^ 1);
            }
            let onde = self.avisos.base + (self.avisos.proximo * 16) as u64;
            // SAFETY: diz ao controlador até onde os avisos já foram lidos.
            unsafe { escrever64(self.execucao + 0x38, onde | 8) };
            self.entender(aviso);
        }
    }

    fn entender(&mut self, aviso: Aviso) {
        let endereco = aviso[0] as u64 | (aviso[1] as u64) << 32;
        match aviso[3] >> 10 & 63 {
            DE_TRANSFERENCIA | DE_COMANDO if endereco == self.esperado => self.chegou = Some(aviso),
            DE_TRANSFERENCIA => {
                let (vaga, ponta) = ((aviso[3] >> 24) as u8, (aviso[3] >> 16 & 31) as u8);
                // Relato de teclado ou mouse. O resultado fica no próprio quadro até a colheita.
                let funcoes = self.aparelhos.iter_mut().flatten().filter(|a| a.vaga == vaga).flat_map(|a| a.funcoes.iter_mut().flatten());
                for f in funcoes.filter(|f| f.ponta == ponta && matches!(f.papel, Papel::Teclado(_) | Papel::Mouse(_))) {
                    let codigo = (aviso[2] >> 24) as u8;
                    let falta = (aviso[2] & 0xFF_FFFF).min(f.pacote as u32);
                    let veio = if matches!(codigo, CERTO | CURTO) { f.pacote as u32 - falta } else { 0 };
                    // SAFETY: o fim do quadro do relato é usado só pelo kernel.
                    unsafe { ((f.dados + CHEGADA) as *mut u32).write_volatile(1 << 31 | (codigo as u32) << 16 | veio) };
                }
            }
            DE_PORTA => self.mudou = true,
            _ => {}
        }
    }

    /// Espera o aviso de um pedido. Devolve o código e o que faltou transferir.
    fn aguardar(&mut self, pedido: u64, ms: usize) -> Option<(u8, u32, u8)> {
        (self.esperado, self.chegou) = (pedido, None);
        esperar(ms, || {
            self.atender();
            self.chegou.is_some()
        });
        self.esperado = 0;
        let a = self.chegou.take()?;
        Some(((a[2] >> 24) as u8, a[2] & 0xFF_FFFF, (a[3] >> 24) as u8))
    }

    fn tocar(&self, vaga: u8, ponta: u8) {
        // SAFETY: a área das campainhas foi conferida em `anotar`.
        unsafe { escrever(self.campainha + vaga as u64 * 4, ponta as u32) };
    }

    /// Manda um comando ao controlador e devolve a vaga envolvida.
    fn comandar(&mut self, tipo: u32, endereco: u64, resto: u32) -> Option<u8> {
        let pedido = self.comandos.por([endereco as u32, (endereco >> 32) as u32, 0, tipo << 10 | resto]);
        self.tocar(0, 0);
        match self.aguardar(pedido, 1000) {
            Some((CERTO, _, vaga)) => Some(vaga),
            _ => None,
        }
    }

    // Reconhecimento dos aparelhos.

    fn porta(&self, n: u8) -> u64 {
        0x400 + (n as u64 - 1) * 16
    }

    /// Recebe quem chegou e se despede de quem saiu.
    fn olhar_portas(&mut self) {
        self.mudou = false;
        for n in 1..=self.portas {
            let registro = self.porta(n);
            let estado = self.op(registro);
            if estado == u32::MAX {
                self.vivo = false;
                return;
            }
            self.por_op(registro, estado & NEUTROS | estado & MUDANCAS);
            if estado & COM_ENERGIA == 0 {
                self.por_op(registro, estado & NEUTROS | COM_ENERGIA);
                continue;
            }
            let conhecido = self.aparelhos.iter().flatten().any(|a| a.porta == n);
            let trocou = estado & 1 << 17 != 0;
            if conhecido && (estado & LIGADO == 0 || trocou) {
                self.despedir(n);
            }
            if estado & LIGADO != 0 && (!conhecido || trocou) {
                self.receber(n);
            }
        }
    }

    fn receber(&mut self, n: u8) {
        let registro = self.porta(n);
        // Tempo para o encaixe firmar.
        esperar_us(100_000);
        if self.op(registro) & HABILITADA == 0 {
            self.por_op(registro, self.op(registro) & NEUTROS | REINICIO);
            if !esperar(500, || self.op(registro) & (HABILITADA | REINICIO) == HABILITADA) {
                return;
            }
        }
        esperar_us(20_000);
        let estado = self.op(registro);
        self.por_op(registro, estado & NEUTROS | estado & MUDANCAS);
        let velocidade = estado >> 10 & 15;
        self.apresentar(Galho { porta: n, rota: 0, fundo: 0, velocidade, tradutor: (0, 0) });
    }

    fn despedir(&mut self, porta: u8) {
        for i in 0..APARELHOS {
            if self.aparelhos[i].is_some_and(|a| a.porta == porta) {
                self.esquecer(i);
            }
        }
    }

    fn esquecer(&mut self, i: usize) {
        let Some(a) = self.aparelhos[i].take() else { return };
        self.comandar(DESLIGAR_VAGA, 0, (a.vaga as u32) << 24);
        let lugar = self.vagas + a.vaga as u64 * 8;
        // SAFETY: a vaga foi desligada. O contexto dela volta para a reserva.
        let contexto = unsafe { (lugar as *mut u64).replace(0) };
        self.devolver(contexto, 1);
        self.devolver(a.controle.base, 1);
        for f in a.funcoes.into_iter().flatten() {
            let paginas = if let Papel::Pendrive { saida, .. } = f.papel {
                self.devolver(saida.1.base, 1);
                PAGINAS_DE_DADOS + 1
            } else {
                1
            };
            self.devolver(f.anel.base, 1);
            self.devolver(f.dados, paginas);
        }
    }

    /// Dá um endereço ao aparelho e descobre o que ele é.
    fn apresentar(&mut self, galho: Galho) {
        let Some(i) = self.aparelhos.iter().position(Option::is_none) else { return };
        let Some(vaga) = self.comandar(LIGAR_VAGA, 0, 0) else { return };
        let (Some(contexto), Some(anel)) = (self.quadros(1), self.quadros(1)) else { return };
        // SAFETY: a vaga veio do controlador, dentro do limite pedido, e cabe no quadro das vagas.
        unsafe { ((self.vagas + vaga as u64 * 8) as *mut u64).write_volatile(contexto) };
        self.aparelhos[i] = Some(Aparelho {
            vaga,
            porta: galho.porta,
            controle: Anel::novo(anel),
            funcoes: [None; FUNCOES],
        });
        let Some(preparo) = self.quadros(1) else { return };
        let deu = self.conhecer(i, galho, preparo).is_some();
        self.devolver(preparo, 1);
        if !deu {
            self.esquecer(i);
        }
    }

    /// Grava uma palavra em um contexto do quadro de preparo.
    fn preparar(&self, preparo: u64, contexto: usize, palavra: usize, valor: u32) {
        let lugar = preparo + (contexto * self.contexto + palavra * 4) as u64;
        // SAFETY: são no máximo 33 contextos de 64 bytes, dentro do quadro.
        unsafe { (lugar as *mut u32).write_volatile(valor) };
    }

    fn preparar_ponta(&self, preparo: u64, ponta: u8, tipo: u32, pacote: u16, intervalo: u32, anel: &Anel) {
        let c = ponta as usize + 1;
        let relato = if tipo & 3 == 3 { pacote as u32 } else { 0 };
        let onde = anel.agora();
        for (i, v) in [intervalo << 16, 3 << 1 | tipo << 3 | (pacote as u32) << 16, onde as u32, (onde >> 32) as u32, relato.max(8) | relato << 16].into_iter().enumerate() {
            self.preparar(preparo, c, i, v);
        }
    }

    fn conhecer(&mut self, i: usize, galho: Galho, preparo: u64) -> Option<()> {
        const DO_APARELHO: u8 = 0x80;
        const DA_INTERFACE: u8 = 0x81;
        const PEDIR_FICHA: u8 = 6;
        let a = self.aparelhos[i]?;
        let vaga = (a.vaga as u32) << 24;
        let pacote = match galho.velocidade {
            1 | 2 => 8,
            3 => 64,
            _ => 512,
        };
        self.preparar(preparo, 0, 1, 3);
        self.preparar(preparo, 1, 0, galho.rota | galho.velocidade << 20 | 1 << 27);
        self.preparar(preparo, 1, 1, (galho.porta as u32) << 16);
        self.preparar(preparo, 1, 2, galho.tradutor.0 as u32 | (galho.tradutor.1 as u32) << 8);
        self.preparar_ponta(preparo, 1, 4, pacote, 0, &a.controle);
        self.comandar(ENDERECAR, preparo, vaga)?;
        esperar_us(10_000);

        let dados = preparo + PAGINA as u64 / 2;
        if self.controlar(i, [DO_APARELHO, PEDIR_FICHA, 0, 1, 0, 0], 8, dados)? < 8 {
            return None;
        }
        let ficha: [u8; 8] = copiar(dados);
        if galho.velocidade == 1 && ficha[7] != 8 && matches!(ficha[7], 16 | 32 | 64) {
            // Aparelho de velocidade média com pacotes maiores do que o suposto.
            self.limpar_preparo(preparo);
            self.preparar(preparo, 0, 1, 2);
            self.preparar_ponta(preparo, 1, 4, ficha[7] as u16, 0, &a.controle);
            self.comandar(AVALIAR, preparo, vaga)?;
        }
        self.controlar(i, [DO_APARELHO, PEDIR_FICHA, 0, 2, 0, 0], 9, dados)?;
        let ficha: [u8; 9] = copiar(dados);
        let total = u16::from_le_bytes([ficha[2], ficha[3]]).min(1024);
        let veio = self.controlar(i, [DO_APARELHO, PEDIR_FICHA, 0, 2, 0, 0], total, dados)?;
        let ficha: [u8; 1024] = copiar(dados);
        let interfaces = desc::interfaces(&ficha[..veio.min(1024)]);
        let configuracao = ficha[5];

        // Escolhe as funções que interessam e prepara as pontas delas.
        self.limpar_preparo(preparo);
        let (mut somadas, mut maior, mut n) = (1u32, 1, 0);
        let mut escolhidas: [Option<(Interface, Funcao)>; FUNCOES] = [None; FUNCOES];
        for face in interfaces.into_iter().flatten() {
            let Some(entrada) = face.entrada.filter(|_| n < FUNCOES) else { continue };
            let papel = match face.tipo {
                (desc::ENTRADA, 1, 1) => Papel::Teclado(Teclado::default()),
                (desc::ENTRADA, _, _) if (1..=1024).contains(&face.relato) => {
                    let veio = self.controlar(i, [DA_INTERFACE, PEDIR_FICHA, 0, 0x22, face.numero, 0], face.relato, dados)?;
                    let relatos: [u8; 1024] = copiar(dados);
                    let Some(mapa) = MapaDoMouse::ler(&relatos[..veio.min(1024)]) else { continue };
                    Papel::Mouse(mapa)
                }
                (desc::ARMAZENAMENTO, 6, 0x50) => {
                    let Some(s) = face.saida.filter(|s| !s.interrupcao && !entrada.interrupcao) else { continue };
                    let (ponta, anel) = (s.numero * 2, Anel::novo(self.quadros(1)?));
                    somadas |= 1 << ponta;
                    maior = maior.max(ponta);
                    Papel::Pendrive { etiqueta: 1, setores: 0, saida: (ponta, anel) }
                }
                (desc::HUB, _, _) if galho.fundo < 5 => Papel::Hub,
                _ => continue,
            };
            let paginas = if matches!(papel, Papel::Pendrive { .. }) { PAGINAS_DE_DADOS + 1 } else { 1 };
            let ponta = entrada.numero * 2 + 1;
            let anel = Anel::novo(self.quadros(1)?);
            somadas |= 1 << ponta;
            maior = maior.max(ponta);
            let funcao = Funcao { papel, ponta, pacote: entrada.pacote, anel, dados: self.quadros(paginas)? };
            escolhidas[n] = Some((face, funcao));
            // Já guardada, para ser devolvida se algo falhar daqui em diante.
            self.aparelhos[i].as_mut()?.funcoes[n] = Some(funcao);
            n += 1;
        }
        if n == 0 {
            return None;
        }
        self.controlar(i, [0, 9, configuracao, 0, 0, 0], 0, 0)?;
        let mut primeira = galho.rota | galho.velocidade << 20 | (maior as u32) << 27;
        let (mut segunda, mut terceira) = ((galho.porta as u32) << 16, galho.tradutor.0 as u32 | (galho.tradutor.1 as u32) << 8);
        let mut portas_do_hub = 0;
        if escolhidas.iter().flatten().any(|(_, f)| matches!(f.papel, Papel::Hub)) {
            let tipo = if galho.velocidade >= 4 { 0x2A } else { 0x29 };
            self.controlar(i, [0xA0, PEDIR_FICHA, 0, tipo, 0, 0], 12, dados)?;
            let ficha: [u8; 12] = copiar(dados);
            portas_do_hub = ficha[2].min(15);
            primeira |= 1 << 26;
            segunda |= (portas_do_hub as u32) << 24;
            if galho.velocidade == 3 {
                terceira |= (ficha[3] as u32 >> 5 & 3) << 16;
            }
        }
        // As respostas passaram pela segunda metade do quadro, que os contextos também usam.
        self.limpar_preparo(preparo);
        self.preparar(preparo, 0, 1, somadas);
        for (k, v) in [primeira, segunda, terceira].into_iter().enumerate() {
            self.preparar(preparo, 1, k, v);
        }
        for f in self.aparelhos[i]?.funcoes.iter().flatten() {
            if let Papel::Pendrive { saida, .. } = f.papel {
                let pacote = interfaces.iter().flatten().filter_map(|x| x.saida).find(|s| s.numero * 2 == saida.0)?.pacote;
                self.preparar_ponta(preparo, saida.0, 2, pacote, 0, &saida.1);
            }
            let entrada = interfaces.iter().flatten().filter_map(|x| x.entrada).find(|e| e.numero * 2 + 1 == f.ponta)?;
            let tipo = if entrada.interrupcao { 7 } else { 6 };
            self.preparar_ponta(preparo, f.ponta, tipo, entrada.pacote, intervalo(&entrada, galho.velocidade), &f.anel);
        }
        self.comandar(CONFIGURAR, preparo, vaga)?;

        for (n, (face, funcao)) in escolhidas.into_iter().flatten().enumerate() {
            match funcao.papel {
                Papel::Teclado(_) => {
                    // Protocolo de boot, e relatos só quando algo mudar.
                    self.controlar(i, [0x21, 0x0B, 0, 0, face.numero, 0], 0, 0);
                    self.controlar(i, [0x21, 0x0A, 0, 0, face.numero, 0], 0, 0);
                    self.pedir_relato(i, n);
                }
                Papel::Mouse(_) => {
                    if face.tipo.1 == 1 {
                        self.controlar(i, [0x21, 0x0B, 1, 0, face.numero, 0], 0, 0);
                    }
                    self.pedir_relato(i, n);
                }
                Papel::Pendrive { .. } => {
                    // Se não abrir, fica com zero setores, e ninguém o usa.
                    self.abrir_pendrive(i, n);
                }
                Papel::Hub => self.abrir_hub(i, galho, portas_do_hub, dados),
            }
        }
        Some(())
    }

    fn limpar_preparo(&self, preparo: u64) {
        // SAFETY: o quadro de preparo é só deste módulo.
        unsafe { (preparo as *mut u8).write_bytes(0, PAGINA) };
    }

    /// Conversa pela ponta de controle. Devolve quantos bytes vieram.
    fn controlar(&mut self, i: usize, pedido: [u8; 6], tamanho: u16, dados: u64) -> Option<usize> {
        let a = self.aparelhos[i].as_mut()?;
        let [tipo, qual, v0, v1, i0, i1] = pedido;
        let entra = tipo & 0x80 != 0;
        let modo = match (tamanho, entra) {
            (0, _) => 0,
            (_, true) => 3,
            _ => 2,
        };
        let preparo = [u32::from_le_bytes([tipo, qual, v0, v1]), u32::from_le_bytes([i0, i1, 0, 0]) | (tamanho as u32) << 16];
        a.controle.por([preparo[0], preparo[1], 8, PREPARO << 10 | 1 << 6 | modo << 16]);
        if tamanho > 0 {
            a.controle.por([dados as u32, (dados >> 32) as u32, tamanho as u32, DADOS << 10 | (entra as u32) << 16]);
        }
        let volta = (tamanho == 0 || !entra) as u32;
        let fim = a.controle.por([0, 0, 0, DESFECHO << 10 | 1 << 5 | volta << 16]);
        let vaga = a.vaga;
        self.tocar(vaga, 1);
        match self.aguardar(fim, 1000) {
            // O aviso é do desfecho. Quem usa os dados confere os tamanhos declarados neles.
            Some((CERTO | CURTO, ..)) => Some(tamanho as usize),
            _ => {
                self.recuperar(i, 1);
                None
            }
        }
    }

    /// Tira uma ponta do erro e esquece os pedidos pendentes nela.
    fn recuperar(&mut self, i: usize, ponta: u8) -> Option<()> {
        let a = self.aparelhos[i].as_ref()?;
        let anel = if ponta == 1 {
            a.controle
        } else {
            a.funcoes.iter().flatten().find_map(|f| match f.papel {
                _ if f.ponta == ponta => Some(f.anel),
                Papel::Pendrive { saida, .. } if saida.0 == ponta => Some(saida.1),
                _ => None,
            })?
        };
        let resto = (a.vaga as u32) << 24 | (ponta as u32) << 16;
        self.comandar(REINICIAR_PONTA, 0, resto);
        self.comandar(POR_COMECO, anel.agora(), resto).map(|_| ())
    }

    // Hubs.

    fn abrir_hub(&mut self, i: usize, galho: Galho, portas: u8, dados: u64) {
        let Some(vaga) = self.aparelhos[i].map(|a| a.vaga) else { return };
        if galho.velocidade >= 4 {
            self.controlar(i, [0x20, 12, galho.fundo, 0, 0, 0], 0, 0);
        }
        const LIGAR_PORTA: u8 = 3;
        const ENERGIA: u8 = 8;
        const REINICIO_DA_PORTA: u8 = 4;
        for p in 1..=portas {
            self.controlar(i, [0x23, LIGAR_PORTA, ENERGIA, 0, p, 0], 0, 0);
        }
        esperar_us(150_000);
        for p in 1..=portas {
            let estado = |c: &mut Self| {
                c.controlar(i, [0xA3, 0, 0, 0, p, 0], 4, dados)?;
                Some(u32::from_le_bytes(copiar(dados)))
            };
            if estado(self).is_none_or(|e| e & 1 == 0) {
                continue;
            }
            self.controlar(i, [0x23, LIGAR_PORTA, REINICIO_DA_PORTA, 0, p, 0], 0, 0);
            let mut ultimo = 0;
            for _ in 0..50 {
                esperar_us(10_000);
                ultimo = estado(self).unwrap_or(0);
                // Habilitada e sem reinício em andamento.
                if ultimo & 0x12 == 2 {
                    break;
                }
            }
            if ultimo & 0x12 != 2 {
                continue;
            }
            for aviso in [16, 20] {
                self.controlar(i, [0x23, 1, aviso, 0, p, 0], 0, 0);
            }
            esperar_us(20_000);
            let velocidade = match (galho.velocidade, ultimo >> 9 & 3) {
                (4.., _) => galho.velocidade,
                (_, 0) => 1,
                (_, 1) => 2,
                _ => 3,
            };
            let tradutor = match (velocidade, galho.velocidade) {
                (1 | 2, 3) => (vaga, p),
                (1 | 2, _) => galho.tradutor,
                _ => (0, 0),
            };
            let rota = galho.rota | (p as u32) << (galho.fundo * 4);
            // O quadro de preparo deste hub continua em uso: cada aparelho pede o seu.
            self.apresentar(Galho { porta: galho.porta, rota, fundo: galho.fundo + 1, velocidade, tradutor });
        }
    }

    // Teclado e mouse.

    fn pedir_relato(&mut self, i: usize, n: usize) {
        let Some(a) = self.aparelhos[i].as_mut() else { return };
        let vaga = a.vaga;
        let Some(f) = a.funcoes[n].as_mut() else { return };
        // SAFETY: o fim do quadro do relato é usado só pelo kernel.
        unsafe { ((f.dados + CHEGADA) as *mut u32).write_volatile(0) };
        f.anel.por([f.dados as u32, (f.dados >> 32) as u32, f.pacote as u32, NORMAL << 10 | 1 << 5 | 1 << 2]);
        let ponta = f.ponta;
        self.tocar(vaga, ponta);
    }

    fn colher(&mut self, entregar: &mut impl FnMut(Sinal)) {
        self.atender();
        for (i, n) in (0..APARELHOS).flat_map(|i| (0..FUNCOES).map(move |n| (i, n))) {
            let Some(f) = self.aparelhos[i].as_mut().and_then(|a| a.funcoes[n].as_mut()) else { continue };
            if !matches!(f.papel, Papel::Teclado(_) | Papel::Mouse(_)) {
                continue;
            }
            let chegada = u32::from_le_bytes(copiar(f.dados + CHEGADA));
            let tamanho = (chegada & 0xFFFF).min(64) as usize;
            let relato: [u8; 64] = copiar(f.dados);
            let relato = &relato[..if chegada >> 31 == 1 { tamanho } else { 0 }];
            match &mut f.papel {
                Papel::Teclado(t) => {
                    t.relato(relato, |b| entregar(Sinal::Tecla(b)));
                    t.pulso(|b| entregar(Sinal::Tecla(b)));
                }
                Papel::Mouse(m) => {
                    if let Some(m) = m.relato(relato) {
                        entregar(Sinal::Mouse(m));
                    }
                }
                _ => {}
            }
            let (ponta, codigo) = (f.ponta, (chegada >> 16 & 0xFF) as u8);
            if chegada >> 31 == 1 {
                // Um aparelho com defeito não fica pedindo recuperação para sempre.
                if matches!(codigo, CERTO | CURTO) || self.recuperar(i, ponta).is_some() {
                    self.pedir_relato(i, n);
                }
            }
        }
        if self.mudou {
            // Quem foi arrancado com uma tecla apertada não vai soltá-la.
            for t in self.aparelhos.iter_mut().flatten().flat_map(|a| a.funcoes.iter_mut().flatten()) {
                if let Papel::Teclado(t) = &mut t.papel {
                    t.soltar(|b| entregar(Sinal::Tecla(b)));
                }
            }
            self.olhar_portas();
        }
    }

    // Pendrive.

    fn dados(&self, i: usize, n: usize) -> Option<u64> {
        Some(self.aparelhos[i].as_ref()?.funcoes[n].as_ref()?.dados)
    }

    fn abrir_pendrive(&mut self, i: usize, n: usize) -> Option<()> {
        // Pendrives demoram a acordar e reclamam uma vez ao ligar.
        if !(0..20).any(|_| {
            let pronto = self.mandar(i, n, Comando::Pronto) == Some(true);
            if !pronto {
                self.mandar(i, n, Comando::Explicar);
                esperar_us(50_000);
            }
            pronto
        }) {
            return None;
        }
        self.repetir(i, n, Comando::Capacidade)?;
        let total = arm::setores(&copiar(self.dados(i, n)?))?;
        if let Papel::Pendrive { setores, .. } = &mut self.aparelhos[i].as_mut()?.funcoes[n].as_mut()?.papel {
            *setores = total;
        }
        Some(())
    }

    /// Manda um comando, insistindo se o aparelho reclamar.
    fn repetir(&mut self, i: usize, n: usize, comando: Comando) -> Option<()> {
        for _ in 0..3 {
            if self.mandar(i, n, comando)? {
                return Some(());
            }
            // Explicar tem dados: guarda os que iam ser gravados.
            if !matches!(comando, Comando::Gravar(..)) {
                self.mandar(i, n, Comando::Explicar);
            }
        }
        None
    }

    /// `Some(false)` se o pendrive recusou, e `None` se ele parou de responder.
    fn mandar(&mut self, i: usize, n: usize, comando: Comando) -> Option<bool> {
        let vaga = self.aparelhos[i].as_ref()?.vaga;
        let f = self.aparelhos[i].as_mut()?.funcoes[n].as_mut()?;
        let (ponta, base) = (f.ponta, f.dados);
        let Papel::Pendrive { etiqueta, saida, .. } = &mut f.papel else { return None };
        *etiqueta = etiqueta.wrapping_add(1);
        let (etiqueta, leva) = (*etiqueta, saida.0);
        let recados = base + (PAGINAS_DE_DADOS * PAGINA) as u64;
        // SAFETY: o quadro dos recados é só deste pendrive, e nada está em andamento.
        unsafe { (recados as *mut [u8; arm::PEDIDO]).write_volatile(comando.pedido(etiqueta)) };
        let pedido = saida.1.por([recados as u32, (recados >> 32) as u32, arm::PEDIDO as u32, NORMAL << 10 | 1 << 5]);
        self.tocar(vaga, leva);
        if !matches!(self.aguardar(pedido, 5000), Some((CERTO, ..))) {
            return self.reiniciar_pendrive(i, n);
        }
        let (tamanho, entra) = comando.dados();
        let mut inteiro = true;
        if tamanho > 0 {
            let f = self.aparelhos[i].as_mut()?.funcoes[n].as_mut()?;
            let Papel::Pendrive { saida, .. } = &mut f.papel else { return None };
            let (anel, qual) = if entra { (&mut f.anel, ponta) } else { (&mut saida.1, leva) };
            let mut ultimo = 0;
            for feito in (0..tamanho).step_by(PAGINA) {
                let pedaco = (tamanho - feito).min(PAGINA as u32);
                let fim = feito + pedaco == tamanho;
                let restam = (tamanho - feito - pedaco).div_ceil(512).min(31);
                let onde = base + feito as u64;
                // No meio, liga ao próximo; no fim, avisa.
                let marcas = if fim { 1 << 5 } else { 1 << 4 };
                ultimo = anel.por([onde as u32, (onde >> 32) as u32, pedaco | restam << 17, NORMAL << 10 | marcas]);
            }
            self.tocar(vaga, qual);
            match self.aguardar(ultimo, 10_000) {
                Some((CERTO, ..)) => {}
                _ => {
                    inteiro = false;
                    self.recuperar(i, qual)?;
                    let endereco = if entra { 0x80 | (ponta / 2) } else { leva / 2 };
                    self.controlar(i, [2, 1, 0, 0, endereco, 0], 0, 0)?;
                }
            }
        }
        for vez in 0..2 {
            let f = self.aparelhos[i].as_mut()?.funcoes[n].as_mut()?;
            let onde = recados + 64;
            let pedido = f.anel.por([onde as u32, (onde >> 32) as u32, arm::RESPOSTA as u32, NORMAL << 10 | 1 << 5]);
            self.tocar(vaga, ponta);
            if let Some((CERTO, ..)) = self.aguardar(pedido, 10_000) {
                let resposta: [u8; arm::RESPOSTA] = copiar(onde);
                return match arm::conferir(&resposta, etiqueta) {
                    Some(certo) => Some(certo && inteiro),
                    None => self.reiniciar_pendrive(i, n),
                };
            }
            if vez == 0 {
                self.recuperar(i, ponta)?;
                self.controlar(i, [2, 1, 0, 0, 0x80 | (ponta / 2), 0], 0, 0)?;
            }
        }
        self.reiniciar_pendrive(i, n)
    }

    /// Recomeça a conversa do zero. O comando interrompido conta como recusado.
    fn reiniciar_pendrive(&mut self, i: usize, n: usize) -> Option<bool> {
        let f = self.aparelhos[i].as_ref()?.funcoes[n].as_ref()?;
        let Papel::Pendrive { saida, .. } = f.papel else { return None };
        let (ponta, leva) = (f.ponta, saida.0);
        self.controlar(i, [0x21, 0xFF, 0, 0, 0, 0], 0, 0)?;
        for (p, endereco) in [(ponta, 0x80 | (ponta / 2)), (leva, leva / 2)] {
            self.recuperar(i, p);
            self.controlar(i, [2, 1, 0, 0, endereco, 0], 0, 0)?;
        }
        Some(false)
    }
}

/// Onde o kernel anota, no quadro do relato, o que chegou.
const CHEGADA: u64 = PAGINA as u64 - 4;

/// Intervalo no formato do controlador: potência de dois de 125 microssegundos.
fn intervalo(p: &Ponta, velocidade: u32) -> u32 {
    match (p.interrupcao, velocidade) {
        (false, _) => 0,
        (_, 1 | 2) => (p.intervalo.max(1) as u32 * 8).ilog2().clamp(3, 10),
        _ => p.intervalo.clamp(1, 16) as u32 - 1,
    }
}

/// Pede o controlador de volta ao firmware, que o usava para o teclado antes do sistema.
fn soltar_do_firmware(base: u64, tamanho: u64, primeira: u32) {
    let mut onde = primeira as u64 * 4;
    for _ in 0..32 {
        if onde == 0 || onde + 8 > tamanho {
            return;
        }
        // SAFETY: a posição foi conferida contra o tamanho mapeado.
        unsafe {
            let ficha = ler(base + onde);
            if ficha & 0xFF == 1 {
                escrever(base + onde, ficha | 1 << 24);
                esperar(1000, || ler(base + onde) & 1 << 16 == 0);
                // Sem interrupções de gerência, mesmo que o firmware não tenha respondido.
                let avisos = ler(base + onde + 4);
                escrever(base + onde + 4, avisos & 0x001F_1FEE & !0xE01F | 7 << 29);
                return;
            }
            onde = if ficha >> 8 & 0xFF == 0 { 0 } else { onde + (ficha >> 8 & 0xFF) as u64 * 4 };
        }
    }
}

const _: () = assert!(PAGINA == 4096 && LOTE * 512 == PAGINAS_DE_DADOS * PAGINA);
