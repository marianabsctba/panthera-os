//! Processos: criação, vez de rodar, chamadas ao kernel e fim.
use core::fmt::Write;

use miragem::{entrada, Miragem, Nome, Origem, Tipo, Visto, ITENS};
use nucleo::{
    Acesso, Direitos, Entropia, Erro, Handle, Monitor, Objeto, Processo, Rotulo, Token,
};

use crate::cpu::endereco_da_falha;
use crate::descritores::{entrar, Contexto, VETOR_ESPURIO, VETOR_RELOGIO};
use crate::memoria::{Falha, Mapa, Permissao, Quadros, INICIO_USUARIO, PAGINA};
use crate::relogio::Relogio;
use crate::serial::Serial;

pub const MAX_PROCESSOS: usize = 24;
pub const MAX_OBJETOS: usize = 10;
/// Mundos falsos por boot. Se acabarem, quem morder uma isca é encerrado.
const MAX_MIRAGENS: usize = 4;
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
    /// Mordeu a isca, mas não havia como montar um mundo falso para ele.
    SemMiragem,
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

/// Por que uma chamada não foi atendida.
enum Recusa {
    Negado,
    /// O processo não pode continuar.
    Fatal(Fim),
}

impl From<Erro> for Recusa {
    fn from(_: Erro) -> Self {
        Self::Negado
    }
}

/// Resposta ainda na memória do kernel.
type Mensagem = [u8; abi::MENSAGEM];

#[derive(Clone, Copy)]
struct Conteudo {
    nome: Nome,
    tipo: Tipo,
    dados: Mensagem,
    tamanho: usize,
    escritas: usize,
}

