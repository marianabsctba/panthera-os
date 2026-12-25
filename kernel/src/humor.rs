//! O deboche da pantera. Só enfeita: nenhuma decisão de segurança depende daqui.
//!
//! Regra da casa: quando algo falha, a mensagem é séria e clara.
use nucleo::Entropia;

use crate::cpu::EntropiaCpu;

const FRASES: [&str; 12] = [
    "Quem invade não leva nada. Nem o cafezinho.",
    "Root? Aqui não tem. Nem pra mim.",
    "Confiança zero, autoestima mil.",
    "Pode entrar. Sair com alguma coisa é que são elas.",
    "O borrow checker brigou comigo para você dormir em paz.",
    "Invasor, sorria: você está sendo iludido.",
    "Aqui o menor privilégio é tão menor que ninguém achou.",
    "Seu exploit é muito importante para nós. Aguarde.",
    "Não é paranoia, é arquitetura.",
    "Trabalhe com o que ama e nunca mais confie em ninguém.",
    "Sem Linux, sem Unix e sem paciência para hacker.",
    "Zero-day aqui é o dia em que eu acordo sem café.",
];

/// Frase do boot. Sem entropia, fica com a primeira.
pub fn frase() -> &'static str {
    let n = EntropiaCpu::nova().sortear().unwrap_or(0);
    FRASES[(n % FRASES.len() as u128) as usize]
}
