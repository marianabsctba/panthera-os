//! Exame de arquivos por sinais, sem executar nada.
//!
//! O examinador roda em um processo sem acesso a nada. Se o arquivo conseguir enganá-lo ou
//! derrubá-lo, o prejuízo é um laudo errado. Por isso o laudo é conferido por quem o recebe.
use sha2::{Digest, Sha256};

use crate::regras::{self, Regra, Regras};

/// Maior arquivo aceito, em bytes.
pub const MAIOR: usize = 8 << 20;
/// Tamanho de um laudo em bytes.
pub const LAUDO: usize = 1 + 8 + 8 + 32;

/// O que o conteúdo é de verdade, sem confiar no nome.
#[allow(missing_docs)]
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
#[repr(u8)]
pub enum Tipo {
    Desconhecido,
    Programa,
    ProgramaLinux,
    Pdf,
    Compactado,
    Office,
    OfficeAntigo,
    Atalho,
    Imagem,
    Texto,
}

impl Tipo {
    const TODOS: [(Self, &'static str); 10] = [
        (Self::Desconhecido, "formato desconhecido"),
        (Self::Programa, "programa do Windows"),
        (Self::ProgramaLinux, "programa do Linux"),
        (Self::Pdf, "PDF"),
        (Self::Compactado, "arquivo compactado"),
        (Self::Office, "documento do Office"),
        (Self::OfficeAntigo, "Office antigo ou instalador"),
        (Self::Atalho, "atalho do Windows"),
        (Self::Imagem, "imagem"),
        (Self::Texto, "texto ou script"),
    ];

    /// Nome para mostrar.
    pub fn nome(self) -> &'static str {
        Self::TODOS[self as usize].1
    }
}

/// Um sinal de perigo encontrado no arquivo.
#[allow(missing_docs)]
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
#[repr(u8)]
pub enum Achado {
    Eicar,
    NomeDisfarcado,
    ConteudoDisfarcado,
    CodigoGravavel,
    Empacotado,
    InjetaCodigo,
    ProgramaTorto,
    PdfComScript,
    PdfExecuta,
    Macro,
    MacroAutomatica,
    ComandoEscondido,
    BaixaEExecuta,
    ApagaCopias,
    NotaDeResgate,
    Persistencia,
    AtalhoPerigoso,
    ProgramaCompactado,
}

impl Achado {
    /// Peso, técnica do MITRE ATT&CK e explicação, na ordem do `enum`.
    const TODOS: [(Self, u32, &'static str, &'static str); 18] = [
        (Self::Eicar, 10, "T1204.002", "é o arquivo de teste dos antivírus (EICAR)"),
        (Self::NomeDisfarcado, 10, "T1036.007", "o nome esconde a extensão verdadeira"),
        (Self::ConteudoDisfarcado, 10, "T1036.008", "é um programa fingindo ser outra coisa"),
        (Self::CodigoGravavel, 4, "T1027.002", "tem código que se reescreve"),
        (Self::Empacotado, 4, "T1027.002", "o código está embaralhado"),
        (Self::InjetaCodigo, 8, "T1055", "sabe injetar código em outros programas"),
        (Self::ProgramaTorto, 4, "T1027", "a estrutura do programa está errada"),
        (Self::PdfComScript, 4, "T1204.002", "o PDF carrega um script"),
        (Self::PdfExecuta, 10, "T1204.002", "o PDF tenta abrir um programa"),
        (Self::Macro, 4, "T1204.002", "tem macro"),
        (Self::MacroAutomatica, 10, "T1059.005", "a macro roda sozinha ao abrir"),
        (Self::ComandoEscondido, 10, "T1059.001", "esconde um comando do PowerShell"),
        (Self::BaixaEExecuta, 10, "T1105", "baixa algo da internet para executar"),
        (Self::ApagaCopias, 10, "T1490", "apaga as cópias de segurança do Windows"),
        (Self::NotaDeResgate, 10, "T1486", "contém um pedido de resgate"),
        (Self::Persistencia, 4, "T1547.001", "se instala para rodar toda vez"),
        (Self::AtalhoPerigoso, 10, "T1204.002", "o atalho executa comandos"),
        (Self::ProgramaCompactado, 4, "T1204.002", "leva um programa ou script dentro"),
    ];

