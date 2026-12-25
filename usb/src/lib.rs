//! Entende o que os aparelhos USB dizem. Tudo que chega aqui veio de fora e pode ser mentira:
//! nenhuma leitura confia nos tamanhos declarados.
#![cfg_attr(not(test), no_std)]

pub mod armazenamento;
pub mod descritor;
pub mod mouse;
pub mod teclado;
