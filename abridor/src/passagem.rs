//! Conversa com o kernel pela serial. O que vem de lá é conferido como se fosse hostil.
use std::io::{self, BufRead, BufReader, Read, Write};

const PERGUNTA: &[u8] = b"PANTHERA?";
/// O kernel recebeu um pedaço e aceita o próximo.
const MAIS: &[u8] = b"MAIS";
const PEDACO: usize = 8;
const MAIOR: usize = 1 << 20;

/// Tipos de arquivo aceitos. A extensão nunca vem de dentro da máquina virtual.
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub enum Tipo {
    Pdf,
    Csv,
}

pub fn resposta(chave: &[u8; 32], leiaute: char) -> String {
    let mut r: String = chave.iter().map(|b| format!("{b:02x}")).collect();
    r.push(leiaute);
    r.push('\n');
    r
}

/// Entrega a chave uma única vez e recebe arquivos até a máquina fechar.
pub fn atender(
    de_la: impl Read,
    para_la: &mut impl Write,
    resposta: &str,
    mut guardar: impl FnMut(Tipo, &[u8]) -> io::Result<()>,
) -> io::Result<()> {
    let mut de_la = BufReader::new(de_la);
    let mut linha = Vec::new();
    let mut pedacos = resposta.as_bytes().chunks(PEDACO);
    let mut respondida = false;
    loop {
        linha.clear();
        // Limite por linha: um fluxo sem quebras não ocupa toda a memória.
        if de_la.by_ref().take(4096).read_until(b'\n', &mut linha)? == 0 {
            return Ok(());
        }
        let l = linha.trim_ascii();
        // O firmware escreve na mesma porta antes do kernel; só a pergunta exata vale.
        if !respondida && l != PERGUNTA {
            continue;
        }
        if !respondida || l == MAIS {
            respondida = true;
            if let Some(pedaco) = pedacos.next() {
                para_la.write_all(pedaco)?;
                para_la.flush()?;
            }
            continue;
        }
        let Some((tipo, tamanho, soma)) = cabecalho(l) else { continue };
        let mut dados = vec![0; tamanho];
        de_la.read_exact(&mut dados)?;
        if somar(&dados) == soma && comeca_certo(tipo, &dados) {
            guardar(tipo, &dados)?;
        }
    }
}

fn cabecalho(linha: &[u8]) -> Option<(Tipo, usize, u64)> {
    let mut partes = std::str::from_utf8(linha).ok()?.strip_prefix("ARQUIVO ")?.split(' ');
    let tipo = match partes.next()? {
        "0" => Tipo::Pdf,
        "1" => Tipo::Csv,
        _ => return None,
    };
    let tamanho = partes.next()?.parse().ok().filter(|t| (1..=MAIOR).contains(t))?;
    let soma = u64::from_str_radix(partes.next()?, 16).ok()?;
    partes.next().is_none().then_some((tipo, tamanho, soma))
}

fn comeca_certo(tipo: Tipo, dados: &[u8]) -> bool {
    match tipo {
        Tipo::Pdf => dados.starts_with(b"%PDF-"),
        Tipo::Csv => std::str::from_utf8(dados).is_ok(),
    }
}

fn somar(dados: &[u8]) -> u64 {
    dados.iter().fold(0xCBF2_9CE4_8422_2325, |s, b| (s ^ *b as u64).wrapping_mul(0x100_0000_01B3))
}

#[cfg(test)]
mod testes {
    use super::*;

    fn conversar(fluxo: &[u8]) -> (String, Vec<(Tipo, Vec<u8>)>) {
        let (mut para_la, mut arquivos) = (Vec::new(), Vec::new());
        // Fluxo cortado no meio é erro, mas o que já chegou inteiro vale.
        let _ = atender(fluxo, &mut para_la, "CHAVE SECRETA\n", |t, d| {
            arquivos.push((t, d.to_vec()));
            Ok(())
        });
        (String::from_utf8(para_la).unwrap(), arquivos)
    }

    fn arquivo(tipo: u8, dados: &[u8]) -> Vec<u8> {
        let mut f = format!("\nARQUIVO {tipo} {} {:016x}\n", dados.len(), somar(dados)).into_bytes();
        f.extend(dados);
        f
    }

    #[test]
    fn entrega_a_chave_uma_vez_e_recebe_arquivos() {
        let pdf = b"%PDF-1.4\nPANTHERA?\nARQUIVO 1 3 0\n\xFF";
        let fluxo = [b"lixo do firmware\x1B[2J\r\n\nPANTHERA?\n".to_vec(), arquivo(0, pdf), b"\nPANTHERA?\n\nMAIS\n\nMAIS\n".to_vec(), arquivo(1, b"a;b")].concat();
        let (enviado, arquivos) = conversar(&fluxo);
        assert_eq!(enviado, "CHAVE SECRETA\n");
        assert_eq!(arquivos, [(Tipo::Pdf, pdf.to_vec()), (Tipo::Csv, b"a;b".to_vec())]);
    }

    #[test]
    fn recusa_o_que_nao_confere() {
        let ruins: [&[u8]; 6] = [
            b"\nARQUIVO 0 5 0000000000000000\n%PDF-",
            b"\nARQUIVO 9 1 0\nx",
            b"\nARQUIVO 0 99999999999 0\nx",
            b"\nARQUIVO 0 0 0\n",
            &arquivo(0, b"MZ executavel"),
            &arquivo(1, b"%PDF-1.4")[..20],
        ];
        for ruim in ruins {
            assert!(conversar(&[b"\nPANTHERA?\n", ruim].concat()).1.is_empty());
        }
        // Antes da pergunta, nada é aceito.
        assert!(conversar(&arquivo(1, b"a;b")).1.is_empty());
    }
}