    fn ficha(self) -> &'static (Self, u32, &'static str, &'static str) {
        &Self::TODOS[self as usize]
    }

    /// Explicação para mostrar.
    pub fn texto(self) -> &'static str {
        self.ficha().3
    }

    /// Técnica do MITRE ATT&CK.
    pub fn tecnica(self) -> &'static str {
        self.ficha().2
    }
}

/// Conclusão do exame. Não existe "limpo": só "não encontrei nada".
#[derive(Clone, Copy, PartialEq, Eq, PartialOrd, Ord, Debug)]
#[repr(u8)]
pub enum Veredito {
    /// Nenhum sinal conhecido.
    NadaEncontrado,
    /// Sinais que também existem em arquivos honestos.
    Suspeito,
    /// Sinais que arquivos honestos quase nunca têm.
    Perigoso,
}

/// Resultado do exame.
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub struct Laudo {
    /// O que o conteúdo é.
    pub tipo: Tipo,
    achados: u64,
    /// Regras do pacote que acusaram, pela ordem.
    regras: u64,
    /// SHA-256 do conteúdo.
    pub impressao: [u8; 32],
}

impl Laudo {
    /// Sinais encontrados.
    pub fn achados(&self) -> impl Iterator<Item = Achado> + '_ {
        Achado::TODOS.iter().filter(|(a, ..)| self.achados >> *a as u8 & 1 != 0).map(|(a, ..)| *a)
    }

    /// Regras do pacote que acusaram.
    pub fn acusaram<'a>(&self, regras: Regras<'a>) -> impl Iterator<Item = Regra<'a>> {
        let marcadas = self.regras;
        regras.iter().enumerate().filter(move |(i, _)| marcadas >> i & 1 != 0).map(|(_, r)| r)
    }

    /// Conclusão, pela soma dos pesos.
    pub fn veredito(&self, regras: Regras) -> Veredito {
        let do_sistema: u32 = self.achados().map(|a| a.ficha().1).sum();
        match do_sistema + self.acusaram(regras).map(|r| r.peso).sum::<u32>() {
            0..4 => Veredito::NadaEncontrado,
            4..10 => Veredito::Suspeito,
            _ => Veredito::Perigoso,
        }
    }

    /// Forma enviada pelo examinador.
    pub fn em_bytes(&self) -> [u8; LAUDO] {
        let mut b = [0; LAUDO];
        b[0] = self.tipo as u8;
        b[1..9].copy_from_slice(&self.achados.to_le_bytes());
        b[9..17].copy_from_slice(&self.regras.to_le_bytes());
        b[17..].copy_from_slice(&self.impressao);
        b
    }

    /// Lê um laudo, recusando valores que não existem.
    pub fn de_bytes(b: &[u8; LAUDO], pacote: Regras) -> Option<Self> {
        let achados = u64::from_le_bytes(*b[1..].first_chunk()?);
        let regras = u64::from_le_bytes(*b[9..].first_chunk()?);
        let impressao = *b[17..].first_chunk()?;
        let tipo = Tipo::TODOS.get(b[0] as usize)?.0;
        let existem = achados >> Achado::TODOS.len() == 0 && regras.checked_shr(pacote.iter().count() as u32).unwrap_or(0) == 0;
        existem.then_some(Self { tipo, achados, regras, impressao })
    }

    fn achar(&mut self, a: Achado) {
        self.achados |= 1 << a as u8;
    }
}

