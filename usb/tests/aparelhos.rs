//! Aparelhos honestos precisam funcionar, e os mentirosos não podem derrubar nada.
use usb::armazenamento::{conferir, setores, Comando};
use usb::descritor::interfaces;
use usb::mouse::{Mapa, Movimento};
use usb::teclado::Teclado;

const MOUSE_COMUM: &[u8] = &[
    5, 1, 9, 2, 0xA1, 1, 9, 1, 0xA1, 0, 5, 9, 0x19, 1, 0x29, 3, 0x15, 0, 0x25, 1, 0x95, 3, 0x75, 1, 0x81, 2, 0x95, 1, 0x75, 5, 0x81, 1,
    5, 1, 9, 0x30, 9, 0x31, 9, 0x38, 0x15, 0x81, 0x25, 0x7F, 0x75, 8, 0x95, 3, 0x81, 6, 0xC0, 0xC0,
];
/// Mouse de jogo: número de relato, 16 botões e eixos de 12 bits.
const MOUSE_DE_12_BITS: &[u8] = &[
    5, 1, 9, 2, 0xA1, 1, 0x85, 2, 9, 1, 0xA1, 0, 5, 9, 0x19, 1, 0x29, 16, 0x15, 0, 0x25, 1, 0x95, 16, 0x75, 1, 0x81, 2, 5, 1, 0x16, 1, 0xF8,
    0x26, 0xFF, 7, 0x75, 12, 0x95, 2, 9, 0x30, 9, 0x31, 0x81, 6, 0x15, 0x81, 0x25, 0x7F, 0x75, 8, 0x95, 1, 9, 0x38, 0x81, 6, 0xC0, 0xC0,
];
const MESA_VIRTUAL: &[u8] = &[
    5, 1, 9, 2, 0xA1, 1, 9, 1, 0xA1, 0, 5, 9, 0x19, 1, 0x29, 3, 0x15, 0, 0x25, 1, 0x95, 3, 0x75, 1, 0x81, 2, 0x95, 1, 0x75, 5, 0x81, 1,
    5, 1, 9, 0x30, 9, 0x31, 0x15, 0, 0x26, 0xFF, 0x7F, 0x75, 16, 0x95, 2, 0x81, 2, 9, 0x38, 0x15, 0x81, 0x25, 0x7F, 0x75, 8, 0x95, 1, 0x81, 6, 0xC0, 0xC0,
];
const CONFIGURACAO: &[u8] = &[
    9, 2, 0, 0, 3, 1, 0, 0xA0, 50, 9, 4, 0, 0, 1, 3, 1, 1, 0, 9, 0x21, 0x11, 1, 0, 1, 0x22, 63, 0, 7, 5, 0x81, 3, 8, 0, 10, //
    9, 4, 1, 0, 1, 3, 0, 2, 0, 9, 0x21, 0x11, 1, 0, 1, 0x22, 0x2C, 1, 7, 5, 0x82, 3, 8, 0, 4, //
    9, 4, 2, 0, 2, 8, 6, 0x50, 0, 7, 5, 0x83, 2, 0, 2, 0, 6, 0x30, 0, 0, 0, 0, 7, 5, 4, 2, 0, 2, 0,
];

fn sorte(n: &mut u64) -> u64 {
    *n ^= *n << 13;
    *n ^= *n >> 7;
    *n ^= *n << 17;
    *n
}

fn teclar(t: &mut Teclado, relato: [u8; 8]) -> Vec<u8> {
    let mut v = Vec::new();
    t.relato(&relato, |b| v.push(b));
    v
}

#[test]
fn entende_um_aparelho_com_teclado_mouse_e_pendrive() {
    let [Some(t), Some(m), Some(p), None, ..] = interfaces(CONFIGURACAO) else { panic!() };
    assert_eq!((t.numero, t.tipo, t.relato), (0, (3, 1, 1), 63));
    assert_eq!((m.numero, m.relato, m.entrada.unwrap().numero), (1, 300, 2));
    let (e, s) = (p.entrada.unwrap(), p.saida.unwrap());
    assert_eq!((e.numero, e.entra, e.interrupcao, e.pacote), (3, true, false, 512));
    assert_eq!((s.numero, s.entra), (4, false));
}

#[test]
fn letras_saem_como_em_um_teclado_antigo() {
    use teclado_antigo::*;
    let mut t = Teclado::default();
    // Shift + A, solta A, solta Shift.
    assert_eq!(teclar(&mut t, [2, 0, 4, 0, 0, 0, 0, 0]), [SHIFT, A]);
    assert_eq!(teclar(&mut t, [2, 0, 0, 0, 0, 0, 0, 0]), [A | 0x80]);
    assert_eq!(teclar(&mut t, [0; 8]), [SHIFT | 0x80]);
    // Seta para cima é estendida; `/ ?` do ABNT2 e Enter não.
    assert_eq!(teclar(&mut t, [0, 0, 0x52, 0, 0, 0, 0, 0]), [0xE0, 0x48]);
    assert_eq!(teclar(&mut t, [0, 0, 0x87, 0x28, 0, 0, 0, 0]), [0xE0, 0xC8, 0x73, 0x1C]);
    // Teclas demais: ignora em vez de soltar tudo.
    assert_eq!(teclar(&mut t, [0, 0, 1, 1, 1, 1, 1, 1]), []);
}

