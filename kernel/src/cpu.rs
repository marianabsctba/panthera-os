//! Instruções do processador.
use core::arch::asm;
use core::arch::x86_64::{__cpuid, _rdrand64_step};

use nucleo::Entropia;

/// Para a máquina de vez.
pub fn parar() -> ! {
    loop {
        // SAFETY: desligar interrupções e dormir não acessa memória.
        unsafe { asm!("cli", "hlt", options(nomem, nostack)) };
    }
}

/// Escreve um byte em uma porta de E/S.
///
/// # Safety
/// A porta precisa pertencer a um dispositivo que o chamador controla.
pub unsafe fn escrever_porta(porta: u16, valor: u8) {
    // SAFETY: garantido pelo chamador.
    unsafe { asm!("out dx, al", in("dx") porta, in("al") valor, options(nomem, nostack, preserves_flags)) };
}

/// Lê um byte de uma porta de E/S.
///
/// # Safety
/// A porta precisa pertencer a um dispositivo que o chamador controla.
pub unsafe fn ler_porta(porta: u16) -> u8 {
    let valor;
    // SAFETY: garantido pelo chamador.
    unsafe { asm!("in al, dx", in("dx") porta, out("al") valor, options(nomem, nostack, preserves_flags)) };
    valor
}

/// Aleatoriedade do processador (RDRAND). Sem a instrução, não há entropia.
pub struct EntropiaCpu {
    disponivel: bool,
}

impl EntropiaCpu {
    pub fn nova() -> Self {
        Self { disponivel: __cpuid(1).ecx & (1 << 30) != 0 }
    }

    fn palavra(&self) -> Option<u64> {
        if !self.disponivel {
            return None;
        }
        let mut valor = 0;
        // A Intel recomenda dez tentativas antes de considerar a fonte quebrada.
        // SAFETY: o suporte a RDRAND foi conferido por CPUID.
        (0..10).any(|_| unsafe { _rdrand64_step(&mut valor) } == 1).then_some(valor)
    }
}

impl Entropia for EntropiaCpu {
    fn sortear(&mut self) -> Option<u128> {
        Some((self.palavra()? as u128) << 64 | self.palavra()? as u128)
    }
}
