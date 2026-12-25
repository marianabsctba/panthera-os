//! PDF só com o texto: sem autor, data, programa, título ou identificador.
use core::fmt::{self, Write};

use crate::saida::{Frase, Saida};
use crate::texto::{linhas, Linha, TITULO};

const LARGURA: usize = 595;
const ALTURA: usize = 842;
const MARGEM: usize = 64;
const CORPO: usize = 11;
const CORPO_TITULO: usize = 18;
/// Páginas possíveis em um documento de uma gaveta, só com linhas vazias.
const PAGINAS: usize = 512;
const PRIMEIRA_PAGINA: usize = 5;
/// Objetos da gravação, antes das páginas: botão, desenho dele, anexo e som.
const DO_SOM: usize = 4;
/// Faixa da primeira página com o botão de ouvir.
const FAIXA: usize = 58;
/// Nome do anexo, para o leitor que não toca o botão.
const ANEXO: &str = "voz.wav";

/// Larguras da Helvetica, de espaço a `~`, em milésimos do corpo.
#[rustfmt::skip]
const HELVETICA: [u16; 95] = [
    278,278,355,556,556,889,667,191,333,333,389,584,278,333,278,278,556,556,556,556,556,556,556,556,
    556,556,278,278,584,584,584,556,1015,667,667,722,722,667,611,778,722,278,500,667,556,833,722,778,
    667,778,722,667,611,722,667,944,667,667,611,278,278,278,469,556,333,556,556,500,556,556,278,556,
    556,222,222,500,222,833,556,556,556,556,333,500,278,556,500,722,500,500,500,334,260,334,584,
];
/// Larguras da Helvetica-Bold.
#[rustfmt::skip]
const NEGRITO: [u16; 95] = [
    278,333,474,556,556,889,722,238,333,333,389,584,278,333,278,278,556,556,556,556,556,556,556,556,
    556,556,333,333,584,584,584,611,975,722,722,722,722,667,611,778,722,278,556,722,611,833,722,778,
    667,778,722,667,611,722,667,944,667,667,611,333,278,333,584,556,333,556,611,556,611,556,333,611,
    611,278,278,556,278,889,611,611,611,611,389,556,333,611,556,778,556,556,500,389,280,389,584,
];

/// Letra sem acento, para saber a largura: na Helvetica, o acento não a muda.
fn base(c: char) -> char {
    const COM: &str = "áàâãäéèêëíìîïóòôõöúùûüçñÁÀÂÃÄÉÈÊËÍÌÎÏÓÒÔÕÖÚÙÛÜÇÑ";
    const SEM: &str = "aaaaaeeeeiiiiooooouuuucnAAAAAEEEEIIIIOOOOOUUUUCN";
    COM.chars().position(|x| x == c).and_then(|i| SEM.chars().nth(i)).unwrap_or(c)
}

fn largura(c: char, titulo: bool) -> usize {
    let (tabela, corpo) = if titulo { (&NEGRITO, CORPO_TITULO) } else { (&HELVETICA, CORPO) };
    let c = base(c);
    // Símbolo fora da tabela conta como o mais largo, para nunca passar da margem.
    let milesimos = (c as usize).checked_sub(32).and_then(|i| tabela.get(i)).copied();
    milesimos.unwrap_or(match c { 'í' | 'ì' | 'î' | 'ï' => 278, _ => 1000 }) as usize * corpo
}

/// Código da letra em WinAnsi.
fn codigo(c: char) -> u8 {
    match c {
        '€' => 0x80,
        '…' => 0x85,
        '•' => 0x95,
        '–' => 0x96,
        ' '..='~' | '\u{A0}'..='ÿ' => c as u32 as u8,
        _ => b'?',
    }
}

/// O que foi montado.
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub struct Pdf {
    /// Quantas páginas.
    pub paginas: usize,
    /// Onde entram os bytes da gravação, que este programa não tem: quem os põe é o kernel.
    pub vaga: Option<usize>,
}

