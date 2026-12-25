//! Chave de assinatura LMS: cria a árvore e assina.
use vigia::assinatura::*;

/// Quantas assinaturas a chave faz na vida.
pub const VEZES: u32 = 1 << ALTURA;
const ARVORE: usize = 2 << ALTURA;
/// Bytes da chave guardada: próxima folha, identificador e semente.
pub const GUARDADA: usize = 4 + 16 + 32;

/// Chave secreta. Cada folha só pode assinar uma vez: usar a mesma em dois textos permitiria
/// forjar um terceiro.
pub struct Chave {
    pub proxima: u32,
    id: [u8; 16],
    semente: Bloco,
}

impl Chave {
    pub fn nova(sorteio: [u8; 32], outro: [u8; 32]) -> Self {
        let mut id = [0; 16];
        id.copy_from_slice(&outro[..16]);
        Self { proxima: 0, id, semente: sorteio }
    }

    pub fn em_bytes(&self) -> [u8; GUARDADA] {
        let mut b = [0; GUARDADA];
        b[..4].copy_from_slice(&self.proxima.to_be_bytes());
        b[4..20].copy_from_slice(&self.id);
        b[20..].copy_from_slice(&self.semente);
        b
    }

    pub fn de_bytes(b: &[u8; GUARDADA]) -> Self {
        let (mut proxima, mut id, mut semente) = ([0; 4], [0; 16], [0; 32]);
        proxima.copy_from_slice(&b[..4]);
        id.copy_from_slice(&b[4..20]);
        semente.copy_from_slice(&b[20..]);
        Self { proxima: u32::from_be_bytes(proxima), id, semente }
    }

    fn lugar(&self, numero: u32) -> Lugar<'_> {
        Lugar { chave: &self.id, numero }
    }

    /// Começo de cada corrente de uma folha.
    fn segredo(&self, folha: u32, corrente: usize) -> Bloco {
        self.lugar(folha).somar(corrente as u16, &[&[0xFF], &self.semente])
    }

    /// Todos os nós, com a raiz na posição 1 e as folhas no fim.
    fn arvore(&self) -> Vec<Bloco> {
        let mut nos = vec![[0; 32]; ARVORE];
        for folha in 0..VEZES {
            let pontas = std::array::from_fn(|i| self.lugar(folha).avancar(i, self.segredo(folha, i), 0, 255));
            nos[(VEZES + folha) as usize] = self.lugar(folha).folha(&pontas, ALTURA);
        }
        for n in (1..VEZES as usize).rev() {
            nos[n] = self.lugar(n as u32).no(&nos[2 * n], &nos[2 * n + 1]);
        }
        nos
    }

    pub fn publica(&self) -> [u8; PUBLICA] {
        publica(&self.id, &self.arvore()[1], ALTURA)
    }

    /// Assina com uma folha. Quem chama já precisa ter gravado que ela foi usada.
    pub fn assinar(&self, folha: u32, sorteio: &Bloco, mensagem: &[u8]) -> Vec<u8> {
        assert!(folha < self.proxima && folha < VEZES);
        let lugar = self.lugar(folha);
        let unica = &publica(&self.id, &[0; 32], ALTURA)[4..8];
        let mut a = [&folha.to_be_bytes()[..], unica, sorteio].concat();
        for (i, passo) in lugar.passos(sorteio, mensagem).into_iter().enumerate() {
            a.extend(lugar.avancar(i, self.segredo(folha, i), 0, passo));
        }
        a.extend(tipo(ALTURA).to_be_bytes());
        let (nos, mut n) = (self.arvore(), (VEZES + folha) as usize);
        while n > 1 {
            a.extend(nos[n ^ 1]);
            n /= 2;
        }
        a
    }
}
