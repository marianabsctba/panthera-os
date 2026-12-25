//! Gravações de voz, em blocos cifrados com uma chave só delas.
//!
//! A chave e o tamanho ficam em uma gaveta. Apagar a gravação é apagar essa gaveta: o que sobra
//! no disco é ruído, sem chave no mundo que o abra. Como a chave é nova a cada gravação e um
//! bloco nunca é gravado duas vezes, o número do bloco serve de nonce.
use chacha20poly1305::aead::{AeadInPlace, KeyInit};
use chacha20poly1305::{Tag, XChaCha20Poly1305, XNonce};
use nucleo::Entropia;

use crate::{Disco, Falha, Gavetas, CAPACIDADE, GAVETAS, NONCE, SETOR, TAG};

/// Quantas gravações cabem no disco.
pub const SONS: usize = 8;
/// Bytes de som em cada bloco.
pub const BLOCO: usize = SETORES_DO_BLOCO * SETOR - TAG;
/// Maior gravação, em bytes.
pub const MAIOR_SOM: usize = BLOCOS * BLOCO;
/// Primeira gaveta usada pelas gravações.
pub const GAVETA_DOS_SONS: usize = GAVETAS - SONS;

const BLOCOS: usize = 176;
const SETORES_DO_BLOCO: usize = 32;
const INICIO: u32 = crate::SETORES_DAS_GAVETAS;
pub(crate) const FIM: u32 = INICIO + (SONS * BLOCOS * SETORES_DO_BLOCO) as u32;
const FICHA: usize = 32 + 4;

/// Uma gravação aberta. Quem a tem consegue decifrar o som.
pub struct Som {
    n: usize,
    chave: [u8; 32],
    tamanho: usize,
}

impl Som {
    /// Bytes gravados.
    pub fn tamanho(&self) -> usize {
        self.tamanho
    }

    /// Número da gravação no disco.
    pub fn numero(&self) -> usize {
        self.n
    }

    /// Diz se não cabe mais nada.
    pub fn cheio(&self) -> bool {
        !self.tamanho.is_multiple_of(BLOCO) || self.tamanho == MAIOR_SOM
    }

    fn ficha(&self) -> [u8; FICHA] {
        let mut f = [0; FICHA];
        f[..32].copy_from_slice(&self.chave);
        f[32..].copy_from_slice(&(self.tamanho as u32).to_le_bytes());
        f
    }
}

impl Drop for Som {
    fn drop(&mut self) {
        self.chave.fill(0);
        core::hint::black_box(&self.chave);
    }
}

fn gaveta(n: usize) -> Result<usize, Falha> {
    if n < SONS { Ok(GAVETA_DOS_SONS + n) } else { Err(Falha::Invalido) }
}

fn lugar(n: usize, bloco: usize) -> u32 {
    INICIO + ((n * BLOCOS + bloco) * SETORES_DO_BLOCO) as u32
}

fn nonce(bloco: usize) -> [u8; NONCE] {
    let mut nonce = [0; NONCE];
    nonce[..8].copy_from_slice(&(bloco as u64).to_le_bytes());
    nonce
}

impl<D: Disco> Gavetas<D> {
    /// Abre uma gravação. `None` se não houver nenhuma no lugar.
    pub fn abrir_som(&mut self, n: usize) -> Result<Option<Som>, Falha> {
        let mut dados = [0; CAPACIDADE];
        let lidos = self.ler(gaveta(n)?, &mut dados)?;
        let mut som = Som { n, chave: [0; 32], tamanho: 0 };
        som.chave.copy_from_slice(&dados[..32]);
        som.tamanho = u32::from_le_bytes([dados[32], dados[33], dados[34], dados[35]]) as usize;
        dados[..32].fill(0);
        core::hint::black_box(&dados);
        match lidos {
            0 => Ok(None),
            FICHA if (1..=MAIOR_SOM).contains(&som.tamanho) => Ok(Some(som)),
            _ => Err(Falha::Adulterado),
        }
    }

    /// Começa uma gravação. O lugar precisa estar vago, para nada ser perdido por engano.
    pub fn novo_som(&mut self, n: usize, entropia: &mut impl Entropia) -> Result<Som, Falha> {
        if self.abrir_som(n)?.is_some() {
            return Err(Falha::Invalido);
        }
        let mut som = Som { n, chave: [0; 32], tamanho: 0 };
        for metade in som.chave.as_chunks_mut::<16>().0 {
            *metade = entropia.sortear().ok_or(Falha::SemEntropia)?.to_le_bytes();
        }
        Ok(som)
    }

    /// Acrescenta um bloco. Só o último pode vir incompleto. Se faltar luz, vale o que já foi
    /// acrescentado.
    pub fn juntar_som(&mut self, som: &mut Som, dados: &[u8], entropia: &mut impl Entropia) -> Result<(), Falha> {
        if som.cheio() || dados.is_empty() || dados.len() > BLOCO {
            return Err(Falha::Invalido);
        }
        let bloco = som.tamanho / BLOCO;
        self.corpo.fill(0);
        self.corpo[..dados.len()].copy_from_slice(dados);
        let (claro, tag) = self.corpo.split_at_mut(BLOCO);
        let selo = XChaCha20Poly1305::new((&som.chave).into())
            .encrypt_in_place_detached(XNonce::from_slice(&nonce(bloco)), b"som", claro)
            .map_err(|_| Falha::Invalido)?;
        tag.copy_from_slice(&selo);
        for (i, setor) in self.corpo.as_chunks::<SETOR>().0.iter().enumerate() {
            self.disco.gravar(lugar(som.n, bloco) + i as u32, setor)?;
        }
        self.disco.confirmar()?;
        som.tamanho += dados.len();
        // A ficha vem depois do som: ela nunca promete um bloco que não chegou ao disco.
        self.gravar(gaveta(som.n)?, &som.ficha(), entropia)
    }

    /// Lê um bloco e devolve quantos bytes de som ele tem. Zero depois do fim.
    pub fn ler_som(&mut self, som: &Som, bloco: usize, destino: &mut [u8; BLOCO]) -> Result<usize, Falha> {
        let tamanho = som.tamanho.saturating_sub(bloco.saturating_mul(BLOCO)).min(BLOCO);
        destino.fill(0);
        if tamanho == 0 {
            return Ok(0);
        }
        for (i, setor) in self.corpo.as_chunks_mut::<SETOR>().0.iter_mut().enumerate() {
            self.disco.ler(lugar(som.n, bloco) + i as u32, setor)?;
        }
        let (dados, tag) = self.corpo.split_at_mut(BLOCO);
        XChaCha20Poly1305::new((&som.chave).into())
            .decrypt_in_place_detached(XNonce::from_slice(&nonce(bloco)), b"som", dados, Tag::from_slice(tag))
            .map_err(|_| Falha::Adulterado)?;
        destino[..tamanho].copy_from_slice(&dados[..tamanho]);
        self.corpo.fill(0);
        Ok(tamanho)
    }

    /// Apaga a chave de uma gravação, nas duas cópias. Funciona mesmo se a ficha foi adulterada.
    pub fn apagar_som(&mut self, n: usize, entropia: &mut impl Entropia) -> Result<(), Falha> {
        for copia in 0..2 {
            self.gravar_copia(gaveta(n)?, copia, copia as u64, &[], entropia)?;
        }
        self.disco.confirmar()
    }
}
