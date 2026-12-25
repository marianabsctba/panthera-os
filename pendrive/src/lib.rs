//! Como o Panthera OS ocupa um pendrive.
//!
//! O pendrive tem três partes em posições fixas: a dos arquivos exportados, que o Windows lê; a de
//! partida, de onde o computador liga o sistema; e a dos dados, cifrada.
#![cfg_attr(not(test), no_std)]

pub mod fat;
pub mod frase;
pub mod tranca;

use gaveta::{Disco, Falha, SETOR};

/// Um pedaço do pendrive.
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub struct Parte {
    /// Primeiro setor.
    pub inicio: u32,
    /// Quantidade de setores.
    pub setores: u32,
    /// Código na tabela de partes do pendrive.
    pub tipo: u8,
}

/// Arquivos exportados.
pub const EXPORTADOS: Parte = Parte { inicio: 2048, setores: 128 << 11, tipo: 0x0E };
/// O sistema.
pub const PARTIDA: Parte = Parte { inicio: EXPORTADOS.inicio + EXPORTADOS.setores, setores: 16 << 11, tipo: 0xEF };
/// Tranca e dados cifrados.
pub const DADOS: Parte = Parte { inicio: PARTIDA.inicio + PARTIDA.setores, setores: 26 << 11, tipo: 0xDA };
/// Tamanho mínimo do pendrive.
pub const TOTAL: u32 = DADOS.inicio + DADOS.setores;
/// Onde começam as gavetas, dentro da parte dos dados.
pub const GAVETAS: u32 = 2048;
const _: () = assert!(GAVETAS + gaveta::SETORES <= DADOS.setores);

const TABELA: usize = 446;

/// Escreve a tabela de partes no primeiro setor.
pub fn escrever_tabela(setor: &mut [u8; SETOR]) {
    for (i, p) in [EXPORTADOS, PARTIDA, DADOS].into_iter().enumerate() {
        let e = &mut setor[TABELA + i * 16..][..16];
        // As posições antigas, em cilindros, ficam no valor que manda usar os setores.
        e.copy_from_slice(&[0, 0xFE, 0xFF, 0xFF, p.tipo, 0xFE, 0xFF, 0xFF, 0, 0, 0, 0, 0, 0, 0, 0]);
        e[8..12].copy_from_slice(&p.inicio.to_le_bytes());
        e[12..].copy_from_slice(&p.setores.to_le_bytes());
    }
    setor[510..].copy_from_slice(&[0x55, 0xAA]);
}

/// Diz se o disco é um pendrive do Panthera OS. Só lê: a resposta decide se o sistema pode
/// gravar nele, então tudo precisa bater.
pub fn e_nosso(disco: &mut impl Disco) -> Result<bool, Falha> {
    let (mut certo, mut setor) = ([0; SETOR], [0; SETOR]);
    escrever_tabela(&mut certo);
    disco.ler(0, &mut setor)?;
    if setor[TABELA..] != certo[TABELA..] {
        return Ok(false);
    }
    disco.ler(DADOS.inicio, &mut setor)?;
    Ok(setor == tranca::ficha())
}
