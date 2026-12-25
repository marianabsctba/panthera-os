//! Assina as regras do Vigia. A chave secreta fica nesta conta do Windows, fora do projeto.
//!
//! - `assinador chave PUBLICA.bin`: cria a chave secreta, se ainda não houver, e grava a pública.
//! - `assinador assinar REGRAS.txt PACOTE.regras`: confere o texto e assina.
//!
//! `--guarda PASTA` antes do comando muda o lugar da chave secreta, para testes.
mod chave;
#[path = "../../abridor/src/windows.rs"]
#[allow(dead_code)]
mod windows;

use std::fs::{self, File};
use std::io::Write;
use std::path::{Path, PathBuf};
use std::{env, io};

use chave::{Chave, VEZES};
use vigia::regras::{abrir_pacote, montar, Regras, MAIOR_PACOTE};

type Resultado<T> = Result<T, String>;

fn main() {
    if let Err(motivo) = rodar(env::args().skip(1).collect()) {
        eprintln!("{motivo}");
        std::process::exit(1);
    }
}

fn erro(contexto: &'static str) -> impl Fn(io::Error) -> String {
    move |e| format!("{contexto}: {e}.")
}

fn rodar(mut args: Vec<String>) -> Resultado<()> {
    let casa = env::var_os("USERPROFILE").ok_or("Não encontrei a sua pasta de usuário.")?;
    let mut guarda = Path::new(&casa).join("Panthera OS - chave das regras");
    if args.first().is_some_and(|a| a == "--guarda") && args.len() > 1 {
        guarda = args.drain(..2).next_back().map(PathBuf::from).unwrap_or(guarda);
    }
    let secreta = guarda.join("chave-secreta.bin");
    match args.iter().map(String::as_str).collect::<Vec<_>>()[..] {
        ["chave", publica] => criar(&guarda, &secreta, Path::new(publica)),
        ["assinar", texto, pacote] => assinar(&secreta, Path::new(texto), Path::new(pacote)),
        _ => Err("Use: assinador chave PUBLICA.bin, ou assinador assinar REGRAS.txt PACOTE.regras".into()),
    }
}

fn sortear() -> Resultado<[u8; 32]> {
    windows::sortear().ok_or_else(|| "O Windows não forneceu números aleatórios.".into())
}

fn criar(guarda: &Path, secreta: &Path, publica: &Path) -> Resultado<()> {
    let chave = if secreta.is_file() {
        println!("A chave secreta já existe. Não vou criar outra por cima.");
        ler(secreta)?
    } else {
        fs::create_dir_all(guarda).map_err(erro("Não consegui criar a pasta da chave"))?;
        let nova = Chave::nova(sortear()?, sortear()?);
        guardar(secreta, &nova)?;
        nova
    };
    fs::write(publica, chave.publica()).map_err(erro("Não consegui gravar a chave pública"))?;
    println!("Chave secreta: {}", secreta.display());
    println!("Chave pública: {}", publica.display());
    Ok(())
}

fn ler(secreta: &Path) -> Resultado<Chave> {
    let protegida = fs::read(secreta).map_err(erro("Não achei a chave secreta"))?;
    let aberta = windows::desproteger(&protegida).ok_or("O Windows não liberou a chave. Ela só abre na conta que a criou.")?;
    let bytes = aberta.try_into().map_err(|_| "A chave secreta está corrompida.")?;
    Ok(Chave::de_bytes(&bytes))
}

/// Grava em outro arquivo e troca: uma queda de luz não pode perder a chave nem a contagem.
fn guardar(secreta: &Path, chave: &Chave) -> Resultado<()> {
    let protegida = windows::proteger(&chave.em_bytes()).ok_or("O Windows não conseguiu proteger a chave.")?;
    let novo = secreta.with_extension("novo");
    let mut f = File::create(&novo).map_err(erro("Não consegui guardar a chave"))?;
    f.write_all(&protegida).and_then(|()| f.sync_all()).map_err(erro("Não consegui guardar a chave"))?;
    drop(f);
    fs::rename(&novo, secreta).map_err(erro("Não consegui guardar a chave"))
}

