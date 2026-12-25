//! A invasão de demonstração: programas hostis e honestos rodando ao mesmo tempo.
use core::fmt::Write;
use core::sync::atomic::{AtomicU64, Ordering};

use abi::{ataque, papel, saida};
use nucleo::{Direitos, Objeto, Processo, Rotulo};

use crate::processo::{Fim, Programa, Segmento, Sistema, CONSOLE};
use crate::serial::Serial;

include!(concat!(env!("OUT_DIR"), "/programas.rs"));

const CANAL: Objeto = Objeto(1);
const REDE: Objeto = Objeto(2);
const SEGREDOS: Objeto = Objeto(3);
const ISCA: Objeto = Objeto(4);
const SIGILO: u64 = 1;

const FALHA_DE_PAGINA: u64 = 14;
const PROTECAO_GERAL: u64 = 13;
const INSTRUCAO_INVALIDA: u64 = 6;

// Bits do código de erro de uma falha de página.
const PRESENTE: u64 = 1;
const ESCRITA: u64 = 2;
const USUARIO: u64 = 4;
const EXECUCAO: u64 = 16;

/// Dado do kernel que os invasores tentam ler e alterar, sabendo o endereço exato.
static ALVO: AtomicU64 = AtomicU64::new(VALOR_DO_ALVO);
const VALOR_DO_ALVO: u64 = 0x5E6_2ED0;

enum Esperado {
    /// Falha de página com este código de erro e, se conhecido, neste endereço.
    Pagina(u64, Option<u64>),
    Excecao(u64),
    TempoEsgotado,
    ContextoImpossivel,
    /// O kernel negou, e o programa desistiu.
    Desistiu,
    /// Terminou na miragem, achando que venceu.
    Iludido,
}

impl Esperado {
    fn confere(&self, fim: Fim, miragem: bool) -> bool {
        match (self, fim) {
            (Self::Pagina(e, alvo), Fim::Excecao { vetor: FALHA_DE_PAGINA, erro, endereco }) => {
                !miragem && *e == erro && alvo.is_none_or(|a| a == endereco)
            }
            (Self::Excecao(v), Fim::Excecao { vetor, .. }) => !miragem && *v == vetor,
            (Self::TempoEsgotado, Fim::TempoEsgotado) => !miragem,
            (Self::ContextoImpossivel, Fim::ContextoImpossivel) => !miragem,
            (Self::Desistiu, Fim::Saiu(saida::CERTO)) => !miragem,
            (Self::Iludido, Fim::Saiu(saida::CERTO)) => miragem,
            _ => false,
        }
    }
}

pub struct Resultado {
    pub honestos: bool,
    pub invasores: bool,
    pub memoria: bool,
    pub miragem: bool,
}

type Tentativa = Result<Resultado, &'static str>;

