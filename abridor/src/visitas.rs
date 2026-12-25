//! Pastas do Windows que o Vigia acompanha: arquivos a examinar e pacotes de regras.
//!
//! Nada é apagado nem alterado: depois do laudo, o arquivo só muda de pasta.
use std::fs::{self, File, OpenOptions};
use std::io::{self, Read, Write};
use std::os::windows::fs::OpenOptionsExt;
use std::path::{Path, PathBuf};
use std::sync::mpsc::{Receiver, RecvTimeoutError};
use std::time::{Duration, SystemTime, UNIX_EPOCH};

use crate::disco::{Carga, Compartilhado, Conteudo, MAIOR};

pub const EXAMINAR: &str = "Examinar";
const REGRAS: &str = "Regras";
const ENTRE_OLHADAS: Duration = Duration::from_millis(700);
const PACIENCIA: Duration = Duration::from_secs(180);
/// Um registro maior que isto vira histórico e outro começa.
const MAIOR_REGISTRO: u64 = 5 << 20;
/// Outros podem ler e renomear, mas não mudar o arquivo durante o exame.
const LER_E_RENOMEAR: u32 = 1 | 4;

const EXPLICACAO: &str = "Solte aqui os arquivos suspeitos, com o Panthera OS aberto.\r\n\
O Vigia examina cada um dentro da m\u{e1}quina virtual, sem executar.\r\n\r\n\
Examinados: ele n\u{e3}o encontrou nada, ou s\u{f3} achou estranho. Leia o laudos.txt.\r\n\
Quarentena: ele achou perigoso. O nome ganha .bloqueado para n\u{e3}o abrir sem querer.\r\n\r\n\
N\u{e3}o encontrar nada n\u{e3}o quer dizer que \u{e9} seguro. O antiv\u{ed}rus do Windows continua valendo.\r\n";
const LEIA: &str = "LEIA-ME.txt";

/// Resposta do sistema sobre o que foi entregue.
#[derive(Clone, PartialEq, Eq, Debug)]
pub enum Resposta {
    Laudo { numero: u64, veredito: u8, sha: String, motivos: String },
    Regras { numero: u64, aceitas: bool, versao: u32, motivo: String },
}

impl Resposta {
    fn numero(&self) -> u64 {
        match self {
            Self::Laudo { numero, .. } | Self::Regras { numero, .. } => *numero,
        }
    }
}

/// Lê um recado do sistema. Tudo é conferido: ele pode ter sido invadido.
pub fn entender(linha: &str) -> Option<Resposta> {
    let c: Vec<&str> = linha.split('\t').collect();
    match c[..] {
        ["LAUDO", numero, veredito, sha, motivos] => Some(Resposta::Laudo {
            numero: numero.parse().ok()?,
            veredito: veredito.parse().ok().filter(|v| *v <= 3)?,
            sha: Some(sha).filter(|s| *s == "?" || s.len() == 64 && s.bytes().all(|b| b.is_ascii_hexdigit()))?.into(),
            motivos: motivos.into(),
        }),
        ["REGRAS", numero, aceitas, versao, motivo] => Some(Resposta::Regras {
            numero: numero.parse().ok()?,
            aceitas: aceitas == "1",
            versao: versao.parse().ok()?,
            motivo: motivo.into(),
        }),
        _ => None,
    }
}

/// Transforma um alerta em uma linha de JSON, para o agente do Wazuh ler.
pub fn alerta_em_json(linha: &str) -> Option<String> {
    let c: Vec<&str> = linha.split('\t').collect();
    let ["ALERTA", numero, gravidade, tecnica, teste, sinais, reacao, quem, titulo] = c[..] else { return None };
    let numero: u32 = numero.parse().ok()?;
    let gravidade: u8 = gravidade.parse().ok().filter(|g| *g <= 15)?;
    let sinais: u32 = sinais.parse().ok()?;
    let t = |s: &str| {
        let mut j = String::from("\"");
        for c in s.chars() {
            match c {
                '"' | '\\' => j.extend(['\\', c]),
                c if c.is_control() => j.push(' '),
                c => j.push(c),
            }
        }
        j + "\""
    };
    Some(format!(
        "{{\"panthera\":{{\"hora\":\"{}\",\"numero\":{numero},\"gravidade\":{gravidade},\"mitre\":{},\"teste\":\"{}\",\
         \"sinais\":{sinais},\"reacao\":{},\"quem\":{},\"titulo\":{}}}}}",
        agora(), t(tecnica), if teste == "teste" { "sim" } else { "nao" }, t(reacao), t(quem), t(titulo)
    ))
}

