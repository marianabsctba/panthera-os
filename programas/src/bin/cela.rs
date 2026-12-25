//! Examinador: olha um arquivo desconhecido sem poder tocar em mais nada.
#![no_std]
#![no_main]

use core::slice;

use programas::*;
use vigia_nucleo::exame::{examinar, MAIOR};
use vigia_nucleo::regras::{Regras, MAIOR_PACOTE};

const PAGINA: u64 = 4096;

#[no_mangle]
extern "sysv64" fn efi_main(laudo: u64, tamanho: u64, do_nome: u64, das_regras: u64) -> ! {
    let (tamanho, do_nome, das_regras) = (tamanho as usize, do_nome as usize, das_regras as usize);
    if tamanho > MAIOR || do_nome as u64 > PAGINA || das_regras > MAIOR_PACOTE {
        sair(saida::ERRADO);
    }
    // SAFETY: o kernel mapeou o nome na primeira página, o arquivo a partir da segunda e as
    // regras em outro endereço, com estes tamanhos e só para este programa.
    let (nome, dados, regras) = unsafe {
        (
            slice::from_raw_parts(VISITA as *const u8, do_nome),
            slice::from_raw_parts_mut((VISITA + PAGINA) as *mut u8, tamanho),
            slice::from_raw_parts(REGRAS as *const u8, das_regras),
        )
    };
    let regras = core::str::from_utf8(regras).ok().and_then(|r| Regras::ler(r).ok()).unwrap_or_default();
    let bytes = examinar(core::str::from_utf8(nome).unwrap_or("?"), dados, regras).em_bytes();
    chamar(LAUDAR, laudo, bytes.as_ptr() as u64, 0);
    sair(saida::CERTO)
}
