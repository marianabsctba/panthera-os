//! Pendrive: comandos SCSI embrulhados no protocolo de blocos do USB.

/// Tamanho do pedido.
pub const PEDIDO: usize = 31;
/// Tamanho da resposta.
pub const RESPOSTA: usize = 13;

/// Comandos usados pelo sistema.
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub enum Comando {
    /// Pergunta se está pronto.
    Pronto,
    /// Pede a explicação do último erro.
    Explicar,
    /// Pergunta o tamanho.
    Capacidade,
    /// Lê setores.
    Ler(u32, u16),
    /// Grava setores.
    Gravar(u32, u16),
    /// Manda gravar de verdade o que estiver na memória do aparelho.
    Confirmar,
}

impl Comando {
    /// Bytes que acompanham o comando, e se eles entram no computador.
    pub fn dados(self) -> (u32, bool) {
        match self {
            Self::Pronto | Self::Confirmar => (0, false),
            Self::Explicar => (18, true),
            Self::Capacidade => (8, true),
            Self::Ler(_, n) => (n as u32 * 512, true),
            Self::Gravar(_, n) => (n as u32 * 512, false),
        }
    }

    /// Monta o pedido. `etiqueta` volta na resposta.
    pub fn pedido(self, etiqueta: u32) -> [u8; PEDIDO] {
        let mut p = [0; PEDIDO];
        let (tamanho, entra) = self.dados();
        p[..4].copy_from_slice(b"USBC");
        p[4..8].copy_from_slice(&etiqueta.to_le_bytes());
        p[8..12].copy_from_slice(&tamanho.to_le_bytes());
        p[12] = if entra { 0x80 } else { 0 };
        p[14] = 10;
        let c = &mut p[15..25];
        match self {
            Self::Pronto => {}
            Self::Explicar => (c[0], c[4]) = (0x03, 18),
            Self::Capacidade => c[0] = 0x25,
            Self::Confirmar => c[0] = 0x35,
            Self::Ler(setor, n) | Self::Gravar(setor, n) => {
                c[0] = if entra { 0x28 } else { 0x2A };
                c[2..6].copy_from_slice(&setor.to_be_bytes());
                c[7..9].copy_from_slice(&n.to_be_bytes());
            }
        }
        p
    }
}

/// Confere a resposta: `Some(true)` se deu certo, `Some(false)` se o aparelho recusou, e `None`
/// se a resposta não é deste pedido.
pub fn conferir(resposta: &[u8], etiqueta: u32) -> Option<bool> {
    let r = resposta.first_chunk::<RESPOSTA>()?;
    let certa = r[..4] == *b"USBS" && r[4..8] == etiqueta.to_le_bytes();
    match r[12] {
        _ if !certa => None,
        // Dados que ficaram para trás não são sucesso.
        0 => Some(r[8..12] == [0; 4]),
        1 => Some(false),
        _ => None,
    }
}

/// Quantidade de setores de 512 bytes, os únicos aceitos.
pub fn setores(capacidade: &[u8; 8]) -> Option<u32> {
    let [a, b, c, d, resto @ ..] = *capacidade;
    let ultimo = u32::from_be_bytes([a, b, c, d]);
    (u32::from_be_bytes(resto) == 512).then(|| ultimo.saturating_add(1))
}
