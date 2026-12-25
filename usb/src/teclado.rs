//! Teclado no protocolo de boot: oito bytes com as teclas apertadas. Vira o mesmo código de um
//! teclado antigo, para o resto do sistema não precisar saber a diferença.

/// Código antigo de cada tecla USB, de 0x04 em diante. O bit 7 marca as teclas estendidas.
const CODIGOS: [u8; 0x65 - 0x04] = {
    let e = 0x80;
    [
        0x1E, 0x30, 0x2E, 0x20, 0x12, 0x21, 0x22, 0x23, 0x17, 0x24, 0x25, 0x26, 0x32, // A a M
        0x31, 0x18, 0x19, 0x10, 0x13, 0x1F, 0x14, 0x16, 0x2F, 0x11, 0x2D, 0x15, 0x2C, // N a Z
        0x02, 0x03, 0x04, 0x05, 0x06, 0x07, 0x08, 0x09, 0x0A, 0x0B, // 1 a 0
        0x1C, 0x01, 0x0E, 0x0F, 0x39, 0x0C, 0x0D, 0x1A, 0x1B, 0x2B, 0x2B, 0x27, 0x28, 0x29, 0x33, 0x34, 0x35, 0x3A,
        0x3B, 0x3C, 0x3D, 0x3E, 0x3F, 0x40, 0x41, 0x42, 0x43, 0x44, 0x57, 0x58, // F1 a F12
        0, 0, 0, // PrintScreen, ScrollLock e Pause
        0x52 | e, 0x47 | e, 0x49 | e, 0x53 | e, 0x4F | e, 0x51 | e, 0x4D | e, 0x4B | e, 0x50 | e, 0x48 | e,
        0, 0x35 | e, 0x37, 0x4A, 0x4E, 0x1C | e, // NumLock, / * - + Enter
        0x4F, 0x50, 0x51, 0x4B, 0x4C, 0x4D, 0x47, 0x48, 0x49, 0x52, 0x53, 0x56,
    ]
};
/// Teclas que só existem nos teclados brasileiros: `/ ?` e o ponto do teclado numérico.
const BRASILEIRAS: [(u8, u8); 2] = [(0x87, 0x73), (0x85, 0x7E)];
/// Ctrl, Shift, Alt e Windows, dos dois lados.
const MODIFICADORES: [u8; 8] = [0x1D, 0x2A, 0x38, 0, 0x1D | 0x80, 0x36, 0x38 | 0x80, 0];

/// Pulsos de 5 ms até uma tecla presa começar a se repetir.
const ESPERA: u32 = 90;
/// Pulsos entre uma repetição e outra.
const REPETE: u32 = 7;

/// O que estava apertado no último relato.
#[derive(Clone, Copy, Default)]
pub struct Teclado {
    antes: [u8; 8],
    /// Última tecla apertada, com quantos pulsos faltam para ela se repetir.
    presa: Option<(u8, u32)>,
}

fn codigo(tecla: u8) -> u8 {
    let comum = tecla.checked_sub(4).and_then(|i| CODIGOS.get(i as usize)).copied();
    let brasileira = BRASILEIRAS.iter().find(|(t, _)| *t == tecla).map(|(_, c)| *c);
    comum.or(brasileira).unwrap_or(0)
}

fn mandar(codigo: u8, apertou: bool, por: &mut impl FnMut(u8)) {
    if codigo == 0 {
        return;
    }
    if codigo & 0x80 != 0 {
        por(0xE0);
    }
    por(codigo & 0x7F | if apertou { 0 } else { 0x80 });
}

impl Teclado {
    /// Recebe um relato e entrega os bytes de um teclado antigo.
    pub fn relato(&mut self, dados: &[u8], mut por: impl FnMut(u8)) {
        let Some(agora) = dados.first_chunk::<8>() else { return };
        // De 1 a 3 são avisos de erro, como teclas demais ao mesmo tempo.
        if agora[2..].iter().any(|t| (1..4).contains(t)) {
            return;
        }
        for (i, c) in MODIFICADORES.iter().enumerate() {
            let (era, e) = (self.antes[0] >> i & 1, agora[0] >> i & 1);
            if era != e {
                mandar(*c, e == 1, &mut por);
            }
        }
        for t in self.antes[2..].iter().filter(|t| !agora[2..].contains(t)) {
            mandar(codigo(*t), false, &mut por);
            self.presa = self.presa.filter(|(p, _)| p != t);
        }
        for t in agora[2..].iter().filter(|t| **t != 0 && !self.antes[2..].contains(t)) {
            mandar(codigo(*t), true, &mut por);
            self.presa = Some((*t, ESPERA));
        }
        self.antes = *agora;
    }

    /// Conta o tempo de uma tecla presa. O teclado USB não repete sozinho.
    pub fn pulso(&mut self, mut por: impl FnMut(u8)) {
        if let Some((tecla, falta)) = self.presa.as_mut() {
            *falta -= 1;
            if *falta == 0 {
                *falta = REPETE;
                mandar(codigo(*tecla), true, &mut por);
            }
        }
    }

    /// Solta tudo. Usado quando o teclado é arrancado.
    pub fn soltar(&mut self, por: impl FnMut(u8)) {
        self.relato(&[0; 8], por);
        self.presa = None;
    }
}