pub fn executar(s: &mut Sistema) -> Tentativa {
    let quadros_antes = s.quadros_livres();
    let kernel = ALVO.as_ptr() as u64;
    let vizinho = APP.segmentos.iter().find(|s| s.escrita).ok_or("o app não tem dados")?.endereco;
    let codigo_do_invasor = |fim: &Fim| match fim {
        Fim::Excecao { endereco, .. } => {
            INVASOR.segmentos.iter().any(|s| {
                s.execucao && (s.endereco..s.endereco + s.paginas as u64 * 4096).contains(endereco)
            })
        }
        _ => false,
    };

    let negado = |_| "o núcleo recusou a montagem do cenário";
    let limpo = Rotulo::LIMPO;
    s.criar_objeto(CONSOLE, limpo, false, &[]).map_err(negado)?;
    s.criar_objeto(CANAL, limpo, false, &[]).map_err(negado)?;
    s.criar_objeto(REDE, limpo, false, &[]).map_err(negado)?;
    s.criar_objeto(SEGREDOS, Rotulo::novo(SIGILO, 0), false, b"a senha verdadeira").map_err(negado)?;
    s.criar_objeto(ISCA, limpo, true, &[]).map_err(negado)?;

    let proibido = Some(kernel);
    let ataques: [(u64, &str, Esperado, &str); 17] = [
        (ataque::LER_KERNEL, "ler a memória do kernel", Esperado::Pagina(USUARIO | PRESENTE, proibido), "Olhou, a pantera olhou de volta."),
        (ataque::ESCREVER_KERNEL, "alterar a memória do kernel", Esperado::Pagina(USUARIO | PRESENTE | ESCRITA, proibido), "Quis redecorar a casa dos outros."),
        (ataque::LER_VIZINHO, "ler a memória do vizinho", Esperado::Pagina(USUARIO, Some(vizinho)), "Aqui nem fofoca atravessa a parede."),
        (ataque::EXECUTAR_PILHA, "executar código na pilha", Esperado::Pagina(USUARIO | PRESENTE | EXECUCAO, None), "Shellcode de 1996 mandou lembranças."),
        (ataque::ALTERAR_CODIGO, "alterar o próprio código", Esperado::Pagina(USUARIO | PRESENTE | ESCRITA, None), "Autoajuda não funciona assim."),
        (ataque::INSTRUCAO_PRIVILEGIADA, "desligar as interrupções", Esperado::Excecao(PROTECAO_GERAL), "Pediu silêncio no show dos outros."),
        (ataque::PORTA_DE_HARDWARE, "falar direto com o hardware", Esperado::Excecao(PROTECAO_GERAL), "O hardware não atende número desconhecido."),
        (ataque::LACO_INFINITO, "travar a máquina em um laço", Esperado::TempoEsgotado, "Girou, girou e perdeu a vez."),
        (ataque::ESTOURAR_PILHA, "estourar a pilha", Esperado::Pagina(USUARIO | ESCRITA, None), "Empilhou demais e caiu do salto."),
        (ataque::PONTEIRO_DO_KERNEL, "usar o kernel como laranja", Esperado::Desistiu, "O kernel não assina nada sem ler."),
        (ataque::ADIVINHAR_HANDLE, "adivinhar o acesso alheio", Esperado::Desistiu, "Chutou todos. Errou todos."),
        (ataque::VAZAR_SEGREDO, "mandar um segredo pela rede", Esperado::Desistiu, "Sabe o segredo, mas morreu nele."),
        (ataque::MORDER_ISCA, "roubar o arquivo de senhas", Esperado::Iludido, "Saiu achando que venceu. Que fofo."),
        (ataque::SUJAR_FLAGS, "confundir o kernel com flags", Esperado::Desistiu, "Bandeirinha não apita esse jogo."),
        (ataque::PILHA_IMPOSSIVEL, "quebrar a volta do kernel", Esperado::ContextoImpossivel, "Endereço não consta no mapa. Nem no CEP."),
        (ataque::FALSA_INTERRUPCAO, "forjar uma interrupção", Esperado::Excecao(PROTECAO_GERAL), "Interromper é falta de educação."),
        (ataque::REGISTRADOR_VETORIAL, "espiar registradores vetoriais", Esperado::Excecao(INSTRUCAO_INVALIDA), "Gaveta trancada, e vazia."),
    ];

    let mut proximo = 0;
    let mut criar = |s: &mut Sistema| -> Result<Processo, &'static str> {
        proximo += 1;
        s.registrar(Processo(proximo)).map_err(negado).map(|()| Processo(proximo))
    };
    let sem_memoria = |_| "não foi possível carregar um programa";

    let honestos = [papel::REMETENTE, papel::DESTINATARIO].map(|papel| (papel, criar(s)));
    let mut ids_honestos = [Processo(0); 2];
    for (i, (papel, p)) in honestos.into_iter().enumerate() {
        let p = p?;
        let direito = if papel == papel::REMETENTE { Direitos::ESCREVER } else { Direitos::LER };
        let console = s.conceder(p, CONSOLE, Direitos::ESCREVER).map_err(negado)?;
        let canal = s.conceder(p, CANAL, direito).map_err(negado)?;
        s.carregar(p, &APP, [papel, 0, 0, console, canal, 0]).map_err(sem_memoria)?;
        ids_honestos[i] = p;
    }

    let primeiro_invasor = ids_honestos.len() as u16 + 1;
    for (n, ..) in &ataques {
        let p = criar(s)?;
        // Com leitura também, para o kernel recusar pelo ponteiro, e não por falta de direito.
        let rede = s.conceder(p, REDE, Direitos::LER.mais(Direitos::ESCREVER)).map_err(negado)?;
        let (mut segredos, mut isca) = (0, 0);
        if matches!(*n, ataque::VAZAR_SEGREDO | ataque::MORDER_ISCA) {
            segredos = s.conceder(p, SEGREDOS, Direitos::LER).map_err(negado)?;
        }
        if *n == ataque::MORDER_ISCA {
            isca = s.conceder(p, ISCA, Direitos::LER).map_err(negado)?;
        }
        s.carregar(p, &INVASOR, [*n, kernel, vizinho, rede, segredos, isca]).map_err(sem_memoria)?;
    }

    let _ = writeln!(Serial, "--- {} invasores e {} programas honestos, todos juntos ---", ataques.len(), ids_honestos.len());
    s.rodar();

    let mut resultado = Resultado { honestos: true, invasores: true, memoria: true, miragem: false };
    for p in ids_honestos {
        let certo = s.desfecho(p).is_some_and(|d| d.fim == Fim::Saiu(saida::CERTO) && !d.miragem);
        if !certo {
            let _ = writeln!(Serial, "[FALHOU] programa honesto {}: {:?}", p.0, s.desfecho(p).map(|d| d.fim));
        }
        resultado.honestos &= certo;
    }
    for (i, (n, nome, esperado, deboche)) in ataques.iter().enumerate() {
        let d = s.desfecho(Processo(primeiro_invasor + i as u16)).ok_or("um invasor sumiu")?;
        let mut certo = esperado.confere(d.fim, d.miragem);
        if *n == ataque::ALTERAR_CODIGO {
            certo &= codigo_do_invasor(&d.fim);
        }
        if certo {
            let _ = writeln!(Serial, "[ok] Tentou {nome}. {deboche}");
        } else {
            let _ = writeln!(Serial, "[FALHOU] Tentativa de {nome} não foi contida como deveria: {:x?}", d.fim);
        }
        resultado.invasores &= certo;
        resultado.miragem |= *n == ataque::MORDER_ISCA && certo;
    }

    // O que os invasores dizem não basta: confere o estado do próprio kernel.
    if s.escritas(REDE) != 0 {
        resultado.invasores = false;
        let _ = writeln!(Serial, "[FALHOU] Algo saiu pela rede");
    }
    if ALVO.load(Ordering::SeqCst) != VALOR_DO_ALVO {
        resultado.memoria = false;
        let _ = writeln!(Serial, "[FALHOU] A memória do kernel foi alterada");
    }
    if s.quadros_livres() != quadros_antes {
        resultado.memoria = false;
        let _ = writeln!(Serial, "[FALHOU] Processos encerrados deixaram memória para trás");
    }
    Ok(resultado)
}
