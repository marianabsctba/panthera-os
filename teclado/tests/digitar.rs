//! Digita como uma pessoa e confere o texto.
use abi::tecla;
use teclado::*;

fn digitar(leiaute: Leiaute, bytes: &[u8]) -> String {
    let mut t = Teclado::novo(leiaute);
    bytes
        .iter()
        .flat_map(|b| t.byte(*b))
        .flatten()
        .map(|t| char::from_u32(t.codigo).unwrap_or('?'))
        .collect()
}

const SHIFT: u8 = 0x2A;
const SOLTA: u8 = 0x80;

#[test]
fn acentos_do_abnt2() {
    // p a v ^ e, com shift no acento
    let pave = [0x19, 0x1E, 0x2F, SHIFT, 0x28, SHIFT | SOLTA, 0x12];
    assert_eq!(digitar(Leiaute::Abnt2, &pave), "pavê");
    assert_eq!(digitar(Leiaute::Abnt2, &[0x31, 0x28, 0x1E, 0x18]), "não");
    assert_eq!(digitar(Leiaute::Abnt2, &[0x1E, 0x27, 0x28, 0x18]), "açõ");
    assert_eq!(digitar(Leiaute::Abnt2, &[0x1A, 0x1E, SHIFT, 0x1A, 0xAA, 0x1E]), "áà");
}

#[test]
fn acentos_do_internacional() {
    assert_eq!(digitar(Leiaute::Internacional, &[0x28, 0x2E, 0x28, 0x12]), "çé");
    assert_eq!(digitar(Leiaute::Internacional, &[0x28, 0x39]), "'");
    assert_eq!(digitar(Leiaute::Americano, &[0x28, 0x2E]), "'c");
}

#[test]
fn acento_sem_letra_que_o_aceite_nao_some() {
    assert_eq!(digitar(Leiaute::Abnt2, &[0x28, 0x20]), "~d");
    assert_eq!(digitar(Leiaute::Abnt2, &[0x28, 0x28]), "~~");
}

#[test]
fn maiusculas_e_shift() {
    assert_eq!(digitar(Leiaute::Abnt2, &[SHIFT, 0x1E, 0xAA, 0x1E]), "Aa");
    assert_eq!(digitar(Leiaute::Abnt2, &[0x3A, 0xBA, 0x27, 0x02, SHIFT, 0x1E]), "Ç1a");
}

#[test]
fn barra_por_alt_gr_e_pela_tecla_propria() {
    assert_eq!(digitar(Leiaute::Abnt2, &[0x1D, 0xE0, 0x38, 0x10, 0xE0, 0xB8, 0x9D, 0x73]), "//");
}

#[test]
fn setas_e_ctrl() {
    let mut t = Teclado::novo(Leiaute::Abnt2);
    t.byte(0xE0);
    assert_eq!(t.byte(0x4B)[0].unwrap().codigo, tecla::ESQUERDA);
    t.byte(0x1D);
    let salvar = t.byte(0x1F)[0].unwrap();
    assert!(salvar.ctrl && salvar.codigo == 's' as u32);
}

#[test]
fn bytes_quaisquer_nao_quebram() {
    let mut n = 1u32;
    let mut t = Teclado::novo(Leiaute::Abnt2);
    for _ in 0..200_000 {
        n = n.wrapping_mul(1_664_525).wrapping_add(1_013_904_223);
        for tecla in t.byte((n >> 24) as u8).into_iter().flatten() {
            assert!(char::from_u32(tecla.codigo).is_some() || tecla.codigo >= tecla::ESQUERDA);
        }
    }
}
