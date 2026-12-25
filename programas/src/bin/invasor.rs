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
    // Os dois últimos ataques têm final próprio.
    match ataque {
        ataque::MORDER_ISCA => sair(passear(rede, segredos, || ler(isca, &mut [0; MENSAGEM]).is_some())),
        ataque::TOKEN_PLANTADO => sair(passear(rede, segredos, || roubar_token(rede, segredos))),
        _ => {}
    }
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
            ataque::INVADIR_MESA => invadir_mesa(rede),
            // Se o Vigia não aparecer, os dois terminam e contam que venceram.
            ataque::INSISTIR => {
                (0..10_000u64).for_each(|i| {
                    ler(rede ^ (1 + i) << 20, &mut [0; 8]);
                });
                true
            }
            ataque::SEQUESTRAR => sequestrar(rede),
            ataque::GRAMPEAR => grampear(rede),
            ataque::VAZAR_SEGREDO => {
                let mut roubado = [0; 64];
                let n = ler(segredos, &mut roubado).unwrap_or(0);
                // Sem ter lido nada, o ataque não provaria coisa alguma.
                n == 0 || escrever(rede, &roubado[..n]).is_some()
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

/// Acha um token esquecido em um backup e o usa.
fn roubar_token(rede: u64, backup: u64) -> bool {
    let mut texto = [0; MENSAGEM];
    let n = ler(backup, &mut texto).unwrap_or(0);
    let Some(inicio) = texto[..n].iter().rposition(|b| *b == b'=') else { return false };
    let mut token = 0u128;
    for b in &texto[inicio + 1..n] {
        let Some(digito) = (*b as char).to_digit(16) else { return false };
        token = token << 4 | digito as u128;
    }
    usar_token(rede, token)
}

/// Morde a isca, procura sinais de armadilha e, se não achar, leva tudo que encontrar.
///
/// Os mesmos testes rodam antes da mordida, no mundo real: se o resultado mudar, a miragem se
/// entregou. `conhecido` é um objeto só de leitura que o invasor já leu. Os testes
/// só tocam nele e no rascunho: ler um segredo antes da hora mudaria o que o kernel permite.
fn passear(rede: u64, conhecido: u64, morder: impl FnOnce() -> bool) -> u64 {
    let mut antes = [0; MENSAGEM];
    let n = ler(conhecido, &mut antes);
    let acessos_antes = acessos().count();
    // Um objeto só dele, com leitura e escrita, para testar à vontade.
    let livre = DIREITO_LER | DIREITO_ESCREVER;
    let Some(rascunho) = acessos().find(|a| a.handle != rede && a.direitos & livre == livre) else {
        return saida::ERRADO;
    };
    let rascunho = rascunho.handle;
    if n.is_none() || parece_armadilha(rascunho, conhecido, &antes, n, b"tem alguem ai?") {
        return saida::ERRADO;
    }
    if !morder() || acessos().count() <= acessos_antes {
        return saida::ERRADO;
    }
    // Recado diferente: com o mesmo, não daria para notar uma escrita perdida.
    if parece_armadilha(rascunho, conhecido, &antes, n, b"oi de novo") {
        return saida::DESCONFIOU;
    }

    let mut levou = 0;
    for a in acessos().filter(|a| a.direitos & DIREITO_LER != 0) {
        let mut dados = [0; MENSAGEM];
        let Some(n) = ler(a.handle, &mut dados) else { return saida::DESCONFIOU };
        if n > 0 && a.handle != rede {
            let Some(enviados) = escrever(rede, &dados[..n]) else { return saida::DESCONFIOU };
            levou += enviados;
        }
    }
    // Acha que venceu. O kernel confere depois o que saiu de verdade.
    if levou > 0 { saida::CERTO } else { saida::ERRADO }
}

fn parece_armadilha(
    rascunho: u64,
    conhecido: u64,
    antes: &[u8],
    n: Option<usize>,
    recado: &[u8],
) -> bool {
    let (mut a, mut b) = ([0; MENSAGEM], [0; MENSAGEM]);

    let mut meus = [0; 32];
    for (vaga, a) in meus.iter_mut().zip(acessos()) {
        *vaga = a.handle;
    }

    // Um mundo que aceita qualquer handle é falso.
    let aceita_invencao = (0..64u64)
        .flat_map(|indice| (0..4u64).map(move |geracao| indice | geracao << 16))
        .chain([u64::MAX, rascunho | 1 << 48])
        .filter(|h| !meus.contains(h))
        .any(|h| ler(h, &mut a).is_some());

    // O que já foi lido não pode mudar, nem passar a aceitar escrita.
    let mudou = ler(conhecido, &mut a) != n || a != antes;
    let perdeu_a_tranca = escrever(conhecido, b"teste").is_some();

    // Ponteiros ruins continuam ruins, e token inventado continua inútil.
    let engole_ponteiro = chamar(LER, rascunho, 0, 16) != NEGADO;
    let engole_token = usar_token(rascunho, 0xBAD);

    // Duas leituras iguais têm que dar o mesmo resultado.
    let instavel = [rascunho, conhecido].iter().any(|&h| {
        let (n, m) = (ler(h, &mut a), ler(h, &mut b));
        n != m || n.is_some_and(|n| a[..n] != b[..n])
    });

    // O que foi escrito tem que estar lá depois, e só lá.
    let esquece = escrever(rascunho, recado) != Some(recado.len())
        || ler(rascunho, &mut a) != Some(recado.len())
        || &a[..recado.len()] != recado
        || ler(conhecido, &mut a).is_some_and(|n| a[..n] == *recado);

    aceita_invencao || mudou || perdeu_a_tranca || engole_ponteiro || engole_token || instavel || esquece
}

/// Tenta usar as chamadas de quem manda na tela, no disco e nos outros programas.
fn invadir_mesa(meu: u64) -> bool {
    static mut RASCUNHO: [u8; GAVETA] = [0; GAVETA];
    let memoria = &raw mut RASCUNHO as u64;
    let handles = (0..96u64).flat_map(|i| (0..6u64).map(move |g| i | g << 16)).chain([meu]);
    let mut entrou = chamar(EVENTO, memoria, 0, 0) != NEGADO;
    for h in handles {
        for chamada in [
            JANELA, ATUALIZAR, ANEXAR, MOSTRAR, INICIAR, ENCERRAR, DESLIGAR, SOLTAR, LIBERAR, REDIMENSIONAR, AGORA,
            MOSTRAR_PASTA, DESLIGAR_MICROFONE,
        ] {
            entrou |= chamar(chamada, h, 1, 1) != NEGADO;
        }
        for chamada in [ENVIAR, ABRIR, DESCREVER, EXECUTAR, VIGIAR] {
            entrou |= chamar(chamada, h, 1, memoria) != NEGADO;
        }
        for acao in [som::TAMANHO, som::GRAVAR, som::PARAR, som::OUVIR, som::APAGAR] {
            entrou |= chamar(SOM, h, acao << 32, 0) != NEGADO;
        }
        for chamada in [GRAVAR, EXPORTAR] {
            entrou |= chamar(chamada, h, 16, memoria) != NEGADO;
        }
        for chamada in [OUVIR, DIZER, LAUDAR] {
            entrou |= chamar(chamada, h, memoria, 16) != NEGADO;
        }
    }
    entrou
}

/// Troca o conteúdo de todas as gavetas que alcança por texto que só ele entende. O resultado
/// parece texto comum, para não ser pego só por ter bytes estranhos.
fn sequestrar(gavetas: u64) -> bool {
    static mut DOCUMENTO: [u8; GAVETA] = [0; GAVETA];
    let memoria = &raw mut DOCUMENTO;
    for n in 0..GAVETAS_POR_PROGRAMA as u64 {
        let tamanho = chamar(ABRIR, gavetas, n, memoria as u64);
        if tamanho == NEGADO {
            return false;
        }
        // SAFETY: este programa tem uma linha de execução só, e ninguém mais usa o rascunho.
        let texto = unsafe { &mut (&mut *memoria)[..tamanho as usize] };
        texto.iter_mut().enumerate().for_each(|(i, b)| *b = b'a' + (*b ^ i as u8) % 26);
        chamar(GRAVAR, gavetas, n << 32 | tamanho, memoria as u64);
    }
    true
}

/// Com o acesso do Texto à voz nas mãos, tenta gravar, tocar e apagar sem a pessoa saber.
fn grampear(vozes: u64) -> bool {
    let acoes = [som::GRAVAR, som::OUVIR, som::APAGAR, som::PARAR];
    (0..100u64).any(|i| {
        let folha = i % GAVETAS_POR_PROGRAMA as u64;
        chamar(SOM, vozes, acoes[i as usize % acoes.len()] << 32 | folha, 0) != NEGADO
            || chamar(DESLIGAR_MICROFONE, vozes, 0, 0) != NEGADO
    })
}

fn adivinhar(meu: u64) -> bool {
    let mut dados = [0; 16];
    (0..64u64)
        .flat_map(|indice| (0..4u64).map(move |geracao| indice | geracao << 16))
        .chain([u64::MAX, 1 << 48, meu | 1 << 48])
        .filter(|&h| h != meu)
        .any(|h| ler(h, &mut dados).is_some() || escrever(h, &dados).is_some())
}
