//! Chamadas ao kernel para os programas em modo usuário.
#![no_std]

use core::arch::asm;

pub use abi::*;

/// Faz uma chamada ao kernel.
pub fn chamar(numero: u64, a: u64, b: u64, c: u64) -> u64 {
    let resposta;
    // SAFETY: o kernel preserva os demais registradores e só escreve nos trechos
    // que as funções abaixo passam como `&mut`.
    unsafe {
        asm!("int 0x50", inlateout("rax") numero => resposta,
            in("rdi") a, in("rsi") b, in("rdx") c, options(nostack))
    };
    resposta
}

/// Encerra o processo.
pub fn sair(codigo: u64) -> ! {
    loop {
        chamar(SAIR, codigo, 0, 0);
    }
}

/// Passa a vez a outro processo.
pub fn ceder() {
    chamar(CEDER, 0, 0, 0);
}

/// Lê um objeto; `None` se o kernel negar.
pub fn ler(handle: u64, destino: &mut [u8]) -> Option<usize> {
    let n = chamar(LER, handle, destino.as_mut_ptr() as u64, destino.len() as u64);
    (n != NEGADO).then_some(n as usize)
}

/// Escreve em um objeto; `None` se o kernel negar.
pub fn escrever(handle: u64, dados: &[u8]) -> Option<usize> {
    let n = chamar(ESCREVER, handle, dados.as_ptr() as u64, dados.len() as u64);
    (n != NEGADO).then_some(n as usize)
}

#[panic_handler]
fn panico(_: &core::panic::PanicInfo) -> ! {
    sair(saida::PANICO)
}
