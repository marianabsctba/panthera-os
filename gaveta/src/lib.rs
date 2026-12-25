//! Gavetas numeradas em um disco cifrado com XChaCha20-Poly1305.
//!
//! Cada gaveta tem duas cópias. Uma gravação vai para a mais antiga, então a falta de energia
//! no meio do caminho preserva a versão anterior. O disco não guarda nome, data nem tamanho em
//! texto claro: quem o roubar vê só ruído do mesmo tamanho.
#![cfg_attr(not(test), no_std)]

use chacha20poly1305::aead::{AeadInPlace, KeyInit};
use chacha20poly1305::{Tag, XChaCha20Poly1305, XNonce};
use nucleo::Entropia;

pub mod som;

/// Tamanho de um setor do disco.
pub const SETOR: usize = 512;
/// Quantas gavetas existem.
pub const GAVETAS: usize = 64;
/// Maior conteúdo de uma gaveta, em bytes.
pub const CAPACIDADE: usize = CORPO - CABECALHO;

const SETORES_DO_CORPO: usize = 32;
const CORPO: usize = SETORES_DO_CORPO * SETOR;
/// Dentro do corpo cifrado: geração (8 bytes) e tamanho (4).
const CABECALHO: usize = 12;
const SETORES_POR_COPIA: usize = SETORES_DO_CORPO + 1;
const NONCE: usize = 24;
const TAG: usize = 16;
const MARCA: &[u8; 16] = b"PANTHERA GAVETA1";

/// Setores que o disco precisa ter.
pub const SETORES: u32 = som::FIM;
/// Fim da área das gavetas. As gravações vêm depois, em uma área que deve nascer cheia de ruído:
/// zerada, ela contaria a um ladrão quanto já foi gravado.
pub const SETORES_DAS_GAVETAS: u32 = (1 + GAVETAS * 2 * SETORES_POR_COPIA) as u32;

/// Disco endereçado por setores.
pub trait Disco {
    /// Lê um setor.
    fn ler(&mut self, setor: u32, dados: &mut [u8; SETOR]) -> Result<(), Falha>;
    /// Grava um setor.
    fn gravar(&mut self, setor: u32, dados: &[u8; SETOR]) -> Result<(), Falha>;
    /// Lê setores seguidos. O tamanho precisa ser múltiplo de [`SETOR`].
    fn ler_varios(&mut self, setor: u32, dados: &mut [u8]) -> Result<(), Falha> {
        for (i, s) in dados.as_chunks_mut::<SETOR>().0.iter_mut().enumerate() {
            self.ler(setor + i as u32, s)?;
        }
        Ok(())
    }
    /// Grava setores seguidos. O tamanho precisa ser múltiplo de [`SETOR`].
    fn gravar_varios(&mut self, setor: u32, dados: &[u8]) -> Result<(), Falha> {
        for (i, s) in dados.as_chunks::<SETOR>().0.iter().enumerate() {
            self.gravar(setor + i as u32, s)?;
        }
        Ok(())
    }
    /// Espera tudo que foi gravado chegar ao disco.
    fn confirmar(&mut self) -> Result<(), Falha>;
}

/// Por que uma operação falhou.
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub enum Falha {
    /// O disco não respondeu.
    Disco,
    /// O disco foi criado com outra chave, ou a identificação dele foi alterada.
    ChaveErrada,
    /// O conteúdo foi alterado ou corrompido.
    Adulterado,
    /// Gaveta inexistente ou conteúdo grande demais.
    Invalido,
    /// Não há aleatoriedade para cifrar com segurança.
    SemEntropia,
}

/// Disco aberto com a chave certa.
pub struct Gavetas<D> {
    disco: D,
    cifra: XChaCha20Poly1305,
    corpo: [u8; CORPO],
}

impl<D: Disco> Gavetas<D> {
    /// Abre o disco, ou o prepara se estiver vazio.
    pub fn abrir(disco: D, chave: &[u8; 32], entropia: &mut impl Entropia) -> Result<Self, Falha> {
        let mut g = Self { disco, cifra: XChaCha20Poly1305::new(chave.into()), corpo: [0; CORPO] };
        let mut setor = [0; SETOR];
        g.disco.ler(0, &mut setor)?;
        if setor.iter().all(|b| *b == 0) {
            g.preparar(entropia)?;
            return Ok(g);
        }
        let (nonce, resto) = setor.split_at_mut(NONCE);
        let (tag, resto) = resto.split_at_mut(TAG);
        let marca = &mut resto[..MARCA.len()];
        g.cifra
            .decrypt_in_place_detached(XNonce::from_slice(nonce), b"disco", marca, Tag::from_slice(tag))
            .map_err(|_| Falha::ChaveErrada)?;
        if marca == MARCA { Ok(g) } else { Err(Falha::ChaveErrada) }
    }

    /// Grava todas as gavetas vazias e só então a identificação: um disco pela metade recomeça.
    fn preparar(&mut self, entropia: &mut impl Entropia) -> Result<(), Falha> {
        for n in 0..GAVETAS {
            for copia in 0..2 {
                self.gravar_copia(n, copia, copia as u64, &[], entropia)?;
            }
        }
        self.disco.confirmar()?;
        let mut setor = ruido(entropia)?;
        let (nonce, resto) = setor.split_at_mut(NONCE);
        let (tag, resto) = resto.split_at_mut(TAG);
        let marca = &mut resto[..MARCA.len()];
        marca.copy_from_slice(MARCA);
        let t = self
            .cifra
            .encrypt_in_place_detached(XNonce::from_slice(nonce), b"disco", marca)
            .map_err(|_| Falha::Invalido)?;
        tag.copy_from_slice(&t);
        self.disco.gravar(0, &setor)?;
        self.disco.confirmar()
    }