const VAZIO: Conteudo = Conteudo {
    nome: Nome::novo(""),
    tipo: Tipo::Comum,
    dados: [0; abi::MENSAGEM],
    tamanho: 0,
    escritas: 0,
};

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
    /// O que cada processo já viu de cada objeto, para a miragem não se contradizer.
    vistos: [[Option<Visto>; MAX_OBJETOS]; MAX_PROCESSOS],
    miragens: [Option<(Processo, Miragem)>; MAX_MIRAGENS],
    semente: u64,
    pulsos: u64,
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
            vistos: [[None; MAX_OBJETOS]; MAX_PROCESSOS],
            miragens: [const { None }; MAX_MIRAGENS],
            semente: 0,
            pulsos: 0,
        }
    }

    /// Escolhe a semente dos mundos falsos deste boot.
    pub fn semear(&mut self, entropia: &mut impl Entropia) -> Result<(), Erro> {
        self.semente = entropia.sortear().ok_or(Erro::SemEntropia)? as u64;
        Ok(())
    }

    pub fn tokenizar(
        &mut self,
        segredo: &[u8],
        dono: Processo,
        destino: Objeto,
        entropia: &mut impl Entropia,
    ) -> Result<Token, Erro> {
        // Um uso, por cerca de um minuto.
        self.monitor.tokenizar(segredo, dono, destino, 1, self.pulsos + 12_000, entropia)
    }

    pub fn plantar_token(&mut self, entropia: &mut impl Entropia) -> Result<Token, Erro> {
        self.monitor.plantar_token(entropia)
    }

    /// Mundo falso de um processo, guardado mesmo depois que ele termina.
    pub fn miragem(&self, p: Processo) -> Option<&Miragem> {
        self.miragens.iter().flatten().find(|(dono, _)| *dono == p).map(|(_, m)| m)
    }

    /// Conteúdo verdadeiro de um objeto.
    pub fn conteudo(&self, o: Objeto) -> &[u8] {
        let c = &self.conteudos[o.0 as usize];
        &c.dados[..c.tamanho]
    }

    pub fn criar_objeto(
        &mut self,
        o: Objeto,
        nome: &str,
        tipo: Tipo,
        rotulo: Rotulo,
        dados: &[u8],
    ) -> Result<(), Erro> {
        let c = self.conteudos.get_mut(o.0 as usize).ok_or(Erro::SemEspaco)?;
        c.dados.get_mut(..dados.len()).ok_or(Erro::TamanhoInvalido)?.copy_from_slice(dados);
        c.tamanho = dados.len();
        c.nome = Nome::novo(nome);
        c.tipo = tipo;
        self.monitor.criar_objeto(o, rotulo, tipo == Tipo::Isca)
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
                self.pulsos += 1;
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
            abi::LER => self.chamada_ler(p, a, b, c),
            abi::ESCREVER => self.chamada_escrever(p, a, b, c),
            abi::LISTAR => self.chamada_listar(p, a, b, c),
            abi::USAR_TOKEN => self.chamada_token(p, a, b, c),
            _ => Err(Recusa::Negado),
        };
        p.contexto.rax = match resposta {
            Ok(n) => n as u64,
            // Todo motivo de recusa vira a mesma resposta.
            Err(Recusa::Negado) => abi::NEGADO,
            Err(Recusa::Fatal(fim)) => return Rumo::Encerrar(fim),
        };
        Rumo::Continuar
    }

    // As chamadas conferem tamanhos e ponteiros do mesmo jeito nos dois mundos, e antes de
    // qualquer decisão: um ponteiro ruim não muda o estado de segurança nem revela a miragem.

    fn chamada_ler(&mut self, p: &mut EmExecucao, h: u64, destino: u64, tamanho: u64) -> Result<usize, Recusa> {
        let tamanho = tamanho_valido(tamanho)?;
        if !p.mapa.acessivel(destino, tamanho, true) {
            return Err(Recusa::Negado);
        }
        let mut resposta = [0; abi::MENSAGEM];
        let n = self.ler(p.id, handle(h)?, &mut resposta[..tamanho])?;
        responder(p.mapa.copiar_para(destino, &resposta[..n]), n)
    }

    fn chamada_escrever(&mut self, p: &mut EmExecucao, h: u64, origem: u64, tamanho: u64) -> Result<usize, Recusa> {
        let tamanho = tamanho_valido(tamanho)?;
        let mut dados = [0; abi::MENSAGEM];
        if !p.mapa.copiar_de(origem, &mut dados[..tamanho]) {
            return Err(Recusa::Negado);
        }
        self.escrever(p.id, handle(h)?, &dados, tamanho)
    }

    fn chamada_listar(&mut self, p: &mut EmExecucao, posicao: u64, destino: u64, tamanho: u64) -> Result<usize, Recusa> {
        if tamanho != abi::ENTRADA as u64 || !p.mapa.acessivel(destino, abi::ENTRADA, true) {
            return Err(Recusa::Negado);
        }
        let posicao = usize::try_from(posicao).map_err(|_| Recusa::Negado)?;
        let achado = match self.miragem_de(p.id) {
            Some(m) => m.listar(posicao),
            None => self.monitor.capacidades(p.id).nth(posicao).and_then(|(h, o, d)| {
                Some(entrada(h, d, &self.conteudos.get(o.0 as usize)?.nome))
            }),
        };
        match achado {
            Some(e) => responder(p.mapa.copiar_para(destino, &e), e.len()),
            None => Ok(0),
        }
    }

    fn chamada_token(&mut self, p: &mut EmExecucao, h: u64, baixa: u64, alta: u64) -> Result<usize, Recusa> {
        let token = Token::de_bits((alta as u128) << 64 | baixa as u128);
        self.usar_token(p.id, handle(h)?, token)
    }

    // Em cada operação, quem já está na miragem é atendido só por ela. Quem morde a isca agora
    // tem o mesmo pedido repetido lá dentro, e o objeto real nunca chega a ser tocado.

    fn ler(&mut self, p: Processo, h: Handle, destino: &mut [u8]) -> Result<usize, Recusa> {
        if self.miragem_de(p).is_none() {
            let antes = self.retrato(p);
            if let Acesso::Real(o) = self.monitor.ler(p, h)? {
                let c = self.conteudos.get(o.0 as usize).ok_or(Recusa::Negado)?;
                let n = c.tamanho.min(destino.len());
                destino[..n].copy_from_slice(&c.dados[..n]);
                let completo = n == c.tamanho;
                self.lembrar(p, o, &destino[..n], completo);
                return Ok(n);
            }
            self.desviar(p, antes, None)?;
        }
        self.miragem_de(p).and_then(|m| m.ler(h, destino)).ok_or(Recusa::Negado)
    }

    fn escrever(&mut self, p: Processo, h: Handle, dados: &Mensagem, tamanho: usize) -> Result<usize, Recusa> {
        if self.miragem_de(p).is_none() {
            let antes = self.retrato(p);
            if let Acesso::Real(o) = self.monitor.escrever(p, h)? {
                if o == CONSOLE {
                    mostrar(p, &dados[..tamanho]);
                } else {
                    self.guardar(o, &dados[..tamanho]);
                    self.lembrar(p, o, &dados[..tamanho], true);
                }
                return Ok(tamanho);
            }
            self.desviar(p, antes, None)?;
        }
        self.miragem_de(p).and_then(|m| m.escrever(h, &dados[..tamanho])).ok_or(Recusa::Negado)
    }

    fn usar_token(&mut self, p: Processo, h: Handle, token: Token) -> Result<usize, Recusa> {
        if self.miragem_de(p).is_none() {
            let antes = self.retrato(p);
            // O destino é o objeto do handle; o monitor confere se é também o do token.
            let destino = antes.iter().flatten().find(|(meu, ..)| *meu == h).map(|(_, o, _)| *o);
            let conteudos = &mut self.conteudos;
            let entregar = |segredo: &[u8]| {
                if let Some(o) = destino {
                    guardar_em(conteudos, o, segredo);
                }
            };
            if let Acesso::Real(()) = self.monitor.usar_token(p, h, token, self.pulsos, entregar)? {
                return Ok(0);
            }
            self.desviar(p, antes, Some(token))?;
        }
        let funcionou = self.miragem_de(p).is_some_and(|m| m.usar_token(h, token));
        responder(funcionou, 0)
    }

    fn miragem_de(&mut self, p: Processo) -> Option<&mut Miragem> {
        self.miragens.iter_mut().flatten().find(|(dono, _)| *dono == p).map(|(_, m)| m)
    }

    /// Acessos do processo agora. O monitor os destrói no instante em que ele morde a isca.
    fn retrato(&self, p: Processo) -> Retrato {
        let mut r = [None; ITENS];
        for (vaga, acesso) in r.iter_mut().zip(self.monitor.capacidades(p)) {
            *vaga = Some(acesso);
        }
        r
    }

    /// Monta o mundo falso de quem acabou de cair na miragem.
    fn desviar(&mut self, p: Processo, antes: Retrato, token: Option<Token>) -> Result<(), Recusa> {
        let semente = self.semente ^ (p.0 as u64).wrapping_mul(0x9E37_79B9_7F4A_7C15);
        let vistos = &self.vistos[p.0 as usize];
        let origens = antes.iter().flatten().filter_map(|&(handle, o, direitos)| {
            let c = self.conteudos.get(o.0 as usize)?;
            let visto = vistos[o.0 as usize];
            Some(Origem { handle, nome: c.nome, direitos, tipo: c.tipo, visto })
        });
        let mundo = Miragem::nova(semente, origens, token);
        let vaga = self.miragens.iter_mut().find(|v| v.is_none());
        let (Some(mundo), Some(vaga)) = (mundo, vaga) else {
            return Err(Recusa::Fatal(Fim::SemMiragem));
        };
        *vaga = Some((p, mundo));
        Ok(())
    }

    fn guardar(&mut self, o: Objeto, dados: &[u8]) {
        guardar_em(&mut self.conteudos, o, dados);
    }

    fn lembrar(&mut self, p: Processo, o: Objeto, dados: &[u8], completo: bool) {
        let vaga = &mut self.vistos[p.0 as usize][o.0 as usize];
        // Uma leitura curta do que ele já conhecia melhor não apaga o que ele sabe.
        if !completo && vaga.is_some_and(|v| v.dados[..v.tamanho].starts_with(dados)) {
            return;
        }
        let mut v = Visto { dados: [0; abi::MENSAGEM], tamanho: dados.len(), completo };
        v.dados[..dados.len()].copy_from_slice(dados);
        *vaga = Some(v);
    }
}

type Retrato = [Option<(Handle, Objeto, Direitos)>; ITENS];

fn guardar_em(conteudos: &mut [Conteudo; MAX_OBJETOS], o: Objeto, dados: &[u8]) {
    if let Some(c) = conteudos.get_mut(o.0 as usize) {
        c.dados = [0; abi::MENSAGEM];
        c.dados[..dados.len()].copy_from_slice(dados);
        c.tamanho = dados.len();
        c.escritas += 1;
    }
}

fn handle(bits: u64) -> Result<Handle, Recusa> {
    Handle::de_bits(bits).ok_or(Recusa::Negado)
}

fn tamanho_valido(tamanho: u64) -> Result<usize, Recusa> {
    usize::try_from(tamanho).ok().filter(|t| *t <= abi::MENSAGEM).ok_or(Recusa::Negado)
}

fn responder(deu_certo: bool, n: usize) -> Result<usize, Recusa> {
    if deu_certo { Ok(n) } else { Err(Recusa::Negado) }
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
