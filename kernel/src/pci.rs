//! Configuração dos aparelhos ligados ao barramento PCI.
use crate::cpu::{escrever_porta32, ler_porta32};

pub const COMANDO: u32 = 0x04;
/// Um aparelho: barramento, posição e função, juntos.
pub type Lugar = u32;

pub fn ler(lugar: Lugar, registro: u32) -> u32 {
    // SAFETY: as portas de configuração PCI são usadas só por este módulo.
    unsafe {
        escrever_porta32(0xCF8, 1 << 31 | lugar << 8 | registro);
        ler_porta32(0xCFC)
    }
}

pub fn escrever(lugar: Lugar, registro: u32, valor: u32) {
    // SAFETY: idem. Cada driver só configura o aparelho que encontrou.
    unsafe {
        escrever_porta32(0xCF8, 1 << 31 | lugar << 8 | registro);
        escrever_porta32(0xCFC, valor);
    }
}

/// Todos os aparelhos, em todos os barramentos.
pub fn todos() -> impl Iterator<Item = Lugar> {
    (0..1u32 << 13).flat_map(|posicao| {
        let primeira = posicao << 3;
        let funcoes = match ler(primeira, 0) & 0xFFFF {
            0xFFFF => 0,
            // O bit 23 diz se há mais de uma função.
            _ if ler(primeira, 0x0C) & 1 << 23 != 0 => 8,
            _ => 1,
        };
        (primeira..primeira + funcoes).filter(|l| ler(*l, 0) & 0xFFFF != 0xFFFF)
    })
}
