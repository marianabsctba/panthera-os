//! Por onde os arquivos saem: pela passagem para o Windows ou para o pendrive.
use pendrive::fat;

use crate::disco::Fatia;
use crate::serial::{self, Passagem};

pub enum Saida {
    Windows(Passagem),
    Pendrive(Fatia),
    Nenhuma,
}

/// Um arquivo a caminho de fora.
#[allow(clippy::large_enum_variant, reason = "existe um por vez, na pilha, e o kernel não aloca memória")]
pub enum Envio<'a> {
    Windows(serial::Envio<'a>),
    Pendrive(fat::Novo<'a, Fatia>),
}

impl Saida {
    pub fn windows(&mut self) -> Option<&mut Passagem> {
        if let Self::Windows(p) = self { Some(p) } else { None }
    }

    /// Começa a enviar um arquivo. Depois é preciso pôr exatamente `tamanho` bytes e terminar.
    pub fn enviar(&mut self, tipo: u64, tamanho: usize) -> Option<Envio<'_>> {
        match self {
            Self::Windows(p) => Some(Envio::Windows(p.enviar(tipo, tamanho))),
            Self::Pendrive(f) => {
                let (nome, extensao): (&[u8], _) = if tipo == abi::CSV { (b"PLAN", b"CSV") } else { (b"TEXTO", b"PDF") };
                fat::Novo::criar(f, nome, extensao, tamanho).ok().map(Envio::Pendrive)
            }
            Self::Nenhuma => None,
        }
    }
}

impl Envio<'_> {
    pub fn por(&mut self, dados: &[u8]) {
        match self {
            Self::Windows(e) => e.por(dados),
            Self::Pendrive(e) => e.por(dados),
        }
    }

    /// Conclui o arquivo, ou o descarta se `vale` for falso.
    pub fn terminar(self, vale: bool) -> Option<()> {
        match self {
            Self::Windows(e) => {
                e.terminar(vale);
                vale.then_some(())
            }
            // Sem terminar, o arquivo nunca chega a aparecer na pasta.
            Self::Pendrive(e) => if vale { e.terminar().ok().map(|_| ()) } else { None },
        }
    }
}
