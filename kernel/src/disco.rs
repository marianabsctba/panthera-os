//! Disco IDE primário, lido e gravado um setor por vez.
use core::arch::asm;

use gaveta::{Disco, Falha, SETOR, SETORES};

use crate::cpu::{escrever_porta, ler_porta};

const BASE: u16 = 0x1F0;
const CONTROLE: u16 = 0x3F6;
const OCUPADO: u8 = 0x80;
const PRONTO: u8 = 0x08;
const ERRO: u8 = 0x21;

pub struct Ide(());

impl Ide {
    /// Procura o disco das gavetas. `None` se não houver ou se for pequeno demais.
    pub fn procurar() -> Option<Self> {
        let mut d = Self(());
        // SAFETY: as portas do disco são usadas só por este módulo.
        unsafe {
            escrever_porta(CONTROLE, 2);
            escrever_porta(BASE + 6, 0xE0);
            // Sem controlador, a porta devolve todos os bits ligados.
            if ler_porta(BASE + 7) == 0xFF {
                return None;
            }
        }
        d.comandar(0, 0xEC);
        // SAFETY: idem.
        if unsafe { ler_porta(BASE + 7) } == 0 {
            return None;
        }
        let mut ficha = [0; SETOR];
        d.receber(&mut ficha).ok()?;
        let setores = u32::from_le_bytes([ficha[120], ficha[121], ficha[122], ficha[123]]);
        (setores >= SETORES).then_some(d)
    }

    fn comandar(&mut self, setor: u32, comando: u8) {
        let s = setor.to_le_bytes();
        for (i, valor) in [(2, 1), (3, s[0]), (4, s[1]), (5, s[2]), (6, 0xE0 | s[3] & 15), (7, comando)] {
            // SAFETY: as portas do disco são usadas só por este módulo.
            unsafe { escrever_porta(BASE + i, valor) };
        }
        // O estado leva 400 ns para valer: quatro leituras de porta.
        for _ in 0..4 {
            // SAFETY: idem.
            unsafe { ler_porta(CONTROLE) };
        }
    }

    fn esperar(&mut self, bits: u8) -> Result<(), Falha> {
        for _ in 0..20_000_000 {
            // SAFETY: idem.
            let estado = unsafe { ler_porta(BASE + 7) };
            if estado & OCUPADO == 0 {
                if estado & ERRO != 0 {
                    break;
                }
                if estado & bits == bits {
                    return Ok(());
                }
            }
        }
        Err(Falha::Disco)
    }

    fn receber(&mut self, dados: &mut [u8; SETOR]) -> Result<(), Falha> {
        self.esperar(PRONTO)?;
        // SAFETY: grava exatamente um setor no destino.
        unsafe {
            asm!("rep insd", in("dx") BASE, inout("rdi") dados.as_mut_ptr() => _,
                inout("rcx") SETOR / 4 => _, options(nostack, preserves_flags));
        }
        Ok(())
    }
}

impl Disco for Ide {
    fn ler(&mut self, setor: u32, dados: &mut [u8; SETOR]) -> Result<(), Falha> {
        self.comandar(setor, 0x20);
        self.receber(dados)
    }

    fn gravar(&mut self, setor: u32, dados: &[u8; SETOR]) -> Result<(), Falha> {
        self.comandar(setor, 0x30);
        self.esperar(PRONTO)?;
        // SAFETY: lê exatamente um setor da origem.
        unsafe {
            asm!("rep outsd", in("dx") BASE, inout("rsi") dados.as_ptr() => _,
                inout("rcx") SETOR / 4 => _, options(nostack, readonly, preserves_flags));
        }
        self.esperar(0)
    }

    fn confirmar(&mut self) -> Result<(), Falha> {
        self.comandar(0, 0xE7);
        self.esperar(0)
    }
}
