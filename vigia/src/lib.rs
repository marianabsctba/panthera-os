//! Vigia, o XDR do Panthera OS.
//!
//! [`Motor`] junta os sinais que o kernel percebe em cada processo, forma um incidente e diz
//! como reagir. [`exame`] procura sinais de perigo em arquivos vindos de fora. Nada aqui toca
//! em hardware nem lê o conteúdo dos documentos da pessoa.
#![cfg_attr(not(test), no_std)]

pub mod assinatura;
pub mod exame;
mod motor;
pub mod regras;

pub use motor::{troca_radical, Incidente, Modo, Motor, Reacao, Sinal, LIMITE};

/// Nome curto, guardado sem alocar. O excesso é cortado.
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub struct Nome {
    bytes: [u8; 48],
    tamanho: usize,
}

impl Nome {
    /// Guarda o começo do texto, sem caracteres de controle.
    pub fn novo(texto: &str) -> Self {
        let mut n = Self { bytes: [0; 48], tamanho: 0 };
        for c in texto.chars() {
            // Inversores de direção também são trocados: eles disfarçam a extensão.
            let c = if c.is_control() || exame::inverte_texto(c) { '?' } else { c };
            let fim = n.tamanho + c.len_utf8();
            let Some(vaga) = n.bytes.get_mut(n.tamanho..fim) else { break };
            c.encode_utf8(vaga);
            n.tamanho = fim;
        }
        n
    }

    /// O nome guardado.
    pub fn texto(&self) -> &str {
        core::str::from_utf8(&self.bytes[..self.tamanho]).unwrap_or("?")
    }
}