    /// Lê uma gaveta e devolve o tamanho do conteúdo.
    pub fn ler(&mut self, n: usize, destino: &mut [u8; CAPACIDADE]) -> Result<usize, Falha> {
        let (copia, _) = self.mais_nova(n)?;
        self.abrir_copia(n, copia)?;
        let tamanho = self.tamanho()?;
        destino.fill(0);
        destino[..tamanho].copy_from_slice(&self.corpo[CABECALHO..][..tamanho]);
        self.corpo.fill(0);
        Ok(tamanho)
    }

    /// Substitui o conteúdo de uma gaveta.
    pub fn gravar(&mut self, n: usize, dados: &[u8], entropia: &mut impl Entropia) -> Result<(), Falha> {
        if dados.len() > CAPACIDADE {
            return Err(Falha::Invalido);
        }
        // Se as duas cópias estiverem ruins, regravar esconderia a adulteração.
        let (copia, geracao) = self.mais_nova(n)?;
        let nova = geracao.checked_add(1).ok_or(Falha::Invalido)?;
        self.gravar_copia(n, 1 - copia, nova, dados, entropia)?;
        self.disco.confirmar()
    }

    /// Volta à versão anterior, gravada por cima da mais nova. Se faltar luz no meio, a anterior
    /// continua inteira na outra cópia.
    pub fn restaurar(&mut self, n: usize, entropia: &mut impl Entropia) -> Result<(), Falha> {
        let (copia, geracao) = self.mais_nova(n)?;
        self.abrir_copia(n, 1 - copia)?;
        let tamanho = self.tamanho()?;
        let mut dados = [0; CAPACIDADE];
        dados.copy_from_slice(&self.corpo[CABECALHO..]);
        let nova = geracao.checked_add(1).ok_or(Falha::Invalido)?;
        self.gravar_copia(n, copia, nova, &dados[..tamanho], entropia)?;
        self.disco.confirmar()
    }

    fn mais_nova(&mut self, n: usize) -> Result<(usize, u64), Falha> {
        if n >= GAVETAS {
            return Err(Falha::Invalido);
        }
        let mut melhor = None;
        for copia in 0..2 {
            match self.abrir_copia(n, copia) {
                Ok(geracao) if melhor.is_none_or(|(_, g)| geracao > g) => {
                    melhor = Some((copia, geracao));
                }
                Ok(_) | Err(Falha::Adulterado) => {}
                Err(e) => return Err(e),
            }
        }
        self.corpo.fill(0);
        melhor.ok_or(Falha::Adulterado)
    }

    fn tamanho(&self) -> Result<usize, Falha> {
        let t = u32::from_le_bytes([self.corpo[8], self.corpo[9], self.corpo[10], self.corpo[11]]);
        usize::try_from(t).ok().filter(|t| *t <= CAPACIDADE).ok_or(Falha::Adulterado)
    }

    /// Decifra uma cópia para `corpo` e devolve a geração dela.
    fn abrir_copia(&mut self, n: usize, copia: usize) -> Result<u64, Falha> {
        let inicio = posicao(n, copia);
        let mut selo = [0; SETOR];
        self.disco.ler(inicio, &mut selo)?;
        self.disco.ler_varios(inicio + 1, &mut self.corpo)?;
        let (nonce, tag) = (XNonce::from_slice(&selo[..NONCE]), Tag::from_slice(&selo[NONCE..NONCE + TAG]));
        self.cifra
            .decrypt_in_place_detached(nonce, &lugar(n, copia), &mut self.corpo, tag)
            .map_err(|_| Falha::Adulterado)?;
        let mut geracao = [0; 8];
        geracao.copy_from_slice(&self.corpo[..8]);
        Ok(u64::from_le_bytes(geracao))
    }

    fn gravar_copia(
        &mut self,
        n: usize,
        copia: usize,
        geracao: u64,
        dados: &[u8],
        entropia: &mut impl Entropia,
    ) -> Result<(), Falha> {
        let mut selo = ruido(entropia)?;
        self.corpo.fill(0);
        self.corpo[..8].copy_from_slice(&geracao.to_le_bytes());
        self.corpo[8..CABECALHO].copy_from_slice(&(dados.len() as u32).to_le_bytes());
        self.corpo[CABECALHO..][..dados.len()].copy_from_slice(dados);
        let tag = self
            .cifra
            .encrypt_in_place_detached(XNonce::from_slice(&selo[..NONCE]), &lugar(n, copia), &mut self.corpo)
            .map_err(|_| Falha::Invalido)?;
        selo[NONCE..NONCE + TAG].copy_from_slice(&tag);

        let inicio = posicao(n, copia);
        self.disco.gravar(inicio, &selo)?;
        self.disco.gravar_varios(inicio + 1, &self.corpo)?;
        self.corpo.fill(0);
        Ok(())
    }
}

fn posicao(n: usize, copia: usize) -> u32 {
    (1 + (n * 2 + copia) * SETORES_POR_COPIA) as u32
}

/// Dado autenticado junto: uma cópia só vale no lugar onde foi gravada.
fn lugar(n: usize, copia: usize) -> [u8; 2] {
    [n as u8, copia as u8]
}

fn ruido(entropia: &mut impl Entropia) -> Result<[u8; SETOR], Falha> {
    let mut setor = [0; SETOR];
    for pedaco in setor.as_chunks_mut::<16>().0 {
        *pedaco = entropia.sortear().ok_or(Falha::SemEntropia)?.to_le_bytes();
    }
    Ok(setor)
}
