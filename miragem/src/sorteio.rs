use abi::MENSAGEM;

/// Gerador para o conteúdo de mentira. Não serve para nada que precise ser secreto.
pub(crate) struct Sorteio(u64);

impl Sorteio {
    pub fn novo(semente: u64) -> Self {
        Self(semente)
    }

    pub fn numero(&mut self) -> u64 {
        self.0 = self.0.wrapping_add(0x9E37_79B9_7F4A_7C15);
        let mut z = self.0;
        z = (z ^ (z >> 30)).wrapping_mul(0xBF58_476D_1CE4_E5B9);
        z = (z ^ (z >> 27)).wrapping_mul(0x94D0_49BB_1331_11EB);
        z ^ (z >> 31)
    }

    /// Seis letras e números fáceis de ler, sem 0, O, 1 nem I.
    pub fn letras(&mut self) -> [u8; 6] {
        const ALFABETO: &[u8; 32] = b"ABCDEFGHJKLMNPQRSTUVWXYZ23456789";
        let n = self.numero();
        core::array::from_fn(|i| ALFABETO[(n >> (5 * i)) as usize & 31])
    }
}

/// Texto do tamanho de uma mensagem; o excesso é cortado.
pub(crate) struct Texto {
    dados: [u8; MENSAGEM],
    tamanho: usize,
}

impl Texto {
    pub fn novo() -> Self {
        Self { dados: [0; MENSAGEM], tamanho: 0 }
    }

    pub fn por(&mut self, texto: &str) {
        self.por_bytes(texto.as_bytes());
    }

    pub fn por_bytes(&mut self, bytes: &[u8]) {
        let n = bytes.len().min(MENSAGEM - self.tamanho);
        self.dados[self.tamanho..self.tamanho + n].copy_from_slice(&bytes[..n]);
        self.tamanho += n;
    }

    pub fn por_numero(&mut self, n: u64) {
        if n >= 10 {
            self.por_numero(n / 10);
        }
        self.por_bytes(&[b'0' + (n % 10) as u8]);
    }

    pub fn partes(self) -> ([u8; MENSAGEM], usize) {
        (self.dados, self.tamanho)
    }
}
