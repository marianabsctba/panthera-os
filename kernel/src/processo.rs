//! Processos: criação, vez de rodar, chamadas ao kernel e fim.
use core::fmt::Write;

use nucleo::{Acesso, Direitos, Erro, Handle, Monitor, Objeto, Processo, Rotulo};

use crate::cpu::endereco_da_falha;
use crate::descritores::{entrar, Contexto, VETOR_ESPURIO, VETOR_RELOGIO};
use crate::memoria::{Falha, Mapa, Permissao, Quadros, INICIO_USUARIO, PAGINA};
use crate::relogio::Relogio;
use crate::serial::Serial;

pub const MAX_PROCESSOS: usize = 24;
pub const MAX_OBJETOS: usize = 8;
/// Pulsos do relógio que um processo pode gastar na vida: cerca de 200 ms.
const ORCAMENTO: u32 = 40;
const TOPO_DA_PILHA: u64 = INICIO_USUARIO + 0x4000_0000;
const PAGINAS_DE_PILHA: usize = 4;

pub struct Segmento {
    pub endereco: u64,
    pub paginas: usize,
    pub escrita: bool,
    pub execucao: bool,
    pub dados: &'static [u8],
}

pub struct Programa {
    pub entrada: u64,
    pub segmentos: &'static [Segmento],
}

/// Como um processo terminou.
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub enum Fim {
    Saiu(u64),
    Excecao { vetor: u64, erro: u64, endereco: u64 },
    TempoEsgotado,
    ContextoImpossivel,
}

#[derive(Clone, Copy)]
pub struct Desfecho {
    pub fim: Fim,
    pub miragem: bool,
}

struct EmExecucao {
    id: Processo,
    mapa: Mapa,
    contexto: Contexto,
    pulsos: u32,
}

/// O que fazer com um processo depois de uma chamada.
enum Rumo {
    Continuar,
    PassarAVez,
    Encerrar(Fim),
}

#[derive(Clone, Copy)]
struct Conteudo {
    dados: [u8; abi::MENSAGEM],
    tamanho: usize,
    escritas: usize,
}

const VAZIO: Conteudo = Conteudo { dados: [0; abi::MENSAGEM], tamanho: 0, escritas: 0 };

/// Objeto cujas escritas aparecem no diário.
pub const CONSOLE: Objeto = Objeto(0);

pub struct Sistema {
    mapa: Mapa,
    quadros: Quadros,
    relogio: Relogio,
    monitor: Monitor<MAX_PROCESSOS, MAX_OBJETOS, 64, 8>,
    processos: [Option<EmExecucao>; MAX_PROCESSOS],
    desfechos: [Option<Desfecho>; MAX_PROCESSOS],
    conteudos: [Conteudo; MAX_OBJETOS],
}

impl Sistema {
    /// `mapa` precisa ser o mapa do kernel em uso.
    pub fn novo(mapa: Mapa, quadros: Quadros, relogio: Relogio) -> Self {
        Self {
            mapa,
            quadros,
            relogio,
            monitor: Monitor::novo(),
            processos: [const { None }; MAX_PROCESSOS],
            desfechos: [None; MAX_PROCESSOS],
            conteudos: [VAZIO; MAX_OBJETOS],
        }
    }

    pub fn criar_objeto(&mut self, o: Objeto, rotulo: Rotulo, isca: bool, dados: &[u8]) -> Result<(), Erro> {
        let c = self.conteudos.get_mut(o.0 as usize).ok_or(Erro::SemEspaco)?;
        c.dados.get_mut(..dados.len()).ok_or(Erro::TamanhoInvalido)?.copy_from_slice(dados);
        c.tamanho = dados.len();
        self.monitor.criar_objeto(o, rotulo, isca)
    }

    /// Quantas vezes um objeto foi escrito de verdade.
    pub fn escritas(&self, o: Objeto) -> usize {
        self.conteudos[o.0 as usize].escritas
    }

