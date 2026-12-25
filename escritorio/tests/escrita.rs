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

fn gerar(t: &str) -> (Vec<u8>, usize) {
    let mut b = vec![0; 1 << 20];
    let mut s = Saida::nova(&mut b);
    let paginas = pdf::exportar(t, &mut s).unwrap();
    let n = s.len();
    b.truncate(n);
    (b, paginas)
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
    let xref: usize = t.rsplit("startxref\n").next().unwrap().lines().next().unwrap().parse().unwrap();
    assert!(t[t.char_indices().nth(xref).unwrap().0..].starts_with("xref"));
    let tabela: Vec<&str> = t[t.char_indices().nth(xref).unwrap().0..].lines().skip(3).collect();
    for (i, l) in tabela.iter().take_while(|l| l.ends_with("n ")).enumerate() {
        let p: usize = l[..10].parse().unwrap();
        assert!(b[p..].starts_with(format!("{} 0 obj", i + 1).as_bytes()), "objeto {}", i + 1);
    }
}

#[test]
fn pdf_aguenta_o_pior_documento() {
    assert_eq!(gerar("").1, 1);
    assert!(gerar(&"\n".repeat(CAPACIDADE)).1 < 512);
    gerar(&"(".repeat(CAPACIDADE));
    let mut pequeno = [0; 100];
    assert!(pdf::exportar("oi", &mut Saida::nova(&mut pequeno)).is_err());
}

#[test]
fn frase_corta_entre_letras() {
    assert_eq!(Frase::<4>::de(format_args!("aéíó")).texto(), "aé");
}
