use crate::{Erro, Objeto, Processo};

/// Conjunto de direitos de uma capability.
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub struct Direitos(u8);

impl Direitos {
    /// Ler o objeto.
    pub const LER: Self = Self(1);
    /// Escrever no objeto ou enviar dados a ele.
    pub const ESCREVER: Self = Self(2);
    /// Repassar a capability, com direitos iguais ou menores.
    pub const DELEGAR: Self = Self(4);

    /// Número entregue ao processo.
    pub const fn bits(self) -> u8 {
        self.0
    }

    /// Junta dois conjuntos de direitos.
    pub const fn mais(self, outro: Self) -> Self {
        Self(self.0 | outro.0)
    }

    /// Diz se este conjunto inclui todos os direitos do outro.
    pub const fn contem(self, outro: Self) -> bool {
        outro.0 & !self.0 == 0
    }
}

/// Referência a uma capability. Conhecer o número não dá acesso: o dono é conferido.
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub struct Handle {
    indice: u16,
    geracao: u32,
}

impl Handle {
    /// Número entregue ao processo.
    pub const fn bits(self) -> u64 {
        self.indice as u64 | (self.geracao as u64) << 16
    }

    /// Reconstrói um handle recebido de um processo; `None` se sobrarem bits.
    pub const fn de_bits(bits: u64) -> Option<Self> {
        if bits >> 48 != 0 {
            return None;
        }
        Some(Self { indice: bits as u16, geracao: (bits >> 16) as u32 })
    }
}

#[derive(Clone, Copy)]
pub(crate) struct Capacidade {
    pub dono: Processo,
    pub objeto: Objeto,
    pub direitos: Direitos,
    pai: Option<Handle>,
}

#[derive(Clone, Copy)]
struct Vaga {
    geracao: u32,
    cap: Option<Capacidade>,
}

pub(crate) struct Tabela<const N: usize> {
    vagas: [Vaga; N],
}

impl<const N: usize> Tabela<N> {
    pub const fn nova() -> Self {
        assert!(N <= u16::MAX as usize);
        Self { vagas: [Vaga { geracao: 0, cap: None }; N] }
    }

    pub fn conceder(
        &mut self,
        dono: Processo,
        objeto: Objeto,
        direitos: Direitos,
        pai: Option<Handle>,
    ) -> Result<Handle, Erro> {
        // Uma vaga que esgotou as gerações é aposentada, para nunca repetir um handle.
        let (i, vaga) = self
            .vagas
            .iter_mut()
            .enumerate()
            .find(|(_, v)| v.cap.is_none() && v.geracao < u32::MAX)
            .ok_or(Erro::SemEspaco)?;
        vaga.geracao += 1;
        vaga.cap = Some(Capacidade { dono, objeto, direitos, pai });
        Ok(Handle { indice: i as u16, geracao: vaga.geracao })
    }

    fn viva(&self, h: Handle) -> Option<&Capacidade> {
        let vaga = self.vagas.get(h.indice as usize)?;
        if vaga.geracao != h.geracao {
            return None;
        }
        vaga.cap.as_ref()
    }

    pub fn obter(&self, dono: Processo, h: Handle) -> Result<Capacidade, Erro> {
        self.viva(h).filter(|c| c.dono == dono).copied().ok_or(Erro::HandleInvalido)
    }

    pub fn de(&self, dono: Processo) -> impl Iterator<Item = (Handle, Objeto, Direitos)> + '_ {
        self.vagas.iter().enumerate().filter_map(move |(i, v)| {
            let c = v.cap.filter(|c| c.dono == dono)?;
            Some((Handle { indice: i as u16, geracao: v.geracao }, c.objeto, c.direitos))
        })
    }

    pub fn exigir(&self, dono: Processo, h: Handle, d: Direitos) -> Result<Objeto, Erro> {
        let cap = self.obter(dono, h)?;
        if cap.direitos.contem(d) { Ok(cap.objeto) } else { Err(Erro::SemDireito) }
    }

    pub fn revogar(&mut self, dono: Processo, h: Handle) -> Result<(), Erro> {
        self.obter(dono, h)?;
        self.vagas[h.indice as usize].cap = None;
        self.podar();
        Ok(())
    }

    pub fn revogar_processo(&mut self, dono: Processo) {
        for v in &mut self.vagas {
            if v.cap.is_some_and(|c| c.dono == dono) {
                v.cap = None;
            }
        }
        self.podar();
    }

    /// Remove toda capability cujo pai morreu, até não sobrar nenhuma.
    fn podar(&mut self) {
        loop {
            let mut mudou = false;
            for i in 0..N {
                let orfa = self.vagas[i]
                    .cap
                    .and_then(|c| c.pai)
                    .is_some_and(|pai| self.viva(pai).is_none());
                if orfa {
                    self.vagas[i].cap = None;
                    mudou = true;
                }
            }
            if !mudou {
                return;
            }
        }
    }
}