    pub fn quadros_livres(&self) -> usize {
        self.quadros.livres()
    }

    pub fn desfecho(&self, p: Processo) -> Option<Desfecho> {
        *self.desfechos.get(p.0 as usize)?
    }

    pub fn registrar(&mut self, p: Processo) -> Result<(), Erro> {
        if p.0 as usize >= MAX_PROCESSOS {
            return Err(Erro::SemEspaco);
        }
        self.monitor.criar_processo(p)
    }

    pub fn conceder(&mut self, p: Processo, o: Objeto, d: Direitos) -> Result<u64, Erro> {
        self.monitor.conceder(p, o, d).map(Handle::bits)
    }

    /// Monta a memória do programa e o deixa pronto para rodar.
    pub fn carregar(&mut self, p: Processo, programa: &Programa, argumentos: [u64; 6]) -> Result<(), Falha> {
        let mut mapa = Mapa::de_processo(&self.mapa, &mut self.quadros)?;
        if let Err(e) = preencher(&mut mapa, &mut self.quadros, programa) {
            mapa.destruir(&mut self.quadros);
            return Err(e);
        }
        // Como se a entrada tivesse sido chamada: 8 bytes abaixo do alinhamento de 16.
        let contexto = Contexto::novo(programa.entrada, TOPO_DA_PILHA - 8, argumentos);
        let vaga = &mut self.processos[p.0 as usize];
        assert!(vaga.is_none(), "processo carregado duas vezes");
        *vaga = Some(EmExecucao { id: p, mapa, contexto, pulsos: 0 });
        Ok(())
    }

    /// Reveza os processos até todos terminarem.
    pub fn rodar(&mut self) {
        while self.processos.iter().any(Option::is_some) {
            for i in 0..MAX_PROCESSOS {
                let Some(mut p) = self.processos[i].take() else { continue };
                match self.dar_a_vez(&mut p) {
                    None => self.processos[i] = Some(p),
                    Some(fim) => self.encerrar(p, fim),
                }
            }
        }
    }

    fn encerrar(&mut self, p: EmExecucao, fim: Fim) {
        let miragem = self.monitor.na_miragem(p.id);
        self.monitor.encerrar_processo(p.id);
        self.desfechos[p.id.0 as usize] = Some(Desfecho { fim, miragem });
        p.mapa.destruir(&mut self.quadros);
    }

    /// Roda um processo até ele perder a vez (`None`) ou terminar.
    fn dar_a_vez(&mut self, p: &mut EmExecucao) -> Option<Fim> {
        loop {
            // SAFETY: os dois mapas estão vivos, e o do processo inclui o kernel.
            if !unsafe { entrar(&mut p.contexto, p.mapa.raiz(), self.mapa.raiz()) } {
                return Some(Fim::ContextoImpossivel);
            }
            let vetor = p.contexto.vetor;
            if vetor == VETOR_RELOGIO as u64 {
                self.relogio.confirmar();
                p.pulsos += 1;
                return (p.pulsos >= ORCAMENTO).then_some(Fim::TempoEsgotado);
            } else if vetor == abi::VETOR as u64 {
                match self.atender(p) {
                    Rumo::Continuar => {}
                    Rumo::PassarAVez => return None,
                    Rumo::Encerrar(fim) => return Some(fim),
                }
            } else if vetor < 32 {
                let endereco = if vetor == 14 { endereco_da_falha() } else { 0 };
                return Some(Fim::Excecao { vetor, erro: p.contexto.erro, endereco });
            } else if vetor != VETOR_ESPURIO as u64 {
                self.relogio.confirmar();
            }
        }
    }

    fn atender(&mut self, p: &mut EmExecucao) -> Rumo {
        let (numero, a, b, c) = (p.contexto.rax, p.contexto.rdi, p.contexto.rsi, p.contexto.rdx);
        let resposta = match numero {
            abi::SAIR => return Rumo::Encerrar(Fim::Saiu(a)),
            abi::CEDER => {
                p.contexto.rax = 0;
                return Rumo::PassarAVez;
            }
            abi::LER => self.ler(p, a, b, c),
            abi::ESCREVER => self.escrever(p, a, b, c),
            _ => None,
        };
        // Todo motivo de recusa vira a mesma resposta.
        p.contexto.rax = resposta.map_or(abi::NEGADO, |n| n as u64);
        Rumo::Continuar
    }

