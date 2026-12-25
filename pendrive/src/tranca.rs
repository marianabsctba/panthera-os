//! Guarda a chave do disco, fechada com a frase.
//!
//! A chave do disco é sorteada e nunca muda. A frase só abre a tranca, então trocar de frase, ou
//! acrescentar uma chave física, não exige cifrar tudo de novo.
use chacha20poly1305::aead::{AeadInPlace, KeyInit};
use chacha20poly1305::{Tag, XChaCha20Poly1305, XNonce};
use gaveta::{Disco, Falha, SETOR};
use hmac::Hmac;
use nucleo::Entropia;
use sha2::Sha256;

use crate::frase::Frase;
use crate::GAVETAS;

const MARCA: &[u8; 16] = b"PANTHERA TRANCA1";
/// Onde ficam as duas cópias, dentro da parte dos dados.
const COPIAS: [u32; 2] = [8, 16];
/// Voltas da conta que transforma a frase em chave. Encarece cada tentativa de adivinhar.
const VOLTAS: u32 = 200_000;
const VOLTAS_DEMAIS: u32 = 20_000_000;

// Posições no setor.
const LEIAUTE: usize = 16;
const CONTAS: usize = 20;
const SAL: usize = 24;
const NONCE: usize = 56;
const ABERTO: usize = 80;
const TAG: usize = 80;
const CHAVE: usize = 96;
const FIM: usize = 128;

/// Setor que identifica um pendrive do Panthera OS.
pub fn ficha() -> [u8; SETOR] {
    let mut s = [0; SETOR];
    let texto = b"PANTHERA OS\nPowered by Mariana BS\nEsta parte guarda dados cifrados.\n";
    s[..texto.len()].copy_from_slice(texto);
    s[SETOR - 1] = 1;
    s
}

/// Como está a tranca de um pendrive nosso.
#[allow(clippy::large_enum_variant, reason = "existe um só, por pouco tempo, e o kernel não aloca memória")]
pub enum Estado {
    /// Nunca foi usado.
    Novo,
    /// Tem dono, e só a frase abre.
    Fechado(Tranca),
    /// Estragado ou alterado. Criar outra tranca perderia os dados que ainda possam existir.
    Estragado,
}

/// Uma tranca lida do disco.
pub struct Tranca {
    copias: [[u8; SETOR]; 2],
}

fn fechar(frase: &Frase, sal: &[u8], voltas: u32) -> XChaCha20Poly1305 {
    let mut chave = [0; 32];
    // Só falha com chave de tamanho impossível, o que o HMAC não tem.
    let _ = pbkdf2::pbkdf2::<Hmac<Sha256>>(frase.bytes(), sal, voltas, &mut chave);
    let cifra = XChaCha20Poly1305::new(&chave.into());
    chave.fill(0);
    core::hint::black_box(&chave);
    cifra
}

/// Vê se o pendrive já tem dono. `disco` começa na parte dos dados.
pub fn olhar(disco: &mut impl Disco) -> Result<Estado, Falha> {
    let mut copias = [[0; SETOR]; 2];
    for (copia, onde) in copias.iter_mut().zip(COPIAS) {
        disco.ler(onde, copia)?;
    }
    if copias.iter().any(|c| c[..MARCA.len()] == *MARCA) {
        return Ok(Estado::Fechado(Tranca { copias }));
    }
    let mut gavetas = [0; SETOR];
    disco.ler(GAVETAS, &mut gavetas)?;
    let vazio = copias.iter().chain([&gavetas]).all(|s| s.iter().all(|b| *b == 0));
    Ok(if vazio { Estado::Novo } else { Estado::Estragado })
}

/// Cria a tranca e devolve a chave do disco. `leiaute` é guardado junto.
pub fn criar(disco: &mut impl Disco, frase: &Frase, leiaute: u8, entropia: &mut impl Entropia) -> Result<[u8; 32], Falha> {
    let mut sorteio = [0; 96];
    for p in sorteio.as_chunks_mut::<16>().0 {
        *p = entropia.sortear().ok_or(Falha::SemEntropia)?.to_le_bytes();
    }
    let mut chave = [0; 32];
    chave.copy_from_slice(&sorteio[..32]);
    let mut s = [0; SETOR];
    s[..MARCA.len()].copy_from_slice(MARCA);
    s[LEIAUTE] = leiaute;
    s[CONTAS..SAL].copy_from_slice(&VOLTAS.to_le_bytes());
    s[SAL..ABERTO].copy_from_slice(&sorteio[32..][..ABERTO - SAL]);
    s[CHAVE..FIM].copy_from_slice(&chave);
    let cifra = fechar(frase, &sorteio[32..64], VOLTAS);
    let (aberto, resto) = s.split_at_mut(ABERTO);
    let tag = cifra
        .encrypt_in_place_detached(XNonce::from_slice(&aberto[NONCE..]), aberto, &mut resto[CHAVE - ABERTO..FIM - ABERTO])
        .map_err(|_| Falha::Invalido)?;
    s[TAG..CHAVE].copy_from_slice(&tag);
    for onde in COPIAS {
        disco.gravar(onde, &s)?;
        disco.confirmar()?;
    }
    sorteio.fill(0);
    core::hint::black_box(&sorteio);
    Ok(chave)
}

impl Tranca {
    /// Leiaute do teclado, para poder digitar a frase. Não é segredo.
    pub fn leiaute(&self) -> u8 {
        let boa = self.copias.iter().find(|c| c[..MARCA.len()] == *MARCA);
        boa.map_or(0, |c| c[LEIAUTE])
    }

    /// Tenta a frase. `None` se ela não abrir nenhuma das cópias.
    pub fn abrir(&self, frase: &Frase) -> Option<[u8; 32]> {
        let igual = self.copias[0] == self.copias[1];
        self.copias.iter().take(if igual { 1 } else { 2 }).find_map(|c| {
            let voltas = u32::from_le_bytes([c[CONTAS], c[CONTAS + 1], c[CONTAS + 2], c[CONTAS + 3]]);
            if c[..MARCA.len()] != *MARCA || !(VOLTAS..=VOLTAS_DEMAIS).contains(&voltas) {
                return None;
            }
            let mut chave = [0; 32];
            chave.copy_from_slice(&c[CHAVE..FIM]);
            fechar(frase, &c[SAL..NONCE], voltas)
                .decrypt_in_place_detached(XNonce::from_slice(&c[NONCE..ABERTO]), &c[..ABERTO], &mut chave, Tag::from_slice(&c[TAG..CHAVE]))
                .ok()?;
            Some(chave)
        })
    }
}
