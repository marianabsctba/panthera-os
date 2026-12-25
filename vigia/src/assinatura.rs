//! Assinatura LMS (RFC 8554), que só depende do SHA-256 e resiste a computador quântico.
//!
//! Parâmetros: LMS_SHA256_M32 com LMOTS_SHA256_N32_W8. Aqui fica só a conferência; quem assina
//! é o programa `assinador`, que roda no Windows e guarda a chave.
use sha2::{Digest, Sha256};

/// Correntes de uma assinatura de uso único.
pub const CORRENTES: usize = 34;
/// Altura da árvore: a chave assina 2^10 vezes.
pub const ALTURA: usize = 10;
/// Bytes da chave pública.
pub const PUBLICA: usize = 56;
/// Bytes da assinatura.
pub const ASSINATURA: usize = tamanho(ALTURA);

const TIPO_UNICO: u32 = 4;
const COMPLEMENTO_DA_MENSAGEM: u16 = 0x8181;
const COMPLEMENTO_DA_PUBLICA: u16 = 0x8080;
const COMPLEMENTO_DA_FOLHA: u16 = 0x8282;
const COMPLEMENTO_DO_NO: u16 = 0x8383;

/// Bloco de 32 bytes.
pub type Bloco = [u8; 32];

/// Bytes da assinatura com uma árvore desta altura.
pub const fn tamanho(altura: usize) -> usize {
    4 + 4 + 32 + CORRENTES * 32 + 4 + altura * 32
}

/// Número do conjunto de parâmetros: o RFC define um por altura, de 5 em 5.
pub const fn tipo(altura: usize) -> u32 {
    4 + altura as u32 / 5
}

/// Identifica a chave e a posição em cada soma, para nenhuma servir em outro lugar.
#[derive(Clone, Copy)]
pub struct Lugar<'a> {
    /// Identificador da chave.
    pub chave: &'a [u8; 16],
    /// Folha ou nó.
    pub numero: u32,
}

impl Lugar<'_> {
    /// Soma com um complemento e várias partes.
    pub fn somar(self, complemento: u16, partes: &[&[u8]]) -> Bloco {
        let mut h = Sha256::new();
        h.update(self.chave);
        h.update(self.numero.to_be_bytes());
        h.update(complemento.to_be_bytes());
        partes.iter().for_each(|p| h.update(p));
        h.finalize().into()
    }

    /// Avança uma corrente de `de` até `ate`.
    pub fn avancar(self, corrente: usize, mut x: Bloco, de: u8, ate: u8) -> Bloco {
        for passo in de..ate {
            x = self.somar(corrente as u16, &[&[passo], &x]);
        }
        x
    }

    /// Quanto a mensagem faz cada corrente avançar. As duas últimas somam o que falta nas
    /// outras: avançar uma obriga a recuar outra, e ninguém recua.
    pub fn passos(self, sorteio: &Bloco, mensagem: &[u8]) -> [u8; CORRENTES] {
        let resumo = self.somar(COMPLEMENTO_DA_MENSAGEM, &[sorteio, mensagem]);
        let falta: u16 = resumo.iter().map(|b| 255 - *b as u16).sum();
        let mut passos = [0; CORRENTES];
        passos[..32].copy_from_slice(&resumo);
        passos[32..].copy_from_slice(&falta.to_be_bytes());
        passos
    }

    /// Folha da árvore, a partir do fim de cada corrente. `altura` é a da árvore.
    pub fn folha(self, pontas: &[Bloco; CORRENTES], altura: usize) -> Bloco {
        let publica = self.somar(COMPLEMENTO_DA_PUBLICA, &[pontas.as_flattened()]);
        Lugar { numero: (1 << altura) + self.numero, ..self }.somar(COMPLEMENTO_DA_FOLHA, &[&publica])
    }

    /// Nó da árvore, a partir dos dois filhos.
    pub fn no(self, esquerda: &Bloco, direita: &Bloco) -> Bloco {
        self.somar(COMPLEMENTO_DO_NO, &[esquerda, direita])
    }
}

/// Monta a chave pública.
pub fn publica(chave: &[u8; 16], raiz: &Bloco, altura: usize) -> [u8; PUBLICA] {
    let mut p = [0; PUBLICA];
    p[..4].copy_from_slice(&tipo(altura).to_be_bytes());
    p[4..8].copy_from_slice(&TIPO_UNICO.to_be_bytes());
    p[8..24].copy_from_slice(chave);
    p[24..].copy_from_slice(raiz);
    p
}

/// Confere uma assinatura feita com uma árvore desta altura.
pub fn conferir<const ALTURA: usize>(publica: &[u8; PUBLICA], mensagem: &[u8], assinatura: &[u8]) -> bool {
    ler::<ALTURA>(publica, mensagem, assinatura).is_some_and(|raiz| raiz == publica[24..])
}

/// Refaz a raiz da árvore a partir da assinatura.
fn ler<const ALTURA: usize>(publica: &[u8; PUBLICA], mensagem: &[u8], assinatura: &[u8]) -> Option<Bloco> {
    let numero = |b: &[u8]| Some(u32::from_be_bytes(*b.first_chunk()?));
    let chave = publica[8..].first_chunk()?;
    let certo = assinatura.len() == tamanho(ALTURA)
        && numero(publica)? == tipo(ALTURA)
        && numero(&publica[4..])? == TIPO_UNICO
        && numero(&assinatura[4..])? == TIPO_UNICO;
    let folha = numero(assinatura)?;
    if !certo || folha >> ALTURA != 0 {
        return None;
    }
    let lugar = Lugar { chave, numero: folha };
    let (blocos, _) = assinatura[8..].as_chunks::<32>();
    let mut pontas = *blocos[1..].first_chunk::<CORRENTES>()?;
    let passos = lugar.passos(&blocos[0], mensagem);
    for (i, (ponta, passo)) in pontas.iter_mut().zip(passos).enumerate() {
        *ponta = lugar.avancar(i, *ponta, passo, 255);
    }
    let resto = &assinatura[8 + 32 + CORRENTES * 32..];
    if numero(resto)? != tipo(ALTURA) {
        return None;
    }
    let mut no = (1 << ALTURA) + folha;
    let mut soma = lugar.folha(&pontas, ALTURA);
    for irmao in resto[4..].as_chunks::<32>().0 {
        let pai = Lugar { chave, numero: no / 2 };
        soma = if no % 2 == 1 { pai.no(irmao, &soma) } else { pai.no(&soma, irmao) };
        no /= 2;
    }
    Some(soma)
}