fn assinar(secreta: &Path, texto: &Path, pacote: &Path) -> Resultado<()> {
    let texto = fs::read_to_string(texto).map_err(erro("Não consegui ler as regras"))?.replace("\r\n", "\n");
    let regras = Regras::ler(&texto).map_err(|e| format!("Não assinei: {e}."))?;
    let mut espaco = [0; MAIOR_PACOTE];
    let dados = montar(&texto, &mut espaco).ok_or("Não assinei: as regras não cabem em um pacote.")?;

    // Trava: dois assinadores ao mesmo tempo usariam a mesma folha.
    let trava = secreta.with_extension("em-uso");
    let _aberta = File::create_new(&trava)
        .map_err(|_| format!("Outro assinador está aberto. Se não estiver, apague {}.", trava.display()))?;
    let feito = (|| {
        let mut chave = ler(secreta)?;
        let folha = chave.proxima;
        if folha >= VEZES {
            return Err("Esta chave já fez as 1024 assinaturas dela. É preciso criar outra.".to_string());
        }
        // A folha é gasta antes de assinar: se algo falhar no meio, ela é perdida, nunca repetida.
        chave.proxima += 1;
        guardar(secreta, &chave)?;
        let assinado = [dados, &chave.assinar(folha, &sortear()?, dados)].concat();
        abrir_pacote(&assinado, &chave.publica()).map_err(|e| format!("A assinatura saiu errada: {e}."))?;
        fs::write(pacote, assinado).map_err(erro("Não consegui gravar o pacote"))?;
        Ok(VEZES - chave.proxima)
    })();
    drop(_aberta);
    let _ = fs::remove_file(&trava);
    let restam = feito?;
    println!("Pacote {} assinado: {} regras, versão {}, de {}.", pacote.display(), regras.iter().count(), regras.versao, regras.data);
    println!("Esta chave ainda pode assinar {restam} vezes.");
    Ok(())
}

#[cfg(test)]
mod testes {
    use super::*;

    const TEXTO: &str = "panthera-regras 1\nversao 2\ndata 2027-01-10\nregra 10 T1204 | serve de exemplo | trecho raro\n";

    #[test]
    fn pacote_assinado_abre_e_o_alterado_nao() {
        let mut chave = Chave::nova([7; 32], [9; 32]);
        let publica = chave.publica();
        let mut espaco = [0; MAIOR_PACOTE];
        let dados = montar(TEXTO, &mut espaco).unwrap();
        // Primeira, uma do meio e última folha.
        for folha in [0, 517, VEZES - 1] {
            chave.proxima = folha + 1;
            let bom = [dados, &chave.assinar(folha, &[3; 32], dados)].concat();
            assert_eq!(abrir_pacote(&bom, &publica).unwrap().versao, 2);
            for i in [0, 17, 30, dados.len() - 2, dados.len(), dados.len() + 100, bom.len() - 1] {
                let mut ruim = bom.clone();
                ruim[i] ^= 1;
                assert!(abrir_pacote(&ruim, &publica).is_err(), "byte {i}");
            }
            assert!(abrir_pacote(&bom[..bom.len() - 1], &publica).is_err());
        }
        // A chave de outra pessoa não serve.
        let mut outra = Chave::nova([8; 32], [9; 32]);
        outra.proxima = 1;
        let falso = [dados, &outra.assinar(0, &[3; 32], dados)].concat();
        assert_eq!(abrir_pacote(&falso, &publica).unwrap_err(), "a assinatura não é da dona do sistema");
    }

    #[test]
    fn chave_guardada_volta_igual() {
        let mut c = Chave::nova([1; 32], [2; 32]);
        c.proxima = 41;
        assert_eq!(Chave::de_bytes(&c.em_bytes()).em_bytes(), c.em_bytes());
    }
}