mod teclado_antigo {
    pub const A: u8 = 0x1E;
    pub const SHIFT: u8 = 0x2A;
}

#[test]
fn tecla_presa_repete_e_solta_para() {
    let mut t = Teclado::default();
    teclar(&mut t, [0, 0, 4, 0, 0, 0, 0, 0]);
    let mut n = 0;
    (0..200).for_each(|_| t.pulso(|_| n += 1));
    assert!((10..20).contains(&n), "{n}");
    let mut v = Vec::new();
    t.soltar(|b| v.push(b));
    (0..200).for_each(|_| t.pulso(|b| v.push(b)));
    assert_eq!(v, [0x9E]);
}

#[test]
fn mouse_comum_de_12_bits_e_de_maquina_virtual() {
    let m = Mapa::ler(MOUSE_COMUM).unwrap();
    let certo = Movimento { x: -3, y: 5, absoluto: false, roda: -1, apertado: true };
    assert_eq!(m.relato(&[1, 0xFD, 5, 0xFF]), Some(certo));
    // Alguns mouses não mandam a roda no protocolo antigo.
    assert_eq!(m.relato(&[1, 0xFD, 5]), Some(Movimento { roda: 0, ..certo }));
    assert_eq!(m.relato(&[1, 0xFD]), None);

    let m = Mapa::ler(MOUSE_DE_12_BITS).unwrap();
    // x = -2 (0xFFE), y = 100 (0x064).
    assert_eq!(m.relato(&[2, 1, 0, 0xFE, 0x4F, 0x06, 1]), Some(Movimento { x: -2, y: 100, absoluto: false, roda: 1, apertado: true }));
    assert_eq!(m.relato(&[3, 1, 0, 0xFE, 0x4F, 0x06, 1]), None);

    let m = Mapa::ler(MESA_VIRTUAL).unwrap();
    let r = m.relato(&[0, 0xFF, 0x7F, 0, 0x40, 0]).unwrap();
    assert!(r.absoluto && r.x == 65535 && (32760..32780).contains(&r.y));
}

#[test]
fn teclado_nao_e_mouse() {
    let ficha = [5, 1, 9, 6, 0xA1, 1, 5, 7, 0x19, 0xE0, 0x29, 0xE7, 0x15, 0, 0x25, 1, 0x75, 1, 0x95, 8, 0x81, 2, 0xC0];
    assert_eq!(Mapa::ler(&ficha), None);
}

#[test]
fn fichas_mentirosas_nao_derrubam() {
    let mut n = 0x9E37_79B9;
    for volta in 0..200_000 {
        let base = [MOUSE_COMUM, MOUSE_DE_12_BITS, MESA_VIRTUAL, CONFIGURACAO][volta % 4];
        let mut f = base.to_vec();
        for _ in 0..1 + sorte(&mut n) % 6 {
            let i = sorte(&mut n) as usize % f.len();
            f[i] = sorte(&mut n) as u8;
        }
        f.truncate(sorte(&mut n) as usize % (f.len() + 1));
        interfaces(&f);
        let relato: Vec<u8> = (0..sorte(&mut n) % 12).map(|_| sorte(&mut n) as u8).collect();
        if let Some(m) = Mapa::ler(&f) {
            m.relato(&relato);
        }
        let mut t = Teclado::default();
        t.relato(&relato, |_| {});
    }
}

#[test]
fn pedido_e_resposta_do_pendrive() {
    let p = Comando::Gravar(0x0102_0304, 8).pedido(7);
    assert_eq!(p[..15], [b'U', b'S', b'B', b'C', 7, 0, 0, 0, 0, 16, 0, 0, 0, 0, 10]);
    assert_eq!(p[15..25], [0x2A, 0, 1, 2, 3, 4, 0, 0, 8, 0]);
    let mut r = *b"USBS\x07\0\0\0\0\0\0\0\0";
    assert_eq!(conferir(&r, 7), Some(true));
    assert_eq!(conferir(&r, 8), None);
    assert_eq!(conferir(&r[..12], 7), None);
    r[8] = 1;
    assert_eq!(conferir(&r, 7), Some(false));
    (r[8], r[12]) = (0, 1);
    assert_eq!(conferir(&r, 7), Some(false));
    assert_eq!(setores(&[0, 0, 0, 9, 0, 0, 2, 0]), Some(10));
    assert_eq!(setores(&[0, 0, 0, 9, 0, 0, 16, 0]), None);
}
