//! Discos IDE do primeiro canal: o das gavetas e o que traz arquivos do Windows para examinar.
use core::arch::asm;

use gaveta::{Disco, Falha, SETOR};

use crate::cpu::{escrever_porta, ler_porta};

const BASE: u16 = 0x1F0;
const CONTROLE: u16 = 0x3F6;
const OCUPADO: u8 = 0x80;
const PRONTO: u8 = 0x08;
const ERRO: u8 = 0x21;

/// Setores que cabem em uma leitura em bloco.
pub const BLOCO: usize = 16;

#[derive(Clone, Copy)]
pub enum Unidade {
    Gavetas = 0xE0,
    Visitas = 0xF0,
}

pub struct Ide(Unidade);

impl Ide {
    /// Procura um disco. `None` se não houver ou se tiver menos do que `minimo` setores.
    pub fn procurar(unidade: Unidade, minimo: u32) -> Option<Self> {
        let mut d = Self(unidade);
        // SAFETY: as portas do disco são usadas só por este módulo.
        unsafe {
            escrever_porta(CONTROLE, 2);
            escrever_porta(BASE + 6, unidade as u8);
            // Sem controlador, a porta devolve todos os bits ligados.
            if ler_porta(BASE + 7) == 0xFF {
                return None;
            }
        }
        d.comandar(0, 1, 0xEC);
        // SAFETY: idem.
        if unsafe { ler_porta(BASE + 7) } == 0 {
            return None;
        }
        let mut ficha = [0; SETOR];
        d.receber(&mut ficha).ok()?;
        let setores = u32::from_le_bytes([ficha[120], ficha[121], ficha[122], ficha[123]]);
        (setores >= minimo).then_some(d)
    }

    fn comandar(&mut self, setor: u32, quantos: u8, comando: u8) {
        let (s, unidade) = (setor.to_le_bytes(), self.0 as u8);
        for (i, valor) in [(6, unidade | s[3] & 15), (2, quantos), (3, s[0]), (4, s[1]), (5, s[2]), (7, comando)] {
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

    /// Lê vários setores seguidos de uma vez só.
    pub fn ler_bloco(&mut self, setor: u32, dados: &mut [u8; BLOCO * SETOR]) -> Result<(), Falha> {
        self.comandar(setor, BLOCO as u8, 0xC4);
        self.receber(dados)
    }

    fn receber<const N: usize>(&mut self, dados: &mut [u8; N]) -> Result<(), Falha> {
        const { assert!(N.is_multiple_of(SETOR)) };
        self.esperar(PRONTO)?;
        // SAFETY: grava exatamente `N` bytes no destino.
        unsafe {
            asm!("rep insd", in("dx") BASE, inout("rdi") dados.as_mut_ptr() => _,
                inout("rcx") N / 4 => _, options(nostack, preserves_flags));
        }
        Ok(())
    }
}

impl Disco for Ide {
    fn ler(&mut self, setor: u32, dados: &mut [u8; SETOR]) -> Result<(), Falha> {
        self.comandar(setor, 1, 0x20);
        self.receber(dados)
    }

    fn gravar(&mut self, setor: u32, dados: &[u8; SETOR]) -> Result<(), Falha> {
        self.comandar(setor, 1, 0x30);
        self.esperar(PRONTO)?;
        // SAFETY: lê exatamente um setor da origem.
        unsafe {
            asm!("rep outsd", in("dx") BASE, inout("rsi") dados.as_ptr() => _,
                inout("rcx") SETOR / 4 => _, options(nostack, readonly, preserves_flags));
        }
        self.esperar(0)
    }

    fn confirmar(&mut self) -> Result<(), Falha> {
        self.comandar(0, 1, 0xE7);
        self.esperar(0)
    }
}
