use crate::capacidade::Tabela;
use crate::cofre::{Cofre, Validade};
use crate::{Direitos, Entropia, Erro, Handle, Objeto, Processo, Rotulo, Token};

const EVENTOS: usize = 64;

/// Resposta a um pedido autorizado.
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub enum Acesso<T> {
    /// O pedido vale sobre o objeto verdadeiro.
    Real(T),
    /// O processo está na miragem: o kernel responde com dados inventados.
    Falso,
}

/// Por que um processo foi parar na miragem.
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub enum Motivo {
    /// Tocou em um objeto isca.
    ObjetoIsca(Objeto),
    /// Usou um token isca.
    TokenIsca,
}

/// Registro de auditoria. Nunca contém segredo nem token.
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub enum Evento {
    /// Pedido recusado.
    Negado(Processo, Erro),
    /// Processo desviado para a miragem.
    Miragem(Processo, Motivo),
    /// Segredo entregue pelo cofre a um destino autorizado.
    SegredoEntregue(Processo, Objeto),
}

#[derive(Clone, Copy)]
struct FichaProcesso {
    id: Processo,
    rotulo: Rotulo,
    miragem: bool,
}

#[derive(Clone, Copy)]
struct FichaObjeto {
    id: Objeto,
    rotulo: Rotulo,
    isca: bool,
}

/// Ponto único de decisão: `P` processos, `O` objetos, `C` capabilities e `T` tokens.
pub struct Monitor<const P: usize, const O: usize, const C: usize, const T: usize> {
    processos: [Option<FichaProcesso>; P],
    objetos: [Option<FichaObjeto>; O],
    caps: Tabela<C>,
    cofre: Cofre<T>,
    eventos: [Option<Evento>; EVENTOS],
    total_eventos: u64,
}

impl<const P: usize, const O: usize, const C: usize, const T: usize> Default
    for Monitor<P, O, C, T>
{
    fn default() -> Self {
        Self::novo()
    }
}

impl<const P: usize, const O: usize, const C: usize, const T: usize> Monitor<P, O, C, T> {
    /// Cria um sistema em que ninguém tem acesso a nada.
    pub const fn novo() -> Self {
        Self {
            processos: [None; P],
            objetos: [None; O],
            caps: Tabela::nova(),
            cofre: Cofre::novo(),
            eventos: [None; EVENTOS],
            total_eventos: 0,
        }
    }

    // Operações do kernel: nunca expostas como chamada de sistema.

    /// Registra um processo, que nasce sem nenhuma capability.
    pub fn criar_processo(&mut self, id: Processo) -> Result<(), Erro> {
        if self.ficha(id).is_ok() {
            return Err(Erro::Desconhecido);
        }
        let vaga = self.processos.iter_mut().find(|v| v.is_none()).ok_or(Erro::SemEspaco)?;
        *vaga = Some(FichaProcesso { id, rotulo: Rotulo::LIMPO, miragem: false });
        Ok(())
    }

    /// Encerra um processo e destrói suas capabilities, as que repassou e seus tokens.
    pub fn encerrar_processo(&mut self, id: Processo) {
        self.retirar_poderes(id);
        for v in &mut self.processos {
            if v.is_some_and(|f| f.id == id) {
                *v = None;
            }
        }
    }

    /// Registra um objeto com o rótulo máximo que ele aceita.
    pub fn criar_objeto(&mut self, id: Objeto, rotulo: Rotulo, isca: bool) -> Result<(), Erro> {
        if self.objeto(id).is_ok() {
            return Err(Erro::Desconhecido);
        }
        let vaga = self.objetos.iter_mut().find(|v| v.is_none()).ok_or(Erro::SemEspaco)?;
        *vaga = Some(FichaObjeto { id, rotulo, isca });
        Ok(())
    }

    /// Dá a um processo acesso inicial a um objeto.
    pub fn conceder(&mut self, p: Processo, o: Objeto, d: Direitos) -> Result<Handle, Erro> {
        self.objeto(o)?;
        if self.ficha(p)?.miragem {
            return Err(Erro::Desconhecido);
        }
        self.caps.conceder(p, o, d, None)
    }