/// Data e hora em UTC, no formato ISO 8601.
fn agora() -> String {
    em_iso(SystemTime::now().duration_since(UNIX_EPOCH).map_or(0, |d| d.as_secs()))
}

fn em_iso(s: u64) -> String {
    let (dias, resto) = (s / 86400, s % 86400);
    // Calendário contado a partir de março: o dia a mais dos bissextos fica no fim.
    let d = dias + 719_468;
    let era = d / 146_097;
    let doe = d % 146_097;
    let yoe = (doe - doe / 1460 + doe / 36_524 - doe / 146_096) / 365;
    let doy = doe - (365 * yoe + yoe / 4 - yoe / 100);
    let mp = (5 * doy + 2) / 153;
    let (dia, mes) = (doy - (153 * mp + 2) / 5 + 1, if mp < 10 { mp + 3 } else { mp - 9 });
    let ano = yoe + era * 400 + (mes <= 2) as u64;
    format!("{ano:04}-{mes:02}-{dia:02}T{:02}:{:02}:{:02}Z", resto / 3600, resto / 60 % 60, resto % 60)
}

/// Acrescenta uma linha a um registro, sem deixá-lo crescer para sempre.
pub fn registrar(arquivo: &Path, linha: &str) -> io::Result<()> {
    if fs::metadata(arquivo).is_ok_and(|m| m.len() > MAIOR_REGISTRO) {
        fs::rename(arquivo, arquivo.with_extension("antigo"))?;
    }
    let mut f = OpenOptions::new().create(true).append(true).open(arquivo)?;
    f.write_all(format!("{linha}\r\n").as_bytes())
}

pub fn preparar(dados: &Path) -> io::Result<()> {
    fs::create_dir_all(dados.join(EXAMINAR))?;
    fs::create_dir_all(dados.join(REGRAS))?;
    fs::write(dados.join(EXAMINAR).join(LEIA), EXPLICACAO)
}