    fn ler(&mut self, p: &mut EmExecucao, handle: u64, destino: u64, tamanho: u64) -> Option<usize> {
        let tamanho = usize::try_from(tamanho).ok().filter(|t| *t <= abi::MENSAGEM)?;
        // Antes de autorizar: um ponteiro ruim não pode mudar o estado de segurança.
        if !p.mapa.acessivel(destino, tamanho, true) {
            return None;
        }
        let estava = self.monitor.na_miragem(p.id);
        match self.monitor.ler(p.id, Handle::de_bits(handle)?).ok()? {
            Acesso::Real(o) => {
                let conteudo = self.conteudos.get(o.0 as usize)?;
                let n = conteudo.tamanho.min(tamanho);
                p.mapa.copiar_para(destino, &conteudo.dados[..n]).then_some(n)
            }
            Acesso::Falso => {
                self.bastidores(p.id, if estava {
                    "leu o segredo dos segredos. É a receita do pavê, e é falsa."
                } else {
                    "mordeu a isca. Alguém traga a pipoca."
                });
                let falso = b"usuario=admin senha=Natal@2026 cofre=3";
                let n = falso.len().min(tamanho);
                p.mapa.copiar_para(destino, &falso[..n]).then_some(n)
            }
        }
    }

    fn escrever(&mut self, p: &mut EmExecucao, handle: u64, origem: u64, tamanho: u64) -> Option<usize> {
        let tamanho = usize::try_from(tamanho).ok().filter(|t| *t <= abi::MENSAGEM)?;
        let mut dados = [0; abi::MENSAGEM];
        if !p.mapa.copiar_de(origem, &mut dados[..tamanho]) {
            return None;
        }
        match self.monitor.escrever(p.id, Handle::de_bits(handle)?).ok()? {
            Acesso::Real(CONSOLE) => mostrar(p.id, &dados[..tamanho]),
            Acesso::Real(o) => {
                let c = self.conteudos.get_mut(o.0 as usize)?;
                *c = Conteudo { dados, tamanho, escritas: c.escritas + 1 };
            }
            Acesso::Falso => {
                self.bastidores(p.id, "exfiltrou tudo com sucesso, para lugar nenhum.");
            }
        }
        Some(tamanho)
    }

    /// Comentário que só aparece no diário. O processo nunca o vê.
    fn bastidores(&self, p: Processo, texto: &str) {
        let _ = writeln!(Serial, "  [bastidores] processo {} {texto}", p.0);
    }
}

fn preencher(mapa: &mut Mapa, quadros: &mut Quadros, programa: &Programa) -> Result<(), Falha> {
    for s in programa.segmentos {
        let permissao = Permissao::de(s.escrita, s.execucao)?;
        mapa.mapear_usuario(quadros, s.endereco, s.paginas, permissao, s.dados)?;
    }
    // As páginas vizinhas ficam sem mapeamento: estourar a pilha é falha, não invasão.
    let base = TOPO_DA_PILHA - (PAGINAS_DE_PILHA * PAGINA) as u64;
    mapa.mapear_usuario(quadros, base, PAGINAS_DE_PILHA, Permissao::Escrita, &[])
}

/// Mostra texto de um programa sem deixar passar códigos de controle do terminal.
fn mostrar(p: Processo, dados: &[u8]) {
    let _ = write!(Serial, "  [processo {}] ", p.0);
    for trecho in dados.utf8_chunks() {
        for c in trecho.valid().chars().filter(|c| !c.is_control()) {
            let _ = write!(Serial, "{c}");
        }
    }
    let _ = writeln!(Serial);
}
