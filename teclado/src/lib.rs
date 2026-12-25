//! Traduz os códigos do teclado (conjunto 1) em letras e teclas especiais, com acentos.
#![cfg_attr(not(test), no_std)]

use abi::tecla;

/// Disposição das teclas.
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub enum Leiaute {
    /// Teclado brasileiro com Ç.
    Abnt2,
    /// Teclado americano com acentos.
    Internacional,
    /// Teclado americano comum.
    Americano,
}

/// Uma tecla já traduzida: um caractere Unicode ou um código de `abi::tecla`.
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub struct Tecla {
    /// Caractere ou código especial.
    pub codigo: u32,
    /// Se Ctrl estava apertado.
    pub ctrl: bool,
    /// Se Shift estava apertado.
    pub shift: bool,
}

/// Estado do teclado entre uma tecla e outra.
pub struct Teclado {
    leiaute: Leiaute,
    estendida: bool,
    shift: [bool; 2],
    ctrl: [bool; 2],
    alt_gr: bool,
    maiusculas: bool,
    acento: Option<char>,
}

const NUMEROS: (&str, &str, &str) = ("1234567890", "!@#$%¨&*()", "!@#$%^&*()");

impl Teclado {
    /// Começa sem nenhuma tecla apertada.
    pub fn novo(leiaute: Leiaute) -> Self {
        Self {
            leiaute,
            estendida: false,
            shift: [false; 2],
            ctrl: [false; 2],
            alt_gr: false,
            maiusculas: false,
            acento: None,
        }
    }

    /// Recebe um byte do teclado. Um acento seguido de letra que não o aceita dá duas teclas.
    pub fn byte(&mut self, byte: u8) -> [Option<Tecla>; 2] {
        const NADA: [Option<Tecla>; 2] = [None; 2];
        if byte == 0xE0 {
            self.estendida = true;
            return NADA;
        }
        let estendida = core::mem::take(&mut self.estendida);
        let (codigo, apertou) = (byte & 0x7F, byte & 0x80 == 0);
        match (codigo, estendida) {
            // Shift falso que o teclado envia junto das setas.
            (0x2A | 0x36, true) => return NADA,
            (0x2A, _) => self.shift[0] = apertou,
            (0x36, _) => self.shift[1] = apertou,
            (0x1D, e) => self.ctrl[e as usize] = apertou,
            (0x38, true) => self.alt_gr = apertou,
            (0x3A, _) => self.maiusculas ^= apertou,
            _ if apertou => return self.apertou(codigo, estendida),
            _ => {}
        }
        NADA
    }

    fn apertou(&mut self, codigo: u8, estendida: bool) -> [Option<Tecla>; 2] {
        let shift = self.shift[0] || self.shift[1];
        // No Windows, AltGr chega como Ctrl + Alt.
        let ctrl = (self.ctrl[0] || self.ctrl[1]) && !self.alt_gr;
        let nova = |codigo: u32| Some(Tecla { codigo, ctrl, shift });
        if let Some(especial) = especial(codigo, estendida) {
            self.acento = None;
            return [nova(especial), None];
        }
        let Some((c, morta)) = self.letra(codigo, shift) else { return [None; 2] };
        if ctrl {
            self.acento = None;
            return [nova(c as u32), None];
        }
        match (self.acento.take(), morta) {
            (None, true) => {
                self.acento = Some(c);
                [None; 2]
            }
            (None, false) => [nova(c as u32), None],
            // Acento e espaço: o próprio acento.
            (Some(a), false) if c == ' ' => [nova(a as u32), None],
            (Some(a), _) => match compor(a, c) {
                Some(junto) => [nova(junto as u32), None],
                None => [nova(a as u32), nova(c as u32)],
            },
        }
    }

