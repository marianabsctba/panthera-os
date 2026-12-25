//! Portas seriais: COM1 é o diário, e COM2 é a passagem para o Windows.
use core::fmt;

use teclado::Leiaute;

use crate::cpu::{escrever_porta, ler_porta};

const COM1: u16 = 0x3F8;

const COM2: u16 = 0x2F8;

fn preparar(porta: u16) {
    // 115200 baud, 8 bits, sem paridade, FIFO ligada, sem interrupções.
    for (deslocamento, valor) in [(1, 0), (3, 0x80), (0, 1), (1, 0), (3, 3), (2, 0xC7), (4, 3)] {
        // SAFETY: as portas seriais são usadas só por este módulo.
        unsafe { escrever_porta(porta + deslocamento, valor) };
    }
}

fn enviar(porta: u16, byte: u8) {
    // Espera limitada: uma serial travada não pode travar o sistema.
    for _ in 0..100_000 {
        // SAFETY: as portas seriais são usadas só por este módulo.
        if unsafe { ler_porta(porta + 5) } & 0x20 != 0 {
            break;
        }
    }
    // SAFETY: idem.
    unsafe { escrever_porta(porta, byte) };
}

/// O que o programa que abriu a máquina virtual conta ao kernel.
pub struct Apresentacao {
    pub chave: [u8; 32],
    pub leiaute: Leiaute,
}

/// Única passagem para fora da máquina virtual (COM2): traz a chave do disco e leva os
/// arquivos que a pessoa deixou sair.
pub struct Passagem(());

impl Passagem {
    /// Pede a chave. `None` se não houver ninguém do outro lado.
    pub fn abrir() -> Option<(Self, Apresentacao)> {
        const PERGUNTA: &[u8] = b"\nPANTHERA?\n";
        const RESPOSTA: usize = 66;
        // O QEMU no Windows descarta o que não cabe na fila da serial, de 16 bytes.
        const PEDACO: usize = 8;
        const MAIS: &[u8] = b"\nMAIS\n";
        const SEGUNDOS: usize = 3;
        preparar(COM2);
        // SAFETY: registro de rascunho da serial; sem serial, a leitura devolve outra coisa.
        let existe = unsafe {
            escrever_porta(COM2 + 7, 0x5A);
            ler_porta(COM2 + 7) == 0x5A
        };
        if !existe {
            return None;
        }
        PERGUNTA.iter().for_each(|b| enviar(COM2, *b));
        let (mut resposta, mut n) = ([0u8; RESPOSTA], 0);
        for _ in 0..SEGUNDOS * 100 {
            // SAFETY: idem.
            while n < RESPOSTA && unsafe { ler_porta(COM2 + 5) } & 1 != 0 {
                // SAFETY: idem.
                resposta[n] = unsafe { ler_porta(COM2) };
                n += 1;
                if n.is_multiple_of(PEDACO) {
                    MAIS.iter().for_each(|b| enviar(COM2, *b));
                }
            }
            if n == RESPOSTA {
                break;
            }
            crate::relogio::esperar_10_ms();
        }
        let digito = |b: u8| (b as char).to_digit(16).map(|d| d as u8);
        let mut chave = [0; 32];
        for (byte, par) in chave.iter_mut().zip(resposta.as_chunks::<2>().0) {
            *byte = digito(par[0])? << 4 | digito(par[1])?;
        }
        let leiaute = match resposta[64] {
            b'A' => Leiaute::Abnt2,
            b'I' => Leiaute::Internacional,
            b'U' => Leiaute::Americano,
            _ => return None,
        };
        resposta.fill(0);
        core::hint::black_box(&resposta);
        Some((Self(()), Apresentacao { chave, leiaute }))
    }

    /// Conta algo ao Windows em uma linha. Quebras de linha no meio viram espaço.
    pub fn contar(&mut self, linha: fmt::Arguments) {
        struct Reta;
        impl fmt::Write for Reta {
            fn write_str(&mut self, s: &str) -> fmt::Result {
                s.bytes().for_each(|b| enviar(COM2, if b == b'\n' { b' ' } else { b }));
                Ok(())
            }
        }
        enviar(COM2, b'\n');
        let _ = fmt::write(&mut Reta, linha);
        enviar(COM2, b'\n');
    }

    /// Envia um arquivo com tamanho e soma de conferência.
    pub fn enviar(&mut self, tipo: u64, partes: impl Iterator<Item = u8> + Clone, tamanho: usize) {
        let soma = partes.clone().fold(0xCBF2_9CE4_8422_2325u64, |s, b| {
            (s ^ b as u64).wrapping_mul(0x100_0000_01B3)
        });
        let _ = fmt::write(self, format_args!("\nARQUIVO {tipo} {tamanho} {soma:016x}\n"));
        partes.for_each(|b| enviar(COM2, b));
    }
}

impl fmt::Write for Passagem {
    fn write_str(&mut self, s: &str) -> fmt::Result {
        s.bytes().for_each(|b| enviar(COM2, b));
        Ok(())
    }
}

pub struct Serial;

impl Serial {
    pub fn iniciar() -> Self {
        preparar(COM1);
        Self
    }
}

impl fmt::Write for Serial {
    fn write_str(&mut self, s: &str) -> fmt::Result {
        for b in s.bytes() {
            enviar(COM1, b);
        }
        Ok(())
    }
}
