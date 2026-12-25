use core::sync::atomic::{compiler_fence, Ordering};

use crate::{Erro, Objeto, Processo};

/// Tamanho máximo de um segredo guardado, em bytes.
pub const TAMANHO_SEGREDO: usize = 64;

/// Fonte de números aleatórios criptograficamente segura, fornecida pelo kernel.
pub trait Entropia {
    /// Devolve 128 bits imprevisíveis, ou `None` se a fonte falhar.
    fn sortear(&mut self) -> Option<u128>;
}

/// Substituto aleatório de um segredo. Não deriva dele, então não há o que decifrar.
#[derive(Clone, Copy, PartialEq, Eq)]
pub struct Token(u128);

impl Token {
    /// Reconstrói um token recebido de um processo.
    pub const fn de_bits(bits: u128) -> Self {
        Self(bits)
    }

    /// Valor bruto, para entregar ao processo dono.
    pub const fn bits(self) -> u128 {
        self.0
    }
}

struct Registro {
    token: Token,
    dono: Processo,
    destino: Objeto,
    usos: u16,
    expira_em: u64,
    isca: bool,
    tamanho: usize,
    segredo: [u8; TAMANHO_SEGREDO],
}

impl Drop for Registro {
    // Melhor esforço sem `unsafe`: apaga a cópia guardada antes de liberar a vaga.
    fn drop(&mut self) {
        self.segredo.fill(0);
        core::hint::black_box(&self.segredo);
        compiler_fence(Ordering::SeqCst);
    }
}

pub(crate) struct Validade {
    pub usos: u16,
    pub expira_em: u64,
}

pub(crate) struct Cofre<const N: usize> {
    vagas: [Option<Registro>; N],
}

impl<const N: usize> Cofre<N> {
    pub const fn novo() -> Self {
        Self { vagas: [const { None }; N] }
    }

    pub fn guardar(
        &mut self,
        segredo: &[u8],
        dono: Processo,
        destino: Objeto,
        validade: Validade,
        isca: bool,
        entropia: &mut impl Entropia,
    ) -> Result<Token, Erro> {
        if segredo.is_empty() || segredo.len() > TAMANHO_SEGREDO {
            return Err(Erro::TamanhoInvalido);
        }
        let token = Token(entropia.sortear().ok_or(Erro::SemEntropia)?);
        // Zero ou repetição indicam fonte quebrada: falha fechada em vez de insistir.
        if token.0 == 0 || self.posicao(token).is_some() {
            return Err(Erro::SemEntropia);
        }
        let vaga = self.vagas.iter_mut().find(|v| v.is_none()).ok_or(Erro::SemEspaco)?;
        let registro = vaga.insert(Registro {
            token,
            dono,
            destino,
            usos: validade.usos,
            expira_em: validade.expira_em,
            isca,
            tamanho: segredo.len(),
            segredo: [0; TAMANHO_SEGREDO],
        });
        registro.segredo[..segredo.len()].copy_from_slice(segredo);
        Ok(token)
    }

    /// Percorre sempre o cofre inteiro, para o tempo não revelar a posição.
    fn posicao(&self, token: Token) -> Option<usize> {
        let mut achado = None;
        for (i, v) in self.vagas.iter().enumerate() {
            if v.as_ref().is_some_and(|r| r.token.0 ^ token.0 == 0) {
                achado = Some(i);
            }
        }
        achado
    }

    pub fn e_isca(&self, token: Token) -> bool {
        self.posicao(token).and_then(|i| self.vagas[i].as_ref()).is_some_and(|r| r.isca)
    }

    /// Entrega o segredo ao destino. Quem pediu nunca o recebe de volta.
    pub fn resgatar(
        &mut self,
        token: Token,
        dono: Processo,
        destino: Objeto,
        agora: u64,
        entregar: impl FnOnce(&[u8]),
    ) -> Result<(), Erro> {
        let i = self.posicao(token).ok_or(Erro::TokenInvalido)?;
        let vaga = &mut self.vagas[i];
        let r = vaga.as_mut().ok_or(Erro::TokenInvalido)?;
        if r.dono != dono || r.destino != destino {
            return Err(Erro::TokenInvalido);
        }
        if r.usos == 0 || agora >= r.expira_em {
            *vaga = None;
            return Err(Erro::TokenInvalido);
        }
        // O uso é gasto antes da entrega.
        r.usos -= 1;
        entregar(&r.segredo[..r.tamanho]);
        if r.usos == 0 {
            *vaga = None;
        }
        Ok(())
    }

    pub fn apagar_de(&mut self, dono: Processo) {
        for v in &mut self.vagas {
            if v.as_ref().is_some_and(|r| r.dono == dono) {
                *v = None;
            }
        }
    }
}
