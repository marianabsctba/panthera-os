//! Chamadas ao kernel para os programas em modo usuário.
#![no_std]

pub mod desenho;
pub mod janela;

use core::arch::asm;
use core::cell::UnsafeCell;
use core::sync::atomic::{AtomicBool, Ordering};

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

/// Entrega um segredo do cofre ao objeto do handle, sem vê-lo. `false` se o kernel negar.
pub fn usar_token(destino: u64, token: u128) -> bool {
    chamar(USAR_TOKEN, destino, token as u64, (token >> 64) as u64) != NEGADO
}

/// Dado global grande demais para a pilha, com um único dono.
pub struct Unico<T> {
    dado: UnsafeCell<T>,
    tomado: AtomicBool,
}

// SAFETY: `tomar` entrega o dado uma vez só.
unsafe impl<T> Sync for Unico<T> {}

impl<T> Unico<T> {
    /// Guarda o valor inicial.
    pub const fn novo(dado: T) -> Self {
        Self { dado: UnsafeCell::new(dado), tomado: AtomicBool::new(false) }
    }

    /// Entrega o dado ao dono. Só funciona uma vez.
    #[allow(clippy::mut_from_ref)] // a troca atômica garante um dono só
    pub fn tomar(&'static self) -> &'static mut T {
        assert!(!self.tomado.swap(true, Ordering::SeqCst));
        // SAFETY: a troca acima garante que não existe outra referência.
        unsafe { &mut *self.dado.get() }
    }
}

/// Um acesso do próprio processo.
#[derive(Clone, Copy)]
pub struct Acesso {
    /// Número a usar nas chamadas.
    pub handle: u64,
    /// Bits `DIREITO_*`.
    pub direitos: u8,
}

/// Percorre os acessos do próprio processo.
pub fn acessos() -> impl Iterator<Item = Acesso> {
    (0..).map_while(|posicao| {
        let mut e = [0u8; ENTRADA];
        let n = chamar(LISTAR, posicao, e.as_mut_ptr() as u64, e.len() as u64);
        let (handle, resto) = e.split_first_chunk()?;
        (n == ENTRADA as u64).then_some(Acesso { handle: u64::from_le_bytes(*handle), direitos: resto[0] })
    })
}

#[panic_handler]
fn panico(_: &core::panic::PanicInfo) -> ! {
    sair(saida::PANICO)
}
