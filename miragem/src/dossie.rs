use crate::Nome;

const ATOS: usize = 32;

/// Algo que o invasor fez dentro da miragem.
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub enum Ato {
    /// Listou os acessos até o fim e viu este total.
    Listou(usize),
    /// Leu um objeto falso.
    Leu {
        /// Nome que ele viu.
        nome: Nome,
        /// Bytes recebidos.
        bytes: usize,
        /// Se parecia sigiloso.
        sigilo: bool,
    },
    /// Escreveu em um objeto falso.
    Escreveu {
        /// Nome que ele viu.
        nome: Nome,
        /// Bytes enviados.
        bytes: usize,
        /// Se achou que mandou para fora.
        saida: bool,
    },
    /// Usou o token plantado e achou que funcionou.
    UsouToken,
    /// Recebeu uma recusa, como receberia no mundo real.
    Recusado,
}

/// Registro do passeio do invasor.
#[derive(Clone, Copy)]
pub struct Dossie {
    atos: [Option<Ato>; ATOS],
    guardados: usize,
    /// Atos que não couberam no registro detalhado.
    pub omitidos: usize,
    /// Pedidos recusados.
    pub recusas: usize,
    /// Bytes de aparência sigilosa que ele leu.
    pub bytes_lidos: usize,
    /// Bytes que ele acha que mandou para fora.
    pub bytes_enviados: usize,
    /// Maior total de acessos que ele viu.
    pub acessos_vistos: usize,
}

impl Dossie {
    pub(crate) fn novo() -> Self {
        Self {
            atos: [None; ATOS],
            guardados: 0,
            omitidos: 0,
            recusas: 0,
            bytes_lidos: 0,
            bytes_enviados: 0,
            acessos_vistos: 0,
        }
    }

    pub(crate) fn anotar(&mut self, ato: Ato) {
        match ato {
            Ato::Listou(n) => self.acessos_vistos = self.acessos_vistos.max(n),
            Ato::Leu { bytes, sigilo: true, .. } => {
                self.bytes_lidos = self.bytes_lidos.saturating_add(bytes);
            }
            Ato::Escreveu { bytes, saida: true, .. } => {
                self.bytes_enviados = self.bytes_enviados.saturating_add(bytes);
            }
            Ato::Recusado => self.recusas = self.recusas.saturating_add(1),
            _ => {}
        }
        // Só a primeira vez de cada ato entra no detalhe.
        if self.atos().any(|a| *a == ato) {
            return;
        }
        match self.atos.get_mut(self.guardados) {
            Some(vaga) => {
                *vaga = Some(ato);
                self.guardados += 1;
            }
            None => self.omitidos = self.omitidos.saturating_add(1),
        }
    }

    /// Atos diferentes, na ordem em que aconteceram pela primeira vez.
    pub fn atos(&self) -> impl Iterator<Item = &Ato> {
        self.atos.iter().flatten()
    }
}