/// Caracteres que viram o texto ao contrário e disfarçam a extensão.
pub fn inverte_texto(c: char) -> bool {
    matches!(c, '\u{202A}'..='\u{202E}' | '\u{2066}'..='\u{2069}' | '\u{200E}' | '\u{200F}')
}

/// Extensões que o Windows executa com dois cliques.
const EXECUTAVEIS: [&str; 20] = [
    "exe", "scr", "com", "pif", "bat", "cmd", "ps1", "vbs", "vbe", "js", "jse", "wsf", "hta", "msi", "lnk",
    "dll", "cpl", "jar", "reg", "sys",
];
/// Outras extensões que costumam guardar um programa do Windows.
const DE_PROGRAMA: [&str; 6] = ["ocx", "drv", "efi", "mui", "node", "pyd"];
/// Extensões que as pessoas abrem sem medo.
const INOCENTES: [&str; 16] = [
    "pdf", "doc", "docx", "xls", "xlsx", "ppt", "pptx", "jpg", "jpeg", "png", "gif", "txt", "csv", "mp3",
    "mp4", "zip",
];

fn extensao(nome: &str) -> Option<(&str, &str)> {
    nome.trim_end().rsplit_once('.').map(|(resto, e)| (resto, e.trim()))
}

fn uma_de(lista: &[&str], e: &str) -> bool {
    lista.iter().any(|x| x.eq_ignore_ascii_case(e))
}

/// Examina um arquivo. O conteúdo é usado como rascunho e não serve para mais nada depois.
pub fn examinar(nome: &str, dados: &mut [u8], regras: Regras) -> Laudo {
    let mut l = Laudo { tipo: reconhecer(dados), achados: 0, regras: 0, impressao: Sha256::digest(&*dados).into() };
    let (resto, fim) = extensao(nome).unwrap_or((nome, ""));
    let executavel = uma_de(&EXECUTAVEIS, fim);
    let dupla = executavel && extensao(resto).is_some_and(|(_, e)| uma_de(&INOCENTES, e));
    if dupla || nome.chars().any(inverte_texto) {
        l.achar(Achado::NomeDisfarcado);
    }
    match l.tipo {
        Tipo::Programa => {
            if !fim.is_empty() && !executavel && !uma_de(&DE_PROGRAMA, fim) {
                l.achar(Achado::ConteudoDisfarcado);
            }
            if programa(&mut l, dados).is_none() {
                l.achar(Achado::ProgramaTorto);
            }
        }
        Tipo::Compactado | Tipo::Office => compactado(&mut l, dados),
        _ => {}
    }
    let dados = simplificar(dados);
    palavras(&mut l, dados);
    l.regras = do_pacote(dados, regras);
    l
}

/// Quais regras do pacote têm todos os trechos no arquivo.
fn do_pacote(d: &[u8], regras: Regras) -> u64 {
    let mut trechos = [""; regras::TRECHOS];
    let mut comeca = [0u128; 256];
    let todos = regras.iter().flat_map(|r| r.trechos());
    for (i, (vaga, t)) in trechos.iter_mut().zip(todos).enumerate() {
        *vaga = t;
        comeca[t.as_bytes()[0] as usize] |= 1 << i;
    }
    let mut vistos = 0u128;
    for (p, b) in d.iter().enumerate() {
        let mut faltam = comeca[*b as usize] & !vistos;
        while faltam != 0 {
            let i = faltam.trailing_zeros();
            faltam &= faltam - 1;
            if d[p..].starts_with(trechos[i as usize].as_bytes()) {
                vistos |= 1 << i;
            }
        }
    }
    let mut proximo = 0;
    regras.iter().enumerate().fold(0, |marcadas, (i, r)| {
        let todos = r.trechos().fold(true, |todos, _| {
            proximo += 1;
            todos && vistos >> (proximo - 1) & 1 != 0
        });
        marcadas | (todos as u64) << i
    })
}

