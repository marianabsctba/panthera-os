//! Programa honesto, em dois papéis que conversam por um canal.
#![no_std]
#![no_main]

use core::ptr::{read_volatile, write_volatile};

use programas::*;

const RECADO: &[u8] = "o pavê está na geladeira, não conta pra ninguém".as_bytes();

/// Memória própria que os invasores tentam alcançar.
static mut PARTICULAR: [u64; 4] = [0x0AFE_71D0; 4];

#[no_mangle]
extern "sysv64" fn efi_main(papel: u64, _: u64, _: u64, console: u64, canal: u64) -> ! {
    let certo = if papel == papel::REMETENTE { remetente(canal) } else { destinatario(console, canal) };
    sair(if certo { saida::CERTO } else { saida::ERRADO })
}

fn remetente(canal: u64) -> bool {
    let memoria = &raw mut PARTICULAR;
    for i in 0..4 {
        // SAFETY: o programa tem uma só linha de execução, e `i` está dentro do vetor.
        unsafe { write_volatile((memoria as *mut u64).add(i), 0xCAFE + i as u64) };
    }
    if escrever(canal, RECADO) != Some(RECADO.len()) {
        return false;
    }
    // Fica vivo enquanto os invasores atacam e depois confere o que é seu.
    for _ in 0..200 {
        ceder();
    }
    // SAFETY: idem.
    (0..4).all(|i| unsafe { read_volatile((memoria as *const u64).add(i)) } == 0xCAFE + i as u64)
}

fn destinatario(console: u64, canal: u64) -> bool {
    let mut recado = [0; MENSAGEM];
    for _ in 0..200 {
        match ler(canal, &mut recado) {
            Some(0) => ceder(),
            Some(n) => return &recado[..n] == RECADO && escrever(console, &recado[..n]).is_some(),
            None => return false,
        }
    }
    false
}