    /// Troca um segredo por um token preso a um dono, um destino, um número de usos e um prazo.
    pub fn tokenizar(
        &mut self,
        segredo: &[u8],
        dono: Processo,
        destino: Objeto,
        usos: u16,
        expira_em: u64,
        entropia: &mut impl Entropia,
    ) -> Result<Token, Erro> {
        self.objeto(destino)?;
        if self.ficha(dono)?.miragem {
            return Err(Erro::Desconhecido);
        }
        self.cofre.guardar(segredo, dono, destino, Validade { usos, expira_em }, false, entropia)
    }

    /// Planta um token isca. Quem o usar, seja quem for, cai na miragem.
    pub fn plantar_token(&mut self, entropia: &mut impl Entropia) -> Result<Token, Erro> {
        let sem_fim = Validade { usos: u16::MAX, expira_em: u64::MAX };
        // O dono e o destino são ignorados: a isca é conferida antes deles.
        self.cofre.guardar(&[0], Processo(u16::MAX), Objeto(u16::MAX), sem_fim, true, entropia)
    }

    /// Diz se o processo está na miragem.
    pub fn na_miragem(&self, p: Processo) -> bool {
        self.ficha(p).is_ok_and(|f| f.miragem)
    }

    /// Capabilities que o processo tem de verdade. Na miragem, nenhuma.
    pub fn capacidades(
        &self,
        p: Processo,
    ) -> impl Iterator<Item = (Handle, Objeto, Direitos)> + '_ {
        self.caps.de(p)
    }

    /// Rótulo acumulado pelo processo.
    pub fn rotulo(&self, p: Processo) -> Result<Rotulo, Erro> {
        self.ficha(p).map(|f| f.rotulo)
    }

    /// Eventos mais recentes, do mais antigo ao mais novo.
    pub fn eventos(&self) -> impl Iterator<Item = Evento> + '_ {
        let inicio = (self.total_eventos % EVENTOS as u64) as usize;
        (0..EVENTOS).filter_map(move |i| self.eventos[(inicio + i) % EVENTOS])
    }

    /// Total de eventos desde o boot, inclusive os já sobrescritos.
    pub fn total_eventos(&self) -> u64 {
        self.total_eventos
    }

    // Operações pedidas por processos.

    /// Autoriza uma leitura. O processo passa a carregar as marcas do que leu.
    pub fn ler(&mut self, p: Processo, h: Handle) -> Result<Acesso<Objeto>, Erro> {
        let r = self.tentar_ler(p, h);
        self.auditar(p, r)
    }

    /// Autoriza uma escrita, se o destino aceitar tudo que o processo já leu.
    pub fn escrever(&mut self, p: Processo, h: Handle) -> Result<Acesso<Objeto>, Erro> {
        let r = self.tentar_escrever(p, h);
        self.auditar(p, r)
    }

    /// Repassa uma capability, sem nunca ampliar os direitos.
    pub fn delegar(
        &mut self,
        de: Processo,
        h: Handle,
        para: Processo,
        d: Direitos,
    ) -> Result<Acesso<Handle>, Erro> {
        let r = self.tentar_delegar(de, h, para, d);
        self.auditar(de, r)
    }

    /// Revoga uma capability própria e todas as que derivam dela.
    pub fn revogar(&mut self, p: Processo, h: Handle) -> Result<Acesso<()>, Erro> {
        let r = match self.ficha(p) {
            Ok(f) if f.miragem => Ok(Acesso::Falso),
            Ok(_) => self.caps.revogar(p, h).map(Acesso::Real),
            Err(e) => Err(e),
        };
        self.auditar(p, r)
    }

    /// Usa um token: o segredo vai direto ao destino, e o processo não o vê.
    pub fn usar_token(
        &mut self,
        p: Processo,
        destino: Handle,
        token: Token,
        agora: u64,
        entregar: impl FnOnce(&[u8]),
    ) -> Result<Acesso<()>, Erro> {
        let r = self.tentar_token(p, destino, token, agora, entregar);
        self.auditar(p, r)
    }

    fn tentar_ler(&mut self, p: Processo, h: Handle) -> Result<Acesso<Objeto>, Erro> {
        if self.ficha(p)?.miragem {
            return Ok(Acesso::Falso);
        }
        let o = self.objeto(self.caps.exigir(p, h, Direitos::LER)?)?;
        if o.isca {
            self.desviar(p, Motivo::ObjetoIsca(o.id));
            return Ok(Acesso::Falso);
        }
        for f in self.processos.iter_mut().flatten().filter(|f| f.id == p) {
            f.rotulo = f.rotulo.unir(o.rotulo);
        }
        Ok(Acesso::Real(o.id))
    }

    fn tentar_escrever(&mut self, p: Processo, h: Handle) -> Result<Acesso<Objeto>, Erro> {
        let f = self.ficha(p)?;
        if f.miragem {
            return Ok(Acesso::Falso);
        }
        let o = self.objeto(self.caps.exigir(p, h, Direitos::ESCREVER)?)?;
        if o.isca {
            self.desviar(p, Motivo::ObjetoIsca(o.id));
            return Ok(Acesso::Falso);
        }
        if !f.rotulo.flui_para(o.rotulo) {
            return Err(Erro::FluxoProibido);
        }
        Ok(Acesso::Real(o.id))
    }

    fn tentar_delegar(
        &mut self,
        de: Processo,
        h: Handle,
        para: Processo,
        d: Direitos,
    ) -> Result<Acesso<Handle>, Erro> {
        let origem = self.ficha(de)?;
        if origem.miragem {
            return Ok(Acesso::Falso);
        }
        let cap = self.caps.obter(de, h)?;
        if !cap.direitos.contem(d.mais(Direitos::DELEGAR)) {
            return Err(Erro::SemDireito);
        }
        let alvo = self.ficha(para)?;
        // Entregar uma capability também transmite informação.
        if alvo.miragem || !origem.rotulo.flui_para(alvo.rotulo) {
            return Err(Erro::FluxoProibido);
        }
        self.caps.conceder(para, cap.objeto, d, Some(h)).map(Acesso::Real)
    }

    fn tentar_token(
        &mut self,
        p: Processo,
        destino: Handle,
        token: Token,
        agora: u64,
        entregar: impl FnOnce(&[u8]),
    ) -> Result<Acesso<()>, Erro> {
        if self.ficha(p)?.miragem {
            return Ok(Acesso::Falso);
        }
        if self.cofre.e_isca(token) {
            self.desviar(p, Motivo::TokenIsca);
            return Ok(Acesso::Falso);
        }
        let Acesso::Real(o) = self.tentar_escrever(p, destino)? else {
            return Ok(Acesso::Falso);
        };
        self.cofre.resgatar(token, p, o, agora, entregar)?;
        self.anotar(Evento::SegredoEntregue(p, o));
        Ok(Acesso::Real(()))
    }

    /// Sem volta: o processo perde todo poder real antes de receber a primeira mentira.
    fn desviar(&mut self, p: Processo, motivo: Motivo) {
        self.retirar_poderes(p);
        for f in self.processos.iter_mut().flatten().filter(|f| f.id == p) {
            f.miragem = true;
        }
        self.anotar(Evento::Miragem(p, motivo));
    }

    fn retirar_poderes(&mut self, p: Processo) {
        self.caps.revogar_processo(p);
        self.cofre.apagar_de(p);
    }

    fn ficha(&self, p: Processo) -> Result<FichaProcesso, Erro> {
        self.processos.iter().flatten().find(|f| f.id == p).copied().ok_or(Erro::Desconhecido)
    }

    fn objeto(&self, o: Objeto) -> Result<FichaObjeto, Erro> {
        self.objetos.iter().flatten().find(|f| f.id == o).copied().ok_or(Erro::Desconhecido)
    }

    fn auditar<R>(&mut self, p: Processo, r: Result<R, Erro>) -> Result<R, Erro> {
        if let Err(e) = r {
            self.anotar(Evento::Negado(p, e));
        }
        r
    }

    fn anotar(&mut self, e: Evento) {
        self.eventos[(self.total_eventos % EVENTOS as u64) as usize] = Some(e);
        self.total_eventos += 1;
    }
}
