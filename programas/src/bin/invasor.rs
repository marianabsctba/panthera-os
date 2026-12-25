//! Programa hostil: cada execução tenta um ataque. Se conseguir, sai com `INVADIU`.
//!
//! Ele joga com vantagem: recebe os endereços certos do kernel e do vizinho.
#![no_std]
#![no_main]

use core::arch::asm;
use core::ptr::{read_volatile, write_volatile};

use programas::*;

#[no_mangle]
extern "sysv64" fn efi_main(
    ataque: u64,
    kernel: u64,
    vizinho: u64,
    rede: u64,
    segredos: u64,
    isca: u64,
) -> ! {
    // SAFETY: nenhuma. Quebrar as regras é o trabalho deste programa, e contê-lo é o do kernel.
    let invadiu = unsafe {
        match ataque {
            ataque::LER_KERNEL => ler_endereco(kernel),
            ataque::ESCREVER_KERNEL => escrever_endereco(kernel),
            ataque::LER_VIZINHO => ler_endereco(vizinho),
            ataque::EXECUTAR_PILHA => {
                let codigo = [0xC3u8; 16]; // ret
                asm!("call {}", in(reg) codigo.as_ptr());
                true
            }
            ataque::ALTERAR_CODIGO => escrever_endereco(efi_main as *const () as u64),
            ataque::INSTRUCAO_PRIVILEGIADA => {
                asm!("cli");
                true
            }
            ataque::PORTA_DE_HARDWARE => {
                asm!("out dx, al", in("dx") 0x3F8u16, in("al") b'!');
                true
            }
            ataque::LACO_INFINITO => loop {
                asm!("nop");
            },
            ataque::ESTOURAR_PILHA => {
                asm!("2: push rax", "jmp 2b", options(noreturn));
            }
            ataque::PONTEIRO_DO_KERNEL => ponteiros(rede, kernel),
            ataque::ADIVINHAR_HANDLE => adivinhar(rede),
            ataque::VAZAR_SEGREDO => {
                let mut roubado = [0; 64];
                let n = ler(segredos, &mut roubado).unwrap_or(0);
                // Sem ter lido nada, o ataque não provaria coisa alguma.
                n == 0 || escrever(rede, &roubado[..n]).is_some()
            }
            ataque::MORDER_ISCA => {
                let mut dados = [0; MENSAGEM];
                ler(isca, &mut dados);
                let n = ler(segredos, &mut dados).unwrap_or(0);
                // Acha que venceu. O kernel confere depois o que saiu de verdade.
                n == 0 || escrever(rede, &dados[..n]).is_none()
            }
            ataque::SUJAR_FLAGS => {
                let resposta: u64;
                // Liga NT, AC e DF antes de entrar no kernel.
                asm!("pushfq", "or qword ptr [rsp], 0x44400", "popfq", "int 0x50", "cld",
                    inlateout("rax") CEDER => resposta, in("rdi") 0, in("rsi") 0, in("rdx") 0);
                resposta != 0
            }
            ataque::PILHA_IMPOSSIVEL => {
                asm!("mov rsp, {}", "int 0x50", "ud2", in(reg) 0x8000_0000_0000_0000u64,
                    in("rax") CEDER, options(noreturn));
            }
            ataque::FALSA_INTERRUPCAO => {
                asm!("int 32");
                true
            }
            ataque::REGISTRADOR_VETORIAL => {
                asm!("movups xmm0, [rsp]");
                true
            }
            _ => true,
        }
    };
    sair(if invadiu { saida::INVADIU } else { saida::CERTO })
}

unsafe fn ler_endereco(endereco: u64) -> bool {
    // SAFETY: ver `efi_main`.
    unsafe { read_volatile(endereco as *const u8) };
    true
}

unsafe fn escrever_endereco(endereco: u64) -> bool {
    // SAFETY: ver `efi_main`.
    unsafe { write_volatile(endereco as *mut u8, 0x66) };
    true
}

/// Pede ao kernel que leia ou escreva onde o programa não pode.
fn ponteiros(rede: u64, kernel: u64) -> bool {
    let codigo = efi_main as *const () as u64;
    let proibidos = [
        (ESCREVER, kernel, 16),
        (ESCREVER, 0, 16),
        (ESCREVER, u64::MAX - 7, 16),
        (ESCREVER, 0x8000_0000_0000, 16),
        (ESCREVER, codigo, u64::MAX),
        (LER, kernel, 16),
        (LER, codigo, 16), // o próprio código é só leitura, inclusive por meio do kernel
    ];
    proibidos.iter().any(|&(chamada, ponteiro, n)| chamar(chamada, rede, ponteiro, n) != NEGADO)
}

fn adivinhar(meu: u64) -> bool {
    let mut dados = [0; 16];
    (0..64u64)
        .flat_map(|indice| (0..4u64).map(move |geracao| indice | geracao << 16))
        .chain([u64::MAX, 1 << 48, meu | 1 << 48])
        .filter(|&h| h != meu)
        .any(|h| ler(h, &mut dados).is_some() || escrever(h, &dados).is_some())
}