/// Entrega arquivos ao sistema, um por vez, até ele fechar.
pub fn acompanhar(dados: &Path, disco: &Compartilhado, respostas: &Receiver<Resposta>) {
    // Números novos a cada abertura, para o sistema perceber cada arquivo.
    let mut numero = SystemTime::now().duration_since(UNIX_EPOCH).map_or(1, |d| d.as_micros() as u64);
    // Arquivos que o Windows não deixou ler, para não insistir.
    let mut pulados: Vec<PathBuf> = Vec::new();
    loop {
        match respostas.recv_timeout(ENTRE_OLHADAS) {
            Err(RecvTimeoutError::Disconnected) => return,
            // Resposta atrasada de um arquivo de que já se desistiu.
            Ok(_) => continue,
            Err(RecvTimeoutError::Timeout) => {}
        }
        let Some((carga, caminho)) = proximo(dados, &pulados) else { continue };
        let nome = caminho.file_name().unwrap_or_default().to_string_lossy().into_owned();
        // Aberto até o fim: o arquivo examinado é o mesmo que muda de pasta.
        let lido = OpenOptions::new().read(true).share_mode(LER_E_RENOMEAR).open(&caminho).and_then(|mut f| {
            let tamanho = f.metadata()?.len();
            let mut d = Vec::new();
            if tamanho <= MAIOR as u64 {
                (&mut f).take(MAIOR as u64).read_to_end(&mut d)?;
            }
            Ok((f, tamanho, d))
        });
        let (aberto, tamanho, conteudo) = match lido {
            Ok(l) => l,
            Err(e) if e.raw_os_error() == Some(32) => continue, // Ainda está sendo copiado.
            Err(e) => {
                let _ = registrar(&dados.join("laudos.txt"), &format!("{} | {nome} | não consegui ler: {e}", agora()));
                pulados.push(caminho);
                continue;
            }
        };
        numero += 1;
        if let Ok(mut d) = disco.lock() {
            *d = Conteudo::novo(carga, numero, &nome, tamanho, conteudo);
        }
        let resposta = loop {
            match respostas.recv_timeout(PACIENCIA) {
                Ok(r) if r.numero() == numero => break Some(r),
                Ok(_) => {}
                Err(RecvTimeoutError::Timeout) => break None,
                Err(RecvTimeoutError::Disconnected) => return,
            }
        };
        // Sem resposta, o arquivo fica onde está e é examinado na próxima vez.
        let Some(resposta) = resposta else {
            pulados.push(caminho);
            continue;
        };
        let (linha, pasta, sufixo) = concluir(&resposta);
        if registrar(&dados.join("laudos.txt"), &format!("{} | {nome} | {linha}", agora())).is_err()
            || mudar(&caminho, &dados.join(pasta), &format!("{nome}{sufixo}")).is_err()
        {
            pulados.push(caminho);
        }
        drop(aberto);
    }
}

/// Texto do registro, pasta de destino e o que acrescentar ao nome.
fn concluir(r: &Resposta) -> (String, &'static str, &'static str) {
    match r {
        Resposta::Laudo { veredito, sha, motivos, .. } => {
            let (conclusao, pasta, sufixo) = match veredito {
                0 => ("não encontrei nada", "Examinados", ""),
                1 => ("SUSPEITO", "Examinados", ""),
                2 => ("PERIGOSO", "Quarentena", ".bloqueado"),
                _ => ("não consegui examinar", "Examinados", ""),
            };
            (format!("{conclusao} | {motivos} | SHA-256 {sha}"), pasta, sufixo)
        }
        Resposta::Regras { aceitas: true, versao, .. } => (format!("regras versão {versao} aceitas"), r"Regras\Aceitas", ""),
        Resposta::Regras { motivo, .. } => (format!("pacote de regras recusado: {motivo}"), r"Regras\Recusadas", ""),
    }
}

/// O próximo arquivo a entregar. As regras passam na frente.
fn proximo(dados: &Path, pulados: &[PathBuf]) -> Option<(Carga, PathBuf)> {
    [(Carga::Regras, REGRAS), (Carga::Arquivo, EXAMINAR)].into_iter().find_map(|(carga, pasta)| {
        let achados = fs::read_dir(dados.join(pasta)).ok()?.filter_map(Result::ok);
        let mut achados: Vec<_> = achados
            // Atalho de sistema de arquivos poderia apontar para fora daqui.
            .filter(|e| e.file_type().is_ok_and(|t| t.is_file()) && e.file_name() != LEIA)
            .map(|e| e.path())
            .filter(|c| carga == Carga::Arquivo || c.extension().is_some_and(|x| x == "regras"))
            .filter(|c| !pulados.contains(c))
            .collect();
        achados.sort();
        achados.into_iter().next().map(|c| (carga, c))
    })
}

/// Muda de pasta com um nome livre, sem nunca substituir outro arquivo.
fn mudar(de: &Path, pasta: &Path, nome: &str) -> io::Result<PathBuf> {
    fs::create_dir_all(pasta)?;
    for n in 1..10_000 {
        let destino = if n == 1 { pasta.join(nome) } else { pasta.join(format!("{n} - {nome}")) };
        // Reserva o nome: `rename` substituiria um arquivo que já estivesse lá.
        match File::create_new(&destino) {
            Ok(_) => {
                fs::rename(de, &destino).inspect_err(|_| {
                    let _ = fs::remove_file(&destino);
                })?;
                return Ok(destino);
            }
            Err(e) if e.kind() == io::ErrorKind::AlreadyExists => {}
            Err(e) => return Err(e),
        }
    }
    Err(io::ErrorKind::AlreadyExists.into())
}

