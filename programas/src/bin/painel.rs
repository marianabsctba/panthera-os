//! Painel do Vigia: o que ele percebeu, os ataques de teste, a miragem e os arquivos examinados.
#![no_std]
#![no_main]

use escritorio::saida::Frase;
use programas::desenho::*;
use programas::janela::*;
use programas::*;

const LADO: i32 = 220;
const ABAS: [&str; 4] = ["Agora", "Invasores", "Miragem", "Arquivos"];
/// O tempo desde cada alerta é atualizado a cada cinco segundos.
const ATUALIZAR_TEXTO: u64 = 1000;

type Descricao = Frase<{ MENSAGEM }>;

#[derive(Clone, Copy, PartialEq, Eq)]
enum Situacao {
    Espera,
    Contido,
    Escapou,
    Pulado,
}

#[derive(Clone, Copy)]
struct Acessos {
    laboratorio: u64,
    vigia: u64,
    pasta: u64,
}

fn lugar_da_aba(i: usize) -> Ret {
    Ret(12, 76 + i as i32 * 50, LADO - 24, 42)
}

fn da_acao(l: i32) -> Ret {
    Ret(l - 254, 24, 226, 38)
}

#[no_mangle]
extern "sysv64" fn efi_main(janela: u64, laboratorio: u64, vigia: u64, pasta: u64) -> ! {
    let mut janela = Janela::abrir(janela, (1180, 820), (1000, 600));
    let h = Acessos { laboratorio, vigia, pasta };
    let mut nomes = [Descricao::nova(); ATAQUES];
    for (i, n) in nomes.iter_mut().enumerate() {
        *n = descrever(laboratorio, i);
    }
    let mut situacao = [Situacao::Espera; ATAQUES];
    let mut aba = 0;
    let mut recado = "";
    loop {
        let (l, a) = janela.tamanho();
        let mut ficha = [0; FICHA];
        let mut campos = consultar(vigia, assunto::RESUMO, &mut ficha).lines();
        let resumo: [&str; 8] = core::array::from_fn(|_| campos.next().unwrap_or("0"));
        let correndo = resumo[4] == "1";
        janela.pintar(|q| {
            q.ret(Ret(LADO, 0, l - LADO, a), FUNDO);
            q.ret(Ret(0, 0, LADO, a), PAINEL);
            q.ret(Ret(LADO, 0, 1, a), BORDA);
            q.texto(&GRANDE, 24, 18, "Vigia", ROSA);
            for (i, nome) in ABAS.iter().enumerate() {
                let r = lugar_da_aba(i);
                if q.reage(r) || i == aba {
                    q.cartao(r, 10, if i == aba { REALCE } else { ELEVADO });
                }
                q.texto(if i == aba { &FORTE } else { &COMUM }, r.0 + 16, r.1 + 8, nome, if i == aba { TEXTO } else { SUAVE });
            }
            let mut y = a - 118;
            for linha in ["Procura comportamento e", "sinais de perigo. Não", "substitui o antivírus", "do seu Windows."] {
                q.texto(&PEQUENA, 24, y, linha, 0x8D7384);
                y += 22;
            }
            let area = Ret(LADO + 28, 24, l - LADO - 56, a - 24);
            match aba {
                0 => pintar_agora(q, area, h.vigia, &resumo),
                1 => pintar_invasores(q, area, l, &nomes, &situacao, correndo),
                2 => pintar_miragem(q, area, h.laboratorio),
                _ => pintar_arquivos(q, area, l, h.vigia, &resumo, recado),
            }
        });
        match janela.esperar((aba == 0).then_some(ATUALIZAR_TEXTO)) {
            Evento::Fechar => sair(saida::CERTO),
            Evento::Clique { x, y, .. } => {
                if let Some(i) = (0..ABAS.len()).find(|i| lugar_da_aba(*i).contem(x, y)) {
                    (aba, recado) = (i, "");
                } else if da_acao(l).contem(x, y) && aba == 1 && !correndo {
                    if chamar(SOLTAR, h.laboratorio, TODOS, 0) != NEGADO {
                        situacao = [Situacao::Espera; ATAQUES];
                    }
                } else if da_acao(l).contem(x, y) && aba == 3 {
                    let foi = chamar(MOSTRAR_PASTA, h.pasta, 0, 0) != NEGADO;
                    recado = if foi { "Abri a pasta no Windows." } else { "Sem passagem para o Windows." };
                }
            }
            Evento::Resultado(n, como) => {
                if let Some(s) = situacao.get_mut(n as usize) {
                    *s = match como {
                        1 => Situacao::Contido,
                        2 => Situacao::Pulado,
                        _ => Situacao::Escapou,
                    };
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

fn etiqueta(q: &mut Quadro, x: i32, y: i32, texto: &str, cor: u32) -> i32 {
    let l = PEQUENA.medir(texto) + 20;
    q.cantos(Ret(x, y, l, 24), 8, 48, |_, _| cor);
    q.texto(&PEQUENA, x + 10, y + 1, texto, cor);
    x + l + 8
}

fn pintar_agora(q: &mut Quadro, r: Ret, vigia: u64, resumo: &[&str; 8]) {
    let quieto = resumo[0] == "0";
    q.texto(&GRANDE, r.0, r.1, if quieto { "Tudo quieto. Quieto demais." } else { "Andaram aprontando" }, TEXTO);
    let largura = (r.2 - 36) / 4;
    let cartoes = [(resumo[0], "incidentes"), (resumo[1], "arquivos examinados"), (resumo[2], "ataques de teste contidos"), (resumo[3], "ataques que escaparam")];
    for (i, (numero, nome)) in cartoes.into_iter().enumerate() {
        let c = Ret(r.0 + i as i32 * (largura + 12), r.1 + 56, largura, 92);
        q.cartao(c, 12, PAINEL);
        q.contorno(c, 12, |_| BORDA);
        q.texto(&GRANDE, c.0 + 16, c.1 + 10, numero, if i == 3 && numero != "0" { ALERTA } else { ROSA });
        q.texto(&PEQUENA, c.0 + 16, c.1 + 56, nome, SUAVE);
    }
    let mut y = r.1 + 172;
    for n in 0..32 {
        let mut ficha = [0; FICHA];
        let mut c = consultar(vigia, assunto::INCIDENTE | n, &mut ficha).lines();
        let mut campo = || c.next().unwrap_or("");
        let [numero, gravidade, tecnica, quem, titulo, sinais, reacao, segundos] = core::array::from_fn(|_| campo());
        if numero.is_empty() || y + 76 > r.1 + r.3 - 12 {
            break;
        }
        let grave = gravidade.parse().unwrap_or(0) >= 12;
        let cor = if grave { ALERTA } else { ROSA };
        let c = Ret(r.0, y, r.2, 68);
        q.cartao(c, 12, PAINEL);
        q.cantos(Ret(c.0 + 10, c.1 + 14, 4, 40), 2, 255, |_, _| cor);
        q.texto(&FORTE, c.0 + 28, c.1 + 8, titulo, TEXTO);
        let segundos: u64 = segundos.parse().unwrap_or(0);
        let ha = match segundos {
            0..60 => Frase::<48>::de(format_args!("há {segundos} s")),
            _ => Frase::de(format_args!("há {} min", segundos / 60)),
        };
        let plural = if sinais == "1" { "sinal" } else { "sinais" };
        let detalhe = Frase::<200>::de(format_args!("{quem}  •  {sinais} {plural}  •  {reacao}  •  {}", ha.texto()));
        q.caber(&PEQUENA, c.0 + 28, c.1 + 37, c.2 - 190, detalhe.texto(), SUAVE);
        etiqueta(q, c.0 + c.2 - PEQUENA.medir(tecnica) - 36, c.1 + 22, tecnica, cor);
        y += 76;
    }
    if quieto {
        q.texto(&COMUM, r.0, y, "Quando um programa fizer algo estranho, aparece aqui e nos alertas do Wazuh.", SUAVE);
    }
}

fn pintar_invasores(q: &mut Quadro, r: Ret, l: i32, nomes: &[Descricao; ATAQUES], situacao: &[Situacao; ATAQUES], correndo: bool) {
    let quantos = |qual| situacao.iter().filter(|s| **s == qual).count();
    let (contidos, escaparam) = (quantos(Situacao::Contido), quantos(Situacao::Escapou));
    let titulo = match (escaparam, correndo, contidos) {
        (1.., ..) => Frase::<64>::de(format_args!("ESCAPOU {escaparam}. Desligue o sistema.")),
        (_, true, n) => Frase::de(format_args!("Briga em andamento: {n} já caíram")),
        (_, _, ATAQUES) => Frase::de(format_args!("{ATAQUES} entraram, nenhum levou nada")),
        _ => Frase::de(format_args!("Ataques reais, contra este sistema")),
    };
    q.texto(&GRANDE, r.0, r.1, titulo.texto(), if escaparam > 0 { ALERTA } else { TEXTO });
    q.botao(da_acao(l), if correndo { "Eles estão tentando..." } else { "Soltar os invasores" }, !correndo);
    let passo = ((r.3 - 78) / ATAQUES as i32).min(36);
    for (i, (nome, s)) in nomes.iter().zip(situacao).enumerate() {
        let y = r.1 + 62 + i as i32 * passo;
        let (titulo, deboche) = nome.texto().split_once('\n').unwrap_or((nome.texto(), ""));
        let agora = correndo && *s == Situacao::Espera && situacao[..i].iter().all(|s| *s != Situacao::Espera);
        let (marca, cor, comentario) = match s {
            _ if agora => ("…", ALERTA, "atacando agora"),
            Situacao::Espera => ("•", 0x6B4A5E, ""),
            Situacao::Contido => ("✓", CERTO, deboche),
            Situacao::Escapou => ("!", ALERTA, "ESCAPOU"),
            Situacao::Pulado => ("–", SUAVE, "precisa do disco cifrado"),
        };
        q.centro(&FORTE, Ret(r.0, y, 28, 26), marca, cor);
        q.texto(&COMUM, r.0 + 40, y, titulo, TEXTO);
        q.caber(&PEQUENA, r.0 + 400, y + 2, r.2 - 400, comentario, SUAVE);
    }
}

fn pintar_miragem(q: &mut Quadro, r: Ret, laboratorio: u64) {
    q.texto(&GRANDE, r.0, r.1, "O dossiê de quem mordeu a isca", TEXTO);
    q.texto(&COMUM, r.0, r.1 + 44, "Ele continua achando que ganhou. Tudo o que levou era de mentira.", SUAVE);
    let meio = r.0 + r.2 / 2;
    q.texto(&FORTE, r.0 + 18, r.1 + 96, "O que o invasor pensa", ALERTA);
    q.texto(&FORTE, meio + 18, r.1 + 96, "O que aconteceu", ROSA);
    for i in 0..PASSEIO {
        let linha = descrever(laboratorio, ATAQUES + i);
        let (pensou, aconteceu) = linha.texto().split_once('\n').unwrap_or(("", ""));
        let c = Ret(r.0, r.1 + 130 + i as i32 * 58, r.2, 50);
        q.cartao(c, 10, PAINEL);
        q.caber(&COMUM, c.0 + 18, c.1 + 12, r.2 / 2 - 30, pensou, SUAVE);
        q.caber(&COMUM, meio + 18, c.1 + 12, r.2 / 2 - 30, aconteceu, TEXTO);
    }
}

fn pintar_arquivos(q: &mut Quadro, r: Ret, l: i32, vigia: u64, resumo: &[&str; 8], recado: &str) {
    q.texto(&GRANDE, r.0, r.1, "Arquivos do Windows", TEXTO);
    q.botao(da_acao(l), "Abrir a pasta Examinar", true);
    let texto = if recado.is_empty() { "Solte um arquivo na pasta. Eu examino em uma cela, sem executar." } else { recado };
    q.texto(&COMUM, r.0, r.1 + 46, texto, SUAVE);
    let regras = match resumo[5] {
        "0" => Frase::<120>::de(format_args!("Regras: só as que vieram com o sistema.")),
        v => Frase::de(format_args!("Regras: pacote {v}, de {}, com {} a mais. Assinatura conferida.", resumo[6], resumo[7])),
    };
    q.texto(&PEQUENA, r.0, r.1 + 78, regras.texto(), CERTO);
    let mut y = r.1 + 114;
    for n in 0..8 {
        let mut ficha = [0; FICHA];
        let mut c = consultar(vigia, assunto::LAUDO | n, &mut ficha).lines();
        let mut campo = || c.next().unwrap_or("");
        let [veredito, nome, tipo, impressao, motivos] = core::array::from_fn(|_| campo());
        let (cor, conclusao) = match veredito {
            "0" => (CERTO, "não encontrei nada"),
            "1" => (ALERTA, "suspeito"),
            "2" => (0xFF7A7A, "perigoso"),
            "3" => (SUAVE, "não consegui examinar"),
            _ => break,
        };
        if y + 84 > r.1 + r.3 - 12 {
            break;
        }
        let c = Ret(r.0, y, r.2, 78);
        q.cartao(c, 12, PAINEL);
        etiqueta(q, c.0 + c.2 - PEQUENA.medir(conclusao) - 36, c.1 + 12, conclusao, cor);
        q.caber(&FORTE, c.0 + 18, c.1 + 9, c.2 - 260, nome, TEXTO);
        let detalhe = if motivos.is_empty() {
            Frase::<400>::de(format_args!("{tipo}  •  SHA-256 {:.16}…", impressao))
        } else {
            Frase::de(format_args!("{tipo}  •  {motivos}"))
        };
        q.caber(&PEQUENA, c.0 + 18, c.1 + 42, c.2 - 36, detalhe.texto(), SUAVE);
        y += 86;
    }
    if resumo[1] == "0" {
        q.texto(&COMUM, r.0, y, "Nada por aqui ainda.", SUAVE);
    }
}
