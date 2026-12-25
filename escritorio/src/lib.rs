//! O que o Texto, a Planilha e a Calculadora sabem fazer, sem depender do sistema.
#![cfg_attr(not(test), no_std)]

pub mod formula;
pub mod linha;
pub mod numero;
pub mod pdf;
pub mod planilha;
pub mod saida;
pub mod texto;
