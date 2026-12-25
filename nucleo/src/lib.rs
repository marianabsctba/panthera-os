//! Núcleo de segurança do Panthera OS.
//!
//! Só decide: não toca em hardware, não aloca e não usa `unsafe`. O kernel
//! chama o [`Monitor`] antes de qualquer acesso, com a identidade do processo
//! obtida do próprio escalonador, nunca informada pelo processo.
#![cfg_attr(not(test), no_std)]

mod capacidade;
mod cofre;
mod monitor;
mod rotulo;

pub use capacidade::{Direitos, Handle};
pub use cofre::{Entropia, Token, TAMANHO_SEGREDO};
pub use monitor::{Acesso, Evento, Monitor, Motivo};
pub use rotulo::Rotulo;

/// Identidade de um processo, atribuída pelo kernel.
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub struct Processo(pub u16);

/// Identidade de um objeto protegido: arquivo, canal, dispositivo ou destino.
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub struct Objeto(pub u16);

/// Motivo interno de uma recusa. O processo só deve receber "negado".
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub enum Erro {
    /// Capability inexistente, revogada ou de outro processo.
    HandleInvalido,
    /// A capability não inclui o direito pedido.
    SemDireito,
    /// A operação levaria dados a um lugar que não pode recebê-los.
    FluxoProibido,
    /// Token inexistente, vencido, esgotado, de outro dono ou outro destino.
    TokenInvalido,
    /// Processo ou objeto não registrado, ou já registrado.
    Desconhecido,
    /// Não há espaço nas tabelas do núcleo.
    SemEspaco,
    /// Segredo vazio ou grande demais.
    TamanhoInvalido,
    /// A fonte de aleatoriedade falhou; nada foi criado.
    SemEntropia,
}
