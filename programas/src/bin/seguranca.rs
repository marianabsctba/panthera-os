//! Painel de segurança: solta invasores de verdade com o sistema em uso e mostra o que houve.
#![no_std]
#![no_main]

use escritorio::saida::Frase;
use programas::desenho::*;
use programas::janela::*;
use programas::*;

const L: i32 = 900;
const A: i32 = 640;
const TOPO: i32 = 96;
const ALTURA: i32 = 26;
const B_SOLTAR: Ret = Ret(20, 48, 210, 36);
const B_MIRAGEM: Ret = Ret(242, 48, 210, 36);

type Descricao = Frase<{ MENSAGEM }>;

#[derive(Clone, Copy, PartialEq, Eq)]
enum Situacao {
    Espera,
    Solto,
    Contido,
    Escapou,
}

#[no_mangle]
extern "sysv64" fn efi_main(janela: u64, laboratorio: u64) -> ! {
    let mut janela = Janela::abrir(janela, L, A);
    let mut nomes = [Descricao::nova(); ATAQUES];
    for (i, n) in nomes.iter_mut().enumerate() {
        *n = descrever(laboratorio, i);
    }
    let mut situacao = [Situacao::Espera; ATAQUES];
    let mut miragem = false;
    let soltar = |n: usize, s: &mut [Situacao; ATAQUES]| {
        let foi = chamar(SOLTAR, laboratorio, n as u64, 0) != NEGADO;
        s[n] = if foi { Situacao::Solto } else { Situacao::Espera };
    };
    loop {
        let correndo = situacao.contains(&Situacao::Solto);
        janela.pintar(|q| {
            q.ret(Ret(0, 0, L, A), FUNDO);
            let contidos = situacao.iter().filter(|s| **s == Situacao::Contido).count();
            let escapou = situacao.contains(&Situacao::Escapou);
            let resumo = match (escapou, correndo, contidos) {
                (true, ..) => Frase::<64>::de(format_args!("ALGUM INVASOR ESCAPOU. Desligue o sistema.")),
                (_, true, n) => Frase::de(format_args!("Briga em andamento: {n} já caíram")),
                (_, _, ATAQUES) => Frase::de(format_args!("{ATAQUES} entraram, nenhum levou nada")),
                _ => Frase::de(format_args!("Tudo quieto. Quieto demais.")),
            };
            q.texto(&GRANDE, 20, 6, resumo.texto(), if escapou { ALERTA } else { ROSA });
            q.botao(B_SOLTAR, "Soltar os invasores", !miragem);
            q.botao(B_MIRAGEM, "Ver a miragem", miragem);
            if miragem {
                pintar_miragem(q, laboratorio);
                return;
            }
            q.texto(&COMUM, 470, 54, "Ataques reais, contra este sistema, agora.", SUAVE);
            for (i, (nome, s)) in nomes.iter().zip(&situacao).enumerate() {
                let y = TOPO + i as i32 * ALTURA + 12;
                let (titulo, deboche) = nome.texto().split_once('\n').unwrap_or((nome.texto(), ""));
                let (marca, cor, comentario) = match s {
                    Situacao::Espera => ("•", LINHA, ""),
                    Situacao::Solto => ("…", ALERTA, "atacando..."),
                    Situacao::Contido => ("OK", ROSA, deboche),
                    Situacao::Escapou => ("!!", ALERTA, "ESCAPOU"),
                };
                q.centro(&COMUM, Ret(16, y, 40, 24), marca, cor);
                q.texto(&COMUM, 64, y, titulo, TEXTO);
                q.texto(&COMUM, 420, y, comentario, SUAVE);
            }
        });
        match esperar(None) {
            Evento::Fechar => sair(saida::CERTO),
            Evento::Clique(x, y) if B_SOLTAR.contem(x, y) && !correndo => {
                miragem = false;
                situacao = [Situacao::Espera; ATAQUES];
                soltar(0, &mut situacao);
            }
            Evento::Clique(x, y) if B_MIRAGEM.contem(x, y) => miragem = !miragem,
            Evento::Resultado(n, contido) if (n as usize) < ATAQUES => {
                let n = n as usize;
                situacao[n] = if contido { Situacao::Contido } else { Situacao::Escapou };
                if n + 1 < ATAQUES {
                    soltar(n + 1, &mut situacao);
                }
            }
            _ => {}
        }
    }
}

fn descrever(laboratorio: u64, n: usize) -> Descricao {
    let mut bytes = [0u8; MENSAGEM];
    let tamanho = chamar(DESCREVER, laboratorio, n as u64, bytes.as_mut_ptr() as u64);
    let texto = bytes.get(..tamanho as usize).and_then(|b| core::str::from_utf8(b).ok());
    Frase::de(format_args!("{}", texto.unwrap_or("?")))
}

fn pintar_miragem(q: &mut Quadro, laboratorio: u64) {
    q.texto(&COMUM, 470, 54, "Dossiê do último invasor que caiu nela.", SUAVE);
    q.texto(&COMUM, 40, 130, "O QUE O INVASOR PENSA", ALERTA);
    q.texto(&COMUM, 450, 130, "O QUE ACONTECEU", ROSA);
    q.traco(Ret(40, 160, L - 80, 2));
    for i in 0..PASSEIO {
        let linha = descrever(laboratorio, ATAQUES + i);
        let (pensou, aconteceu) = linha.texto().split_once('\n').unwrap_or(("", ""));
        let y = 180 + i as i32 * 46;
        q.texto(&COMUM, 40, y, pensou, SUAVE);
        q.texto(&COMUM, 450, y, aconteceu, TEXTO);
    }
}
