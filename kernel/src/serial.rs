//! Porta serial COM1, usada como diário do boot.
use core::fmt;

use crate::cpu::{escrever_porta, ler_porta};

const COM1: u16 = 0x3F8;

pub struct Serial;

impl Serial {
    pub fn iniciar() -> Self {
        // 115200 baud, 8 bits, sem paridade, FIFO ligada, sem interrupções.
        for (deslocamento, valor) in [(1, 0), (3, 0x80), (0, 1), (1, 0), (3, 3), (2, 0xC7), (4, 3)] {
            // SAFETY: COM1 é usada só por este módulo.
            unsafe { escrever_porta(COM1 + deslocamento, valor) };
        }
        Self
    }
}

impl fmt::Write for Serial {
    fn write_str(&mut self, s: &str) -> fmt::Result {
        for b in s.bytes() {
            // Espera limitada: uma serial travada não pode travar o sistema.
            for _ in 0..100_000 {
                // SAFETY: COM1 é usada só por este módulo.
                if unsafe { ler_porta(COM1 + 5) } & 0x20 != 0 {
                    break;
                }
            }
            // SAFETY: idem.
            unsafe { escrever_porta(COM1, b) };
        }
        Ok(())
    }
}
