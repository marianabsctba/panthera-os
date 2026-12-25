//! Relógio local do processador (APIC): tira a vez de quem não a devolve.
use core::arch::x86_64::_rdtsc;
use core::sync::atomic::{AtomicU64, Ordering::Relaxed};

use crate::cpu::{escrever_msr, escrever_porta, ler_msr, ler_porta};

const MSR_BASE: u32 = 0x1B;
const LIGADO: u64 = 1 << 11;
const MODO_X2: u64 = 1 << 10;

const FIM_DE_INTERRUPCAO: u32 = 0xB0;
const ESPURIA: u32 = 0xF0;
const LVT: [u32; 4] = [0x320, 0x350, 0x360, 0x370];
const TEMPORIZADOR: u32 = 0x320;
const CONTAGEM_INICIAL: u32 = 0x380;
const CONTAGEM_ATUAL: u32 = 0x390;
const DIVISOR: u32 = 0x3E0;
const MASCARADO: u32 = 1 << 16;
const PERIODICO: u32 = 1 << 17;

/// Página dos registradores, que o kernel precisa mapear.
pub fn pagina() -> u64 {
    // SAFETY: todo processador x86-64 tem este MSR.
    unsafe { ler_msr(MSR_BASE) & 0x000F_FFFF_FFFF_F000 }
}

pub struct Relogio {
    base: u64,
    x2: bool,
}

impl Relogio {
    /// Liga o relógio com um pulso a cada 5 ms, aproximadamente.
    ///
    /// # Safety
    /// [`pagina`] precisa estar mapeada, com as interrupções desligadas e sem outro dono.
    pub unsafe fn iniciar(vetor: u8, vetor_espurio: u8) -> Self {
        // SAFETY: MSR presente em todo x86-64; só garante que o APIC está ligado.
        let estado = unsafe {
            let estado = ler_msr(MSR_BASE);
            escrever_msr(MSR_BASE, estado | LIGADO);
            estado
        };
        let r = Self { base: pagina(), x2: estado & MODO_X2 != 0 };
        // SAFETY: os controladores antigos (PIC) são só do kernel; aqui ficam mudos.
        unsafe {
            escrever_porta(0x21, 0xFF);
            escrever_porta(0xA1, 0xFF);
        }
        for registro in LVT {
            r.escrever(registro, MASCARADO | 0xFF);
        }
        // Prioridade zero: aceita qualquer interrupção.
        r.escrever(0x80, 0);
        r.escrever(ESPURIA, 1 << 8 | vetor_espurio as u32);
        // Descarta o que o firmware deixou pendente de confirmação.
        for _ in 0..256 {
            r.confirmar();
        }
        r.escrever(DIVISOR, 0b0011);
        r.escrever(CONTAGEM_INICIAL, u32::MAX);
        esperar_10_ms();
        let gasto = u32::MAX - r.ler(CONTAGEM_ATUAL);
        r.escrever(CONTAGEM_INICIAL, 0);
        assert!(gasto > 1000, "relógio do processador não mediu o tempo");
        r.escrever(TEMPORIZADOR, PERIODICO | vetor as u32);
        r.escrever(CONTAGEM_INICIAL, gasto / 2);
        r
    }

    /// Avisa que a interrupção foi tratada.
    pub fn confirmar(&self) {
        self.escrever(FIM_DE_INTERRUPCAO, 0);
    }

    fn escrever(&self, registro: u32, valor: u32) {
        // SAFETY: `iniciar` garante a página mapeada, e `x2` diz qual interface está ativa.
        unsafe {
            if self.x2 {
                escrever_msr(0x800 + (registro >> 4), valor as u64);
            } else {
                ((self.base + registro as u64) as *mut u32).write_volatile(valor);
            }
        }
    }

    fn ler(&self, registro: u32) -> u32 {
        // SAFETY: idem.
        unsafe {
            if self.x2 {
                ler_msr(0x800 + (registro >> 4)) as u32
            } else {
                ((self.base + registro as u64) as *const u32).read_volatile()
            }
        }
    }
}

/// Hora e minuto do relógio da máquina, que o QEMU mantém no horário local.
pub fn hora() -> Option<(u32, u32)> {
    fn registro(n: u8) -> u8 {
        // SAFETY: as portas do relógio de tempo real são usadas só aqui. O bit 7 mantém as
        // interrupções não mascaráveis desligadas durante a leitura.
        unsafe {
            escrever_porta(0x70, 0x80 | n);
            ler_porta(0x71)
        }
    }
    let atualizando = registro(0x0A) & 0x80 != 0;
    let (hora, minuto, formato) = (registro(4), registro(2), registro(0x0B));
    let valor = |v: u8| if formato & 4 != 0 { v } else { (v >> 4) * 10 + (v & 15) } as u32;
    let tarde = formato & 2 == 0 && hora & 0x80 != 0;
    let mut h = valor(hora & 0x7F);
    if formato & 2 == 0 {
        h = h % 12 + if tarde { 12 } else { 0 };
    }
    let m = valor(minuto);
    (!atualizando && h < 24 && m < 60).then_some((h, m))
}

/// Giros do contador do processador em 10 ms.
static GIROS: AtomicU64 = AtomicU64::new(0);

fn contador() -> u64 {
    // SAFETY: todo x86-64 tem este contador, e o kernel pode lê-lo.
    unsafe { _rdtsc() }
}

/// Mede o contador do processador com uma espera de 10 ms do firmware, a única que toda máquina
/// oferece. O temporizador antigo (PIT) vem desligado em computadores novos.
pub fn medir(mut esperar_10_ms: impl FnMut()) {
    // A espera só pode atrasar, então a menor medida é a mais próxima da verdade.
    let menor = (0..3).map(|_| {
        let inicio = contador();
        esperar_10_ms();
        contador().wrapping_sub(inicio)
    });
    GIROS.store(menor.min().unwrap_or(0), Relaxed);
}

/// Espera pelo menos este tempo.
pub fn esperar_us(us: usize) {
    let (inicio, giros) = (contador(), GIROS.load(Relaxed) as u128 * us as u128 / 10_000);
    while (contador().wrapping_sub(inicio) as u128) < giros {
        core::hint::spin_loop();
    }
}

pub fn esperar_10_ms() {
    esperar_us(10_000);
}
