//! A assinatura segue o padrão, e qualquer mudança a invalida.
use vigia::assinatura::{conferir, PUBLICA};

fn bytes(t: &str) -> Vec<u8> {
    (0..t.len()).step_by(2).map(|i| u8::from_str_radix(&t[i..i + 2], 16).unwrap()).collect()
}

/// Do caso 1 do apêndice F do RFC 8554: chave, mensagem e assinatura, em hexadecimal.
fn oficial() -> ([u8; PUBLICA], Vec<u8>, Vec<u8>) {
    let mut l = include_str!("rfc8554.txt").lines();
    let mut proxima = || bytes(l.next().unwrap());
    let (publica, mensagem) = (proxima().try_into().unwrap(), proxima());
    (publica, mensagem, l.flat_map(bytes).collect())
}

#[test]
fn confere_o_vetor_oficial() {
    let (p, m, a) = oficial();
    assert!(conferir::<5>(&p, &m, &a));
}

#[test]
fn recusa_qualquer_alteracao() {
    let (p, m, a) = oficial();
    for i in 0..a.len() {
        let mut a = a.clone();
        a[i] ^= 1;
        assert!(!conferir::<5>(&p, &m, &a), "byte {i} da assinatura");
    }
    for i in 0..p.len() {
        let mut p = p;
        p[i] ^= 0x80;
        assert!(!conferir::<5>(&p, &m, &a), "byte {i} da chave");
    }
    let mut outra = m.clone();
    outra[9] ^= 1;
    assert!(!conferir::<5>(&p, &outra, &a) && !conferir::<5>(&p, &m[1..], &a));
    for n in 0..a.len() {
        assert!(!conferir::<5>(&p, &m, &a[..n]));
    }
    assert!(!conferir::<10>(&p, &m, &a));
}
