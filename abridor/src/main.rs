//! Abre o Panthera OS em uma máquina virtual sem rede, entrega a chave do disco e recebe os
//! arquivos que a pessoa deixou sair.
//!
//! `PantheraOS.exe [--dados PASTA] [--teste CANO]`: o modo de teste roda sem janela e aceita
//! comandos do QEMU pelo cano `\\.\pipe\CANO`.
#![windows_subsystem = "windows"]

mod passagem;
mod windows;

use std::fs::{self, File, OpenOptions};
use std::os::windows::fs::OpenOptionsExt;
use std::os::windows::process::CommandExt;
use std::path::{Path, PathBuf};
use std::process::{Command, Stdio};
use std::{env, io};

const QEMU: &str = r"C:\Program Files\qemu";
const SEM_CONSOLE: u32 = 0x0800_0000;

type Resultado<T> = Result<T, String>;

struct Opcoes {
    dados: PathBuf,
    teste: Option<String>,
}

fn main() {
    if let Err(motivo) = opcoes().and_then(|o| abrir(&o)) {
        eprintln!("{motivo}");
        if !env::args().any(|a| a == "--teste") {
            windows::avisar(&motivo);
        }
        std::process::exit(1);
    }
}

fn opcoes() -> Resultado<Opcoes> {
    let casa = env::var_os("USERPROFILE").ok_or("Não encontrei a sua pasta de usuário.")?;
    let mut o = Opcoes { dados: Path::new(&casa).join("Panthera OS"), teste: None };
    let mut args = env::args().skip(1);
    while let Some(a) = args.next() {
        let valor = args.next().ok_or("Faltou o valor de uma opção.")?;
        match a.as_str() {
            "--dados" => o.dados = valor.into(),
            "--teste" if valor.chars().all(|c| c.is_ascii_alphanumeric()) => o.teste = Some(valor),
            _ => return Err(format!("Não conheço a opção {a}.")),
        }
    }
    Ok(o)
}

fn abrir(o: &Opcoes) -> Resultado<()> {
    let aqui = env::current_exe().map_err(erro("Não descobri onde estou"))?;
    let sistema = aqui.parent().unwrap_or(Path::new(".")).join("sistema");
    if !sistema.join(r"EFI\BOOT\BOOTX64.EFI").is_file() {
        return Err("Não achei a pasta \"sistema\" ao lado do programa. Rode o instalar.ps1.".into());
    }
    let qemu = Path::new(QEMU).join("qemu-system-x86_64.exe");
    if !qemu.is_file() {
        return Err(format!("O QEMU não está instalado em {QEMU}."));
    }
    fs::create_dir_all(&o.dados).map_err(erro("Não consegui criar a pasta dos dados"))?;
    // Aberta sem compartilhar até o fim: duas janelas estragariam o mesmo disco.
    let _trava = OpenOptions::new()
        .create(true)
        .truncate(false)
        .write(true)
        .share_mode(0)
        .open(o.dados.join("em-uso"))
        .map_err(|_| "O Panthera OS já está aberto. Uma pantera por vez.")?;
    let disco = o.dados.join("gavetas.img");
    let chave = chave_do_disco(&o.dados.join("chave.bin"), &disco)?;

    let mut c = Command::new(qemu);
    c.args(["-name", "Panthera OS", "-nodefaults", "-no-reboot", "-machine", "q35", "-cpu", "max"])
        .args(["-m", "256M", "-nic", "none", "-vga", "std", "-rtc", "base=localtime"])
        .arg("-drive")
        .arg(format!(r"if=pflash,format=raw,readonly=on,file={QEMU}\share\edk2-x86_64-code.fd"))
        .arg("-drive")
        .arg(format!("if=virtio,format=raw,readonly=on,file=fat:{}", texto(&sistema)?))
        .arg("-drive")
        .arg(format!("if=none,id=gavetas,format=raw,file={}", texto(&disco)?))
        .args(["-device", "piix3-ide,id=ide", "-device", "ide-hd,drive=gavetas,bus=ide.0"])
        .arg("-serial")
        .arg(format!("file:{}", texto(&o.dados.join("diario.txt"))?))
        .args(["-serial", "stdio"]);
    match &o.teste {
        Some(cano) => c.args(["-display", "none", "-qmp", &format!("pipe:{cano}")]),
        None => c.args(["-display", "gtk,zoom-to-fit=on,show-menubar=off"]),
    };
    let mut maquina = c
        .stdin(Stdio::piped())
        .stdout(Stdio::piped())
        .stderr(File::create(o.dados.join("qemu.txt")).map_err(erro("Não consegui criar o registro"))?)
        .creation_flags(SEM_CONSOLE)
        .spawn()
        .map_err(erro("O QEMU não abriu"))?;
    let (entrada, saida) = (maquina.stdin.take(), maquina.stdout.take());
    if let (Some(mut entrada), Some(saida)) = (entrada, saida) {
        let pasta = o.dados.join("Exportados");
        let resposta = passagem::resposta(&chave, windows::leiaute());
        passagem::atender(saida, &mut entrada, &resposta, |tipo, dados| {
            let arquivo = guardar(&pasta, tipo, dados)?;
            if o.teste.is_none() {
                // Só mostra a pasta. Abrir o arquivo é decisão da pessoa.
                let _ = Command::new("explorer").raw_arg(format!("/select,\"{}\"", arquivo.display())).spawn();
            }
            Ok(())
        })
        .map_err(erro("A passagem de arquivos falhou"))?;
    }
    let fim = maquina.wait().map_err(erro("Perdi o QEMU de vista"))?;
    if fim.success() {
        Ok(())
    } else {
        Err(format!("O QEMU fechou com erro. Os detalhes estão em {}.", o.dados.join("qemu.txt").display()))
    }
}

