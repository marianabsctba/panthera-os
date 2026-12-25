//! Edição de texto e PDF.
use escritorio::pdf;
use escritorio::saida::{Frase, Saida};
use escritorio::texto::*;

fn novo(t: &str) -> Box<Texto> {
    let mut d = Box::new(Texto::novo());
    d.abrir(t);
    d
}

#[test]
fn escreve_apaga_e_desfaz() {
    let mut d = novo("");
    for l in ["p", "a", "v", "ê", " ", "b", "o", "m"] {
        assert!(d.escrever(l));
    }
    d.apagar(true);
    assert_eq!(d.texto(), "pavê bo");
    d.ir(3, false);
    d.apagar(false);
    assert_eq!(d.texto(), "pav bo");
    assert!(d.desfazer());
    assert_eq!(d.texto(), "pavê bo");
    assert!(d.desfazer());
    assert_eq!(d.texto(), "pavê bom");
    while d.desfazer() {}
    assert_eq!(d.texto(), "");
}

#[test]
fn seleciona_e_substitui() {
    let mut d = novo("um dois três");
    d.ir(3, false);
    d.ir(7, true);
    assert_eq!(d.selecao(), 3..7);
    d.escrever("2");
    assert_eq!(d.texto(), "um 2 três");
    d.tudo();
    d.apagar(true);
    assert_eq!(d.texto(), "");
    d.desfazer();
    assert_eq!(d.texto(), "um 2 três");
}

#[test]
fn titulo_liga_e_desliga() {
    let mut d = novo("a\nplano\nb");
    d.ir(4, false);
    d.alternar_titulo();
    assert_eq!((d.texto(), d.cursor()), ("a\n# plano\nb", 6));
    d.alternar_titulo();
    assert_eq!((d.texto(), d.cursor()), ("a\nplano\nb", 4));
}

#[test]
fn limite_nao_corta_letra() {
    let mut d = novo(&"é".repeat(CAPACIDADE));
    assert_eq!(d.texto().len(), CAPACIDADE);
    d.tudo();
    d.ir(CAPACIDADE, false);
    assert!(!d.escrever("x"));
    assert_eq!(d.texto().len(), CAPACIDADE);
}

/// Uma pessoa apressada: ações ao acaso contra um modelo simples.
#[test]
fn acoes_ao_acaso_seguem_o_modelo() {
    let (mut d, mut m, mut n) = (novo(""), String::new(), 7u32);
    let mut sorteio = |max: usize| {
        n = n.wrapping_mul(1_664_525).wrapping_add(1_013_904_223);
        (n >> 8) as usize % max
    };
    for _ in 0..20_000 {
        let p = m.floor_char_boundary(sorteio(m.len() + 1));
        let q = m.floor_char_boundary(sorteio(m.len() + 1).min(p + 40));
        let (a, b) = (p.min(q), p.max(q));
        d.ir(a, false);
        d.ir(b, true);
        let novo = ["ã", " ", "\n", "", "pavê ou pacomê", "€"][sorteio(6)];
        let antes = m.clone();
        assert!(d.escrever(novo));
        m.replace_range(a..b, novo);
        assert_eq!(d.texto(), m);
        if sorteio(4) == 0 && !(a == b && novo.chars().all(|c| !c.is_whitespace())) {
            assert!(d.desfazer());
            m = antes;
            assert_eq!(d.texto(), m);
        }
        if m.len() > 3000 {
            d.tudo();
            d.apagar(true);
            m.clear();
        }
    }
}

#[test]
fn quebra_entre_palavras() {
    let l = |t: &'static str| linhas(t, 5, |_, _| 1).map(|l| &t[l.inicio..l.fim]).collect::<Vec<_>>();
    assert_eq!(l("um dois tres"), ["um ", "dois ", "tres"]);
    assert_eq!(l("abcdefgh"), ["abcde", "fgh"]);
    assert_eq!(l("abcde fg"), ["abcde ", "fg"]);
    assert_eq!(l("a\n\nb\n"), ["a", "", "b", ""]);
    assert_eq!(l(""), [""]);
    // Letra mais larga que a página não prende o programa.
    assert_eq!(linhas("ab", 5, |_, _| 9).count(), 2);
}