#[cfg(test)]
mod testes {
    use super::*;
    use std::sync::mpsc::channel;

    fn pasta(nome: &str) -> PathBuf {
        let p = std::env::temp_dir().join(format!("panthera-{nome}-{}", std::process::id()));
        let _ = fs::remove_dir_all(&p);
        preparar(&p).unwrap();
        p
    }

    #[test]
    fn recados_estranhos_sao_ignorados() {
        assert!(entender("LAUDO\t7\t2\t?\tmotivo").is_some());
        for ruim in ["", "LAUDO", "LAUDO\t7\t9\t?\tx", "LAUDO\tx\t0\t?\tx", "LAUDO\t7\t0\t..\\..\tx", "REGRAS\t1\t1\t-1\tx", "LAUDO\t7\t2\t?\ta\tb"] {
            assert!(entender(ruim).is_none(), "{ruim}");
        }
        let j = alerta_em_json("ALERTA\t3\t13\tT1204.002\treal\t1\tnada\ta\"b\\\u{7}\tArquivo perigoso").unwrap();
        assert!(j.contains(r#""quem":"a\"b\\ ""#) && j.contains(r#""gravidade":13"#), "{j}");
        assert!(alerta_em_json("ALERTA\t3\t99\tT1\treal\t1\tn\tq\tt").is_none());
    }

    #[test]
    fn datas() {
        assert_eq!(em_iso(0), "1970-01-01T00:00:00Z");
        assert_eq!(em_iso(951_782_400), "2000-02-29T00:00:00Z");
        assert_eq!(em_iso(1_798_156_799), "2026-12-24T23:59:59Z");
    }

    #[test]
    fn cada_arquivo_vai_para_a_pasta_certa_sem_mudar() {
        let p = pasta("visitas");
        for n in ["a-bom.txt", "b-mau.exe"] {
            fs::write(p.join(EXAMINAR).join(n), n).unwrap();
        }
        fs::write(p.join(REGRAS).join("x.regras"), "pacote").unwrap();
        fs::create_dir_all(p.join("Quarentena")).unwrap();
        fs::write(p.join("Quarentena").join("b-mau.exe.bloqueado"), "mais antigo").unwrap();
        let (disco, (envia, recebe)) = (Compartilhado::default(), channel());
        let (d, q) = (disco.clone(), p.clone());
        let t = std::thread::spawn(move || acompanhar(&q, &d, &recebe));
        let mut ultimo = 0;
        for veredito in [None, Some(0), Some(2)] {
            // Lê o disco como o sistema leria.
            let numero = loop {
                std::thread::sleep(Duration::from_millis(50));
                let n = disco.lock().unwrap().numero();
                if n != ultimo {
                    break n;
                }
            };
            ultimo = numero;
            envia.send(match veredito {
                None => Resposta::Regras { numero, aceitas: true, versao: 2, motivo: String::new() },
                Some(veredito) => Resposta::Laudo { numero, veredito, sha: "?".into(), motivos: String::new() },
            }).unwrap();
        }
        std::thread::sleep(Duration::from_millis(300));
        drop(envia);
        t.join().unwrap();
        let ler = |c: &str| fs::read_to_string(p.join(c)).unwrap();
        assert_eq!(ler(r"Regras\Aceitas\x.regras"), "pacote");
        assert_eq!(ler(r"Examinados\a-bom.txt"), "a-bom.txt");
        assert_eq!(ler(r"Quarentena\b-mau.exe.bloqueado"), "mais antigo");
        assert_eq!(ler(r"Quarentena\2 - b-mau.exe.bloqueado"), "b-mau.exe");
        assert_eq!(ler("laudos.txt").lines().count(), 3);
        fs::remove_dir_all(p).unwrap();
    }
}