fn erro(contexto: &'static str) -> impl Fn(io::Error) -> String {
    move |e| format!("{contexto}: {e}.")
}

/// Vírgula separa opções do QEMU, e a forma de escapar é repeti-la.
fn texto(caminho: &Path) -> Resultado<String> {
    let t = caminho.to_str().ok_or("O caminho da pasta tem letras que o QEMU não entende.")?;
    Ok(t.replace(',', ",,"))
}

/// Lê a chave protegida pela conta do Windows, ou cria disco e chave na primeira vez.
fn chave_do_disco(chave: &Path, disco: &Path) -> Resultado<[u8; 32]> {
    if chave.is_file() {
        let protegida = fs::read(chave).map_err(erro("Não consegui ler a chave do disco"))?;
        let aberta = windows::desproteger(&protegida)
            .ok_or("O Windows não liberou a chave do disco. Ela só abre na conta que a criou.")?;
        if !disco.is_file() {
            return Err("A chave existe, mas o disco gavetas.img sumiu. Não vou criar outro por cima.".into());
        }
        return aberta.try_into().map_err(|_| "A chave do disco está corrompida.".into());
    }
    if disco.exists() {
        return Err("O disco existe, mas a chave dele sumiu. Sem chave.bin, ele não abre.".into());
    }
    let nova = windows::sortear().ok_or("O Windows não forneceu números aleatórios.")?;
    let protegida = windows::proteger(&nova).ok_or("O Windows não conseguiu proteger a chave.")?;
    let f = File::create_new(disco).map_err(erro("Não consegui criar o disco"))?;
    f.set_len(gaveta::SETORES as u64 * gaveta::SETOR as u64).map_err(erro("Não há espaço para o disco"))?;
    fs::write(chave, protegida).map_err(erro("Não consegui guardar a chave"))?;
    Ok(nova)
}

/// Salva com o próximo nome livre, sem nunca substituir um arquivo.
fn guardar(pasta: &Path, tipo: passagem::Tipo, dados: &[u8]) -> io::Result<PathBuf> {
    fs::create_dir_all(pasta)?;
    let (nome, extensao) = match tipo {
        passagem::Tipo::Pdf => ("Texto", "pdf"),
        passagem::Tipo::Csv => ("Planilha", "csv"),
    };
    for n in 1.. {
        let caminho = pasta.join(format!("{nome} {n}.{extensao}"));
        match File::create_new(&caminho) {
            Ok(mut f) => {
                io::Write::write_all(&mut f, dados)?;
                return Ok(caminho);
            }
            Err(e) if e.kind() == io::ErrorKind::AlreadyExists => {}
            Err(e) => return Err(e),
        }
    }
    unreachable!()
}
