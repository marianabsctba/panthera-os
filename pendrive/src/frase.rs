//! A frase que abre os dados: quatro palavras inventadas, sorteadas pelo sistema.
//!
//! Ninguém escolhe a própria frase: as escolhidas são fáceis de adivinhar. São 72 bits de sorteio,
//! e só letras que ficam no mesmo lugar em teclados brasileiros e americanos.
use nucleo::Entropia;

const CONSOANTES: &[u8; 16] = b"bcdfgjlmnprstvxz";
const VOGAIS: &[u8; 4] = b"aeio";
/// Letras da frase, sem os espaços.
pub const LETRAS: usize = 24;
/// Letras de cada palavra.
pub const PALAVRA: usize = 6;

/// Frase completa, em letras minúsculas.
#[derive(Clone, PartialEq, Eq)]
pub struct Frase([u8; LETRAS]);

impl Frase {
    /// Sorteia uma frase nova.
    pub fn sortear(entropia: &mut impl Entropia) -> Option<Self> {
        let mut sorte = entropia.sortear()?;
        let mut letras = [0; LETRAS];
        for silaba in letras.as_chunks_mut::<2>().0 {
            *silaba = [CONSOANTES[(sorte & 15) as usize], VOGAIS[(sorte >> 4 & 3) as usize]];
            sorte >>= 6;
        }
        Some(Self(letras))
    }

    /// As quatro palavras.
    pub fn palavras(&self) -> impl Iterator<Item = &str> {
        self.0.as_chunks::<PALAVRA>().0.iter().map(|p| core::str::from_utf8(p).unwrap_or(""))
    }

    pub(crate) fn bytes(&self) -> &[u8; LETRAS] {
        &self.0
    }

    /// Apaga as letras da memória.
    pub fn apagar(&mut self) {
        self.0.fill(0);
        core::hint::black_box(&self.0);
    }
}

/// Uma frase sendo digitada. Espaços e maiúsculas não fazem diferença.
#[derive(Default)]
pub struct Digitada {
    letras: [u8; LETRAS],
    quantas: usize,
}

impl Digitada {
    /// Acrescenta uma letra. O que não for letra é ignorado.
    pub fn por(&mut self, c: char) {
        let c = c.to_ascii_lowercase();
        if c.is_ascii_lowercase() && self.quantas < LETRAS {
            self.letras[self.quantas] = c as u8;
            self.quantas += 1;
        }
    }

    /// Tira a última letra.
    pub fn voltar(&mut self) {
        self.quantas = self.quantas.saturating_sub(1);
        self.letras[self.quantas] = 0;
    }

    /// Recomeça do zero.
    pub fn limpar(&mut self) {
        self.letras.fill(0);
        core::hint::black_box(&self.letras);
        self.quantas = 0;
    }

    /// Letras digitadas até agora.
    pub fn letras(&self) -> &str {
        core::str::from_utf8(&self.letras[..self.quantas]).unwrap_or("")
    }

    /// A frase, se já estiver completa.
    pub fn pronta(&self) -> Option<Frase> {
        (self.quantas == LETRAS).then_some(Frase(self.letras))
    }
}