/// Monta o PDF e põe a gravação na vaga, como o kernel faz.
fn gerar_com(t: &str, som: Option<&[u8]>) -> (Vec<u8>, usize) {
    let mut b = vec![0; 1 << 20];
    let mut s = Saida::nova(&mut b);
    let feito = pdf::exportar(t, som.map(<[u8]>::len), &mut s).unwrap();
    let n = s.len();
    b.truncate(n);
    if let (Some(vaga), Some(som)) = (feito.vaga, som) {
        b.splice(vaga..vaga, som.iter().copied());
    }
    (b, feito.paginas)
}

fn gerar(t: &str) -> (Vec<u8>, usize) {
    gerar_com(t, None)
}

fn conferir_indice(b: &[u8]) {
    let achar = |de: &[u8]| b.windows(de.len()).rposition(|j| j == de).unwrap();
    let xref: usize = std::str::from_utf8(&b[achar(b"startxref\n") + 10..]).unwrap().lines().next().unwrap().parse().unwrap();
    let tabela = std::str::from_utf8(&b[xref..]).unwrap();
    assert!(tabela.starts_with("xref\n0 "));
    let total: usize = tabela[7..].lines().next().unwrap().parse().unwrap();
    let posicoes: Vec<&str> = tabela.lines().skip(3).take_while(|l| l.ends_with("n ")).collect();
    assert_eq!(posicoes.len() + 1, total);
    for (i, l) in posicoes.iter().enumerate() {
        let p: usize = l[..10].parse().unwrap();
        assert!(b[p..].starts_with(format!("{} 0 obj", i + 1).as_bytes()), "objeto {}", i + 1);
    }
}

#[test]
fn pdf_sem_metadados_e_com_indice_certo() {
    let (b, paginas) = gerar(&format!("# Título (1)\nação \\ €\n{}", "linha\n".repeat(100)));
    assert_eq!(paginas, 3);
    let t: String = b.iter().map(|b| *b as char).collect();
    for proibido in ["/Info", "/ID", "/Author", "/Producer", "/Creat", "/Metadata", "/Title", "D:20", "Panthera"] {
        assert!(!t.contains(proibido), "{proibido}");
    }
    assert!(t.contains("(T\u{ED}tulo \\(1\\)) Tj"));
    assert!(t.contains("(a\u{E7}\u{E3}o \\\\ \u{80}) Tj"));
    conferir_indice(&b);
}

#[test]
fn pdf_leva_a_voz_inteira_e_so_ela() {
    // Um som que parece PDF não confunde o índice.
    let som: Vec<u8> = b"\nendstream\nendobj\nxref\n".iter().copied().cycle().take(3 * voz::TAXA + 500).collect();
    let (b, paginas) = gerar_com(&"linha\n".repeat(60), Some(&som));
    assert_eq!(paginas, 2);
    conferir_indice(&b);
    let t: String = b.iter().map(|b| *b as char).collect();
    let inicio = b.windows(4).position(|j| j == b"RIFF").unwrap();
    let declarado = t.split("RIFF").next().unwrap().rsplit("/Length ").next().unwrap().split('>').next().unwrap();
    assert_eq!(declarado.parse::<usize>().unwrap(), voz::CABECALHO + som.len());
    assert_eq!(b[inicio..inicio + voz::CABECALHO], voz::cabecalho_wav(som.len()));
    assert_eq!(b[inicio + voz::CABECALHO..][..som.len()], som);
    assert!(b[inicio + voz::CABECALHO + som.len()..].starts_with(b"\nendstream"));
    assert!(t.contains("Ouvir a voz  0:03"));
    for proibido in ["/Info", "/ID", "/Creat", "/ModDate", "/Params", "/Contents(", "/T(", "/M(", "Panthera"] {
        assert!(!t.contains(proibido), "{proibido}");
    }
    // Sem voz, não sobra rastro dela.
    let sem: String = gerar("oi").0.iter().map(|b| *b as char).collect();
    assert!(!sem.contains("Sound") && !sem.contains("wav"));
}

#[test]
fn pdf_aguenta_o_pior_documento() {
    assert_eq!(gerar("").1, 1);
    assert!(gerar(&"\n".repeat(CAPACIDADE)).1 < 512);
    gerar(&"(".repeat(CAPACIDADE));
    let mut pequeno = [0; 100];
    assert!(pdf::exportar("oi", None, &mut Saida::nova(&mut pequeno)).is_err());
}

#[test]
fn frase_corta_entre_letras() {
    assert_eq!(Frase::<4>::de(format_args!("aéíó")).texto(), "aé");
}