    /// Caractere da tecla e se é um acento que espera a letra.
    fn letra(&self, codigo: u8, shift: bool) -> Option<(char, bool)> {
        use Leiaute::*;
        let abnt = self.leiaute == Abnt2;
        let par = |a: char, b: char| Some((if shift { b } else { a }, false));
        let fileira = |inicio: u8, letras: &str| letras.chars().nth((codigo - inicio) as usize);
        let c = match codigo {
            0x02..=0x0B => {
                let com_shift = if abnt { NUMEROS.1 } else { NUMEROS.2 };
                let c = fileira(0x02, if shift { com_shift } else { NUMEROS.0 })?;
                return Some((c, c == '¨' || c == '^' && self.leiaute == Internacional));
            }
            0x10 if abnt && self.alt_gr => return Some(('/', false)),
            0x11 if abnt && self.alt_gr => return Some(('?', false)),
            0x10..=0x19 => fileira(0x10, "qwertyuiop")?,
            0x1E..=0x26 => fileira(0x1E, "asdfghjkl")?,
            0x2C..=0x32 => fileira(0x2C, "zxcvbnm")?,
            0x27 if abnt => 'ç',
            _ => {
                return match (codigo, self.leiaute) {
                    (0x0C, _) => par('-', '_'),
                    (0x0D, _) => par('=', '+'),
                    (0x33, _) => par(',', '<'),
                    (0x34, _) => par('.', '>'),
                    (0x39, _) => Some((' ', false)),
                    (0x1A, Abnt2) => Some((if shift { '`' } else { '´' }, true)),
                    (0x1B, Abnt2) => par('[', '{'),
                    (0x28, Abnt2) => Some((if shift { '^' } else { '~' }, true)),
                    (0x29, Abnt2) => par('\'', '"'),
                    (0x2B, Abnt2) => par(']', '}'),
                    (0x35, Abnt2) => par(';', ':'),
                    (0x73, _) => par('/', '?'),
                    (0x1A, _) => par('[', '{'),
                    (0x1B, _) => par(']', '}'),
                    (0x27, _) => par(';', ':'),
                    (0x28, Internacional) => Some((if shift { '¨' } else { '\'' }, true)),
                    (0x28, _) => par('\'', '"'),
                    (0x29, Internacional) => Some((if shift { '~' } else { '`' }, true)),
                    (0x29, _) => par('`', '~'),
                    (0x2B, _) => par('\\', '|'),
                    (0x35, _) => par('/', '?'),
                    (0x56, _) => par('\\', '|'),
                    (0x37, _) => Some(('*', false)),
                    (0x4A, _) => Some(('-', false)),
                    (0x4E, _) => Some(('+', false)),
                    (0x47..=0x49, _) => fileira(0x47, "789").map(|c| (c, false)),
                    (0x4B..=0x4D, _) => fileira(0x4B, "456").map(|c| (c, false)),
                    (0x4F..=0x52, _) => fileira(0x4F, "1230").map(|c| (c, false)),
                    (0x53, _) => Some((if abnt { ',' } else { '.' }, false)),
                    (0x7E, _) => Some(('.', false)),
                    _ => None,
                };
            }
        };
        let alta = shift ^ self.maiusculas;
        Some((if alta { c.to_uppercase().next()? } else { c }, false))
    }
}

fn especial(codigo: u8, estendida: bool) -> Option<u32> {
    Some(match (codigo, estendida) {
        (0x01, _) => tecla::ESC,
        (0x0E, _) => tecla::APAGAR,
        (0x0F, _) => tecla::TAB,
        (0x1C, _) => tecla::ENTER,
        (0x35, true) => '/' as u32,
        (0x47, true) => tecla::INICIO,
        (0x48, true) => tecla::CIMA,
        (0x49, true) => tecla::PAGINA_CIMA,
        (0x4B, true) => tecla::ESQUERDA,
        (0x4D, true) => tecla::DIREITA,
        (0x4F, true) => tecla::FIM,
        (0x50, true) => tecla::BAIXO,
        (0x51, true) => tecla::PAGINA_BAIXO,
        (0x53, true) => tecla::DELETE,
        _ => return None,
    })
}

fn compor(acento: char, letra: char) -> Option<char> {
    let (de, para) = match acento {
        '´' | '\'' => ("aeiouAEIOUcC", "áéíóúÁÉÍÓÚçÇ"),
        '`' => ("aeiouAEIOU", "àèìòùÀÈÌÒÙ"),
        '^' => ("aeiouAEIOU", "âêîôûÂÊÎÔÛ"),
        '~' => ("aonAON", "ãõñÃÕÑ"),
        '¨' => ("aeiouAEIOU", "äëïöüÄËÏÖÜ"),
        _ => return None,
    };
    para.chars().nth(de.chars().position(|c| c == letra)?)
}