/// Escreve o PDF, com lugar para uma gravação de `som` bytes. Falha se não couber no destino.
pub fn exportar(texto: &str, som: Option<usize>, saida: &mut Saida) -> Result<Pdf, fmt::Error> {
    let mut posicoes = [0u32; PRIMEIRA_PAGINA + DO_SOM + 2 * PAGINAS];
    let mut paginas = 0;
    let primeira = PRIMEIRA_PAGINA + if som.is_some() { DO_SOM } else { 0 };
    let [botao, desenho, anexo, voz] = [0, 1, 2, 3].map(|n| PRIMEIRA_PAGINA + n);
    saida.bytes(b"%PDF-1.4\n%\xE2\xE3\xCF\xD3\n")?;
    let mut objeto = |saida: &mut Saida, n: usize| {
        *posicoes.get_mut(n).ok_or(fmt::Error)? = saida.len() as u32;
        writeln!(saida, "{n} 0 obj")
    };
    objeto(saida, 1)?;
    saida.write_str("<</Type/Catalog/Pages 2 0 R")?;
    if som.is_some() {
        write!(saida, "/Names<</EmbeddedFiles<</Names[({ANEXO}){anexo} 0 R]>>>>")?;
    }
    saida.write_str(">>\nendobj\n")?;
    for (n, nome) in [(3, "Helvetica"), (4, "Helvetica-Bold")] {
        objeto(saida, n)?;
        writeln!(saida, "<</Type/Font/Subtype/Type1/BaseFont/{nome}/Encoding/WinAnsiEncoding>>\nendobj")?;
    }

    let mut todas = linhas(texto, (LARGURA - 2 * MARGEM) * 1000, largura).peekable();
    while todas.peek().is_some() {
        let n = primeira + paginas * 2;
        let com_botao = som.is_some() && paginas == 0;
        objeto(saida, n)?;
        write!(
            saida,
            "<</Type/Page/Parent 2 0 R/MediaBox[0 0 {LARGURA} {ALTURA}]\
             /Resources<</Font<</F0 3 0 R/F1 4 0 R>>>>/Contents {} 0 R",
            n + 1
        )?;
        if com_botao {
            write!(saida, "/Annots[{botao} 0 R]")?;
        }
        saida.write_str(">>\nendobj\n")?;
        objeto(saida, n + 1)?;
        saida.write_str("<</Length ")?;
        let vaga = saida.len();
        saida.write_str("0000000000>>\nstream\n")?;
        let inicio = saida.len();
        let mut y = ALTURA - MARGEM;
        if com_botao {
            let (x, base) = (MARGEM + BOTAO.0 + 12, y - BOTAO.1 + 9);
            write!(saida, "0.45 g BT /F0 8 Tf {x} {base} Td (")?;
            por_texto("Se o seu leitor não tocar, abra o anexo ", saida)?;
            writeln!(saida, "{ANEXO}.) Tj ET 0 g")?;
            y -= FAIXA;
        }
        while let Some(l) = todas.peek().copied() {
            let passo = if l.titulo { CORPO_TITULO * 3 / 2 } else { CORPO * 3 / 2 };
            if y < MARGEM + passo {
                break;
            }
            y -= passo;
            escrever_linha(texto, l, y, saida)?;
            todas.next();
        }
        let tamanho = saida.len() - inicio;
        saida.write_str("endstream\nendobj\n")?;
        let mut digitos = *b"0000000000";
        let mut resto = tamanho;
        for d in digitos.iter_mut().rev() {
            *d = b'0' + (resto % 10) as u8;
            resto /= 10;
        }
        saida.trocar(vaga, &digitos);
        paginas += 1;
    }

    objeto(saida, 2)?;
    saida.write_str("<</Type/Pages/Kids[")?;
    for p in 0..paginas {
        write!(saida, "{} 0 R ", primeira + p * 2)?;
    }
    writeln!(saida, "]/Count {paginas}>>\nendobj")?;
    let mut vaga = None;
    if let Some(bytes) = som {
        let (l, a, topo) = (BOTAO.0, BOTAO.1, ALTURA - MARGEM);
        objeto(saida, botao)?;
        writeln!(
            saida,
            "<</Type/Annot/Subtype/Sound/Rect[{MARGEM} {} {} {topo}]/F 4/Sound {voz} 0 R\
             /AP<</N {desenho} 0 R>>>>\nendobj",
            topo - a, MARGEM + l
        )?;
        objeto(saida, desenho)?;
        let s = voz::segundos(bytes);
        let mut rotulo = Frase::<200>::nova();
        // Um retângulo rosa, um triângulo de tocar e a duração.
        write!(rotulo, "0.72 0.09 0.44 rg 0 0 {l} {a} re f 1 g 12 8 m 12 20 l 22 14 l f BT /F1 11 Tf 32 10 Td (")?;
        write!(rotulo, "Ouvir a voz  {}:{:02}) Tj ET", s / 60, s % 60)?;
        let rotulo = rotulo.texto();
        writeln!(
            saida,
            "<</Type/XObject/Subtype/Form/BBox[0 0 {l} {a}]/Resources<</Font<</F1 4 0 R>>>>/Length {}>>\nstream\n{rotulo}\nendstream\nendobj",
            rotulo.len()
        )?;
        objeto(saida, anexo)?;
        writeln!(saida, "<</Type/Filespec/F({ANEXO})/UF({ANEXO})/EF<</F {voz} 0 R>>>>\nendobj")?;
        // O mesmo som serve ao botão e ao anexo. Para o botão, o cabeçalho do WAV é um estalo de
        // quatro milésimos de segundo.
        objeto(saida, voz)?;
        write!(
            saida,
            "<</Subtype/audio#2Fwav/R {}/C 1/B 8/E/muLaw/Length {}>>\nstream\n",
            voz::TAXA, voz::CABECALHO + bytes
        )?;
        saida.bytes(&voz::cabecalho_wav(bytes))?;
        vaga = Some(saida.len());
        saida.write_str("\nendstream\nendobj\n")?;
    }
    let (indice, total) = (saida.len() + som.unwrap_or(0), primeira + paginas * 2);
    write!(saida, "xref\n0 {total}\n0000000000 65535 f \n")?;
    for p in &posicoes[1..total] {
        writeln!(saida, "{p:010} 00000 n ")?;
    }
    write!(saida, "trailer\n<</Size {total}/Root 1 0 R>>\nstartxref\n{indice}\n%%EOF\n")?;
    Ok(Pdf { paginas, vaga })
}

/// Largura e altura do botão de ouvir.
const BOTAO: (usize, usize) = (150, 28);

/// Texto dentro de parênteses, com os códigos da fonte.
fn por_texto(texto: &str, saida: &mut Saida) -> fmt::Result {
    for c in texto.chars() {
        let b = codigo(c);
        if matches!(b, b'(' | b')' | b'\\') {
            saida.bytes(b"\\")?;
        }
        saida.bytes(&[b])?;
    }
    Ok(())
}

fn escrever_linha(texto: &str, l: Linha, y: usize, saida: &mut Saida) -> fmt::Result {
    let mut trecho = &texto[l.inicio..l.fim];
    let primeira = l.inicio == 0 || texto.as_bytes()[l.inicio - 1] == b'\n';
    if l.titulo && primeira {
        trecho = &trecho[TITULO.len().min(trecho.len())..];
    }
    if trecho.trim().is_empty() {
        return Ok(());
    }
    let (fonte, corpo) = if l.titulo { (1, CORPO_TITULO) } else { (0, CORPO) };
    write!(saida, "BT /F{fonte} {corpo} Tf {MARGEM} {y} Td (")?;
    por_texto(trecho, saida)?;
    saida.write_str(") Tj ET\n")
}