/// Tira os zeros e passa para minúsculas: o texto de 16 bits do Windows fica igual ao comum.
fn simplificar(dados: &mut [u8]) -> &[u8] {
    let mut n = 0;
    for i in 0..dados.len() {
        if dados[i] != 0 {
            dados[n] = dados[i].to_ascii_lowercase();
            n += 1;
        }
    }
    &dados[..n]
}

fn reconhecer(d: &[u8]) -> Tipo {
    let em = |i: usize, m: &[u8]| d.get(i..).is_some_and(|r| r.starts_with(m));
    let perto = |ate: usize, m: &[u8]| d[..d.len().min(ate)].windows(m.len()).any(|j| j == m);
    if em(0, b"MZ") && u32_em(d, 0x3C).is_some_and(|i| em(i as usize, b"PE\0\0")) {
        Tipo::Programa
    } else if em(0, b"\x7FELF") {
        Tipo::ProgramaLinux
    } else if perto(1024, b"%PDF-") {
        Tipo::Pdf
    } else if em(0, b"PK\x03\x04") {
        if perto(4096, b"[Content_Types].xml") { Tipo::Office } else { Tipo::Compactado }
    } else if em(0, b"Rar!") || em(0, b"7z\xBC\xAF") || em(0, b"\x1F\x8B") {
        Tipo::Compactado
    } else if em(0, b"\xD0\xCF\x11\xE0\xA1\xB1\x1A\xE1") {
        Tipo::OfficeAntigo
    } else if em(0, b"\x4C\0\0\0\x01\x14\x02\0") {
        Tipo::Atalho
    } else if em(0, b"\x89PNG") || em(0, b"\xFF\xD8\xFF") || em(0, b"GIF8") || em(0, b"BM") {
        Tipo::Imagem
    } else {
        let amostra = &d[..d.len().min(4096)];
        let estranhos = amostra.iter().any(|b| *b < 9 || (14..32).contains(b));
        let texto = em(0, b"\xFF\xFE") || !amostra.is_empty() && !estranhos;
        if texto { Tipo::Texto } else { Tipo::Desconhecido }
    }
}

fn u16_em(d: &[u8], i: usize) -> Option<u16> {
    d.get(i..i.checked_add(2)?).map(|b| u16::from_le_bytes([b[0], b[1]]))
}

fn u32_em(d: &[u8], i: usize) -> Option<u32> {
    d.get(i..i.checked_add(4)?).map(|b| u32::from_le_bytes([b[0], b[1], b[2], b[3]]))
}

/// Olha as seções de um programa do Windows. `None` se a estrutura não fizer sentido.
fn programa(l: &mut Laudo, d: &[u8]) -> Option<()> {
    const DLL: u16 = 0x2000;
    let coff = u32_em(d, 0x3C)? as usize + 4;
    let quantas = u16_em(d, coff + 2)? as usize;
    let opcional = coff + 20;
    let entrada = u32_em(d, opcional + 16)?;
    let tabela = opcional + u16_em(d, coff + 16)? as usize;
    let dll = u16_em(d, coff + 18)? & DLL != 0;
    if quantas == 0 || quantas > 96 {
        return None;
    }
    let mut dentro = dll && entrada == 0;
    for s in (0..quantas).map(|i| tabela + i * 40) {
        let (tamanho, rva) = (u32_em(d, s + 8)?, u32_em(d, s + 12)?);
        let (bruto, inicio) = (u32_em(d, s + 16)?, u32_em(d, s + 20)? as usize);
        let marcas = u32_em(d, s + 36)?;
        let (codigo, escrita) = (marcas & 1 << 29 != 0, marcas & 1 << 31 != 0);
        dentro |= entrada >= rva && entrada - rva < tamanho.max(bruto);
        if codigo && escrita {
            l.achar(Achado::CodigoGravavel);
        }
        let conteudo = if bruto == 0 { &[][..] } else { d.get(inicio..inicio.checked_add(bruto as usize)?)? };
        if codigo && conteudo.len() >= 1024 && entropia(conteudo) > 7200 {
            l.achar(Achado::Empacotado);
        }
    }
    dentro.then_some(())
}

/// Entropia de Shannon em milésimos de bit por byte: 8000 é ruído puro.
pub fn entropia(d: &[u8]) -> u32 {
    if d.is_empty() {
        return 0;
    }
    let mut conta = [0u32; 256];
    d.iter().for_each(|b| conta[*b as usize] += 1);
    // H = log2(n) - soma(c * log2(c)) / n, sem ponto flutuante.
    let soma: u64 = conta.iter().filter(|c| **c > 0).map(|c| *c as u64 * log2(*c)).sum();
    let h = log2(d.len() as u32).saturating_sub(soma / d.len() as u64);
    ((h * 1000) >> 16) as u32
}

/// Logaritmo na base 2, com 16 bits de fração.
fn log2(n: u32) -> u64 {
    let inteiro = n.ilog2();
    let mut x = (n as u64) << (31 - inteiro);
    let mut r = inteiro as u64;
    for _ in 0..16 {
        x = (x * x) >> 31;
        let passou = x >> 32;
        r = r << 1 | passou;
        x >>= passou;
    }
    r
}

/// Procura programas e macros entre os nomes guardados em um ZIP.
fn compactado(l: &mut Laudo, d: &[u8]) {
    const ITEM: &[u8] = b"PK\x01\x02";
    for i in (0..d.len().saturating_sub(45)).filter(|i| d[*i..].starts_with(ITEM)) {
        let tamanho = u16_em(d, i + 28).unwrap_or(0) as usize;
        let nome = d.get(i + 46..i + 46 + tamanho).and_then(|n| core::str::from_utf8(n).ok()).unwrap_or("");
        if l.tipo == Tipo::Compactado && extensao(nome).is_some_and(|(_, e)| uma_de(&EXECUTAVEIS, e)) {
            l.achar(Achado::ProgramaCompactado);
        }
        if nome.ends_with("vbaProject.bin") {
            l.achar(Achado::Macro);
        }
    }
}

/// Assunto de um trecho procurado.
#[derive(Clone, Copy)]
#[repr(u8)]
enum Assunto {
    Decifra,
    ComandoCifrado,
    Escondido,
    Executa,
    Baixa,
    ApagaCopias,
    Pagamento,
    Resgate,
    Persiste,
    ReservaMemoria,
    EscreveMemoria,
    CriaThread,
    ScriptDePdf,
    LancaDePdf,
    MacroSozinha,
    Interpretador,
}

/// Trechos procurados em qualquer arquivo, sempre em minúsculas.
const TRECHOS: [(&str, Assunto); 41] = {
    use Assunto::*;
    [
        ("frombase64string", Decifra),
        ("-encodedcommand", ComandoCifrado),
        ("-windowstyle hidden", Escondido),
        ("-w hidden", Escondido),
        ("invoke-expression", Executa),
        ("iex(", Executa),
        ("iex (", Executa),
        ("|iex", Executa),
        ("| iex", Executa),
        ("start-process", Executa),
        ("shellexecute", Executa),
        ("downloadstring", Baixa),
        ("downloadfile", Baixa),
        ("urldownloadtofile", Baixa),
        ("certutil -urlcache", Baixa),
        ("bitsadmin /transfer", Baixa),
        ("vssadmin delete shadows", ApagaCopias),
        ("vssadmin.exe delete shadows", ApagaCopias),
        ("wbadmin delete catalog", ApagaCopias),
        ("shadowcopy delete", ApagaCopias),
        (".onion", Pagamento),
        ("bitcoin", Pagamento),
        ("files have been encrypted", Resgate),
        ("files are encrypted", Resgate),
        ("arquivos foram criptografados", Resgate),
        ("currentversion\\run", Persiste),
        ("schtasks /create", Persiste),
        ("new-scheduledtask", Persiste),
        ("virtualallocex", ReservaMemoria),
        ("writeprocessmemory", EscreveMemoria),
        ("createremotethread", CriaThread),
        ("/javascript", ScriptDePdf),
        ("/launch", LancaDePdf),
        ("autoopen", MacroSozinha),
        ("auto_open", MacroSozinha),
        ("document_open", MacroSozinha),
        ("workbook_open", MacroSozinha),
        ("wscript.shell", Interpretador),
        ("powershell", Interpretador),
        ("cmd.exe", Interpretador),
        ("mshta", Interpretador),
    ]
};

fn palavras(l: &mut Laudo, d: &[u8]) {
    // Quais trechos começam com cada byte: a maioria das posições não compara nada.
    let mut comeca = [0u64; 256];
    for (i, (t, _)) in TRECHOS.iter().enumerate() {
        comeca[t.as_bytes()[0] as usize] |= 1 << i;
    }
    let (mut vistos, mut assuntos) = (0u64, 0u32);
    for (p, b) in d.iter().enumerate() {
        let mut faltam = comeca[*b as usize] & !vistos;
        while faltam != 0 {
            let i = faltam.trailing_zeros() as usize;
            faltam &= faltam - 1;
            if d[p..].starts_with(TRECHOS[i].0.as_bytes()) {
                vistos |= 1 << i;
                assuntos |= 1 << TRECHOS[i].1 as u8;
            }
        }
        // Em duas partes: inteiro, este programa seria acusado pelo antivírus do Windows.
        if *b == b'$' && d[p..].starts_with(b"$eicar-standard") && d[p + 15..].starts_with(b"-antivirus-test-file!$") {
            l.achar(Achado::Eicar);
        }
    }

    use Assunto::*;
    let tem = |a: Assunto| assuntos >> a as u8 & 1 != 0;
    let script = matches!(l.tipo, Tipo::Texto | Tipo::Atalho | Tipo::Office | Tipo::OfficeAntigo);
    let escondido = tem(ComandoCifrado) || tem(Decifra) && tem(Executa) || tem(Escondido) && (tem(Executa) || tem(Baixa));
    let injeta = tem(ReservaMemoria) && tem(EscreveMemoria) && tem(CriaThread);
    let macro_sozinha = l.tipo == Tipo::OfficeAntigo && tem(MacroSozinha);
    for (achou, a) in [
        (script && escondido, Achado::ComandoEscondido),
        (tem(Baixa) && tem(Executa), Achado::BaixaEExecuta),
        (tem(ApagaCopias), Achado::ApagaCopias),
        (tem(Resgate) && tem(Pagamento), Achado::NotaDeResgate),
        (script && tem(Persiste), Achado::Persistencia),
        (l.tipo == Tipo::Programa && injeta, Achado::InjetaCodigo),
        (l.tipo == Tipo::Pdf && tem(LancaDePdf), Achado::PdfExecuta),
        (l.tipo == Tipo::Pdf && tem(ScriptDePdf), Achado::PdfComScript),
        (macro_sozinha, Achado::Macro),
        (macro_sozinha && (tem(Interpretador) || tem(Baixa)), Achado::MacroAutomatica),
        (l.tipo == Tipo::Atalho && tem(Interpretador), Achado::AtalhoPerigoso),
    ] {
        if achou {
            l.achar(a);
        }
    }
}

// As tabelas são indexadas pelo valor do `enum`.
const _: () = {
    let mut i = 0;
    while i < Achado::TODOS.len() {
        assert!(Achado::TODOS[i].0 as usize == i);
        i += 1;
    }
    let mut i = 0;
    while i < Tipo::TODOS.len() {
        assert!(Tipo::TODOS[i].0 as usize == i);
        i += 1;
    }
};
