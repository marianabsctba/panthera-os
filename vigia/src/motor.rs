use crate::Nome;

/// Peso acumulado em que o Vigia encerra um processo.
pub const LIMITE: u32 = 16;
/// Peso a partir do qual vale a pena contar para alguém. Um tropeço isolado não é ataque.
const INCIDENTE: u32 = 5;
const GUARDADOS: usize = 32;
/// Gavetas com o conteúdo trocado em pouco tempo que caracterizam sequestro de dados.
const TROCAS: usize = 3;
/// Cerca de cinco segundos, em pulsos.
const JANELA_DE_TROCAS: u64 = 1000;

/// Algo estranho que o kernel viu um processo fazer.
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub enum Sinal {
    /// Usou um acesso que não tem.
    AcessoNegado,
    /// Entregou ao kernel um endereço que não é dele.
    PonteiroProibido,
    /// Tentou mandar para fora um dado que não pode sair.
    VazamentoBarrado,
    /// Tocou em uma isca.
    Isca,
    /// Leu ou escreveu memória que não é dele.
    MemoriaAlheia,
    /// Tentou executar dados como se fossem código.
    CodigoInjetado,
    /// Usou instrução reservada ao kernel.
    InstrucaoProibida,
    /// Tentou confundir a volta do kernel.
    RetornoForjado,
    /// Não devolveu o processador.
    Travou,
    /// Terminou por erro próprio.
    Queda,
    /// Trocou quase todo o conteúdo desta gaveta.
    TrocaRadical(usize),
    /// O conteúdo do disco foi alterado por fora do sistema.
    DiscoAlterado,
    /// Um arquivo examinado tem sinais de perigo.
    ArquivoSuspeito,
    /// Um arquivo examinado é perigoso.
    ArquivoPerigoso,
}

impl Sinal {
    /// Peso, gravidade (escala de 0 a 15 do Wazuh), técnica do MITRE ATT&CK e descrição.
    fn regra(self) -> (u32, u8, &'static str, &'static str) {
        match self {
            Self::AcessoNegado => (1, 6, "T1134", "Insistiu em acessos que não tem"),
            Self::PonteiroProibido => (3, 9, "T1068", "Quis usar o kernel para mexer em memória alheia"),
            Self::VazamentoBarrado => (8, 12, "T1041", "Tentou mandar um segredo para fora"),
            Self::Isca => (10, 13, "T1552.001", "Mordeu uma isca de senha"),
            Self::MemoriaAlheia => (6, 10, "T1055", "Mexeu em memória que não é dele"),
            Self::CodigoInjetado => (10, 13, "T1203", "Tentou executar código injetado"),
            Self::InstrucaoProibida => (6, 10, "T1068", "Usou instrução reservada ao kernel"),
            Self::RetornoForjado => (8, 12, "T1068", "Tentou confundir a volta do kernel"),
            Self::Travou => (5, 7, "T1499", "Tentou travar a máquina"),
            Self::Queda => (5, 5, "T1499.004", "Caiu sozinho"),
            // Uma troca só é a pessoa editando. Três seguidas, não.
            Self::TrocaRadical(_) => (0, 14, "T1486", "Tentou sequestrar documentos"),
            Self::DiscoAlterado => (10, 12, "T1565.001", "Alguém alterou o disco por fora"),
            Self::ArquivoSuspeito => (5, 8, "T1204.002", "Arquivo com sinais de perigo"),
            Self::ArquivoPerigoso => (10, 13, "T1204.002", "Arquivo perigoso"),
        }
    }
}

/// O que o kernel deve fazer com o processo.
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub enum Reacao {
    /// Só acompanhar.
    Nada,
    /// Contar para a pessoa, que decide.
    Avisar,
    /// Tirar o arquivo do caminho.
    Quarentena,
    /// Encerrar agora.
    Encerrar,
    /// Recusar a gravação, encerrar e devolver a versão anterior das gavetas trocadas.
    Desfazer,
}

/// Se o Vigia pode agir sobre um processo.
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub enum Modo {
    /// Só observa: serve às provas em que o kernel precisa conter o invasor sem ajuda.
    Observar,
    /// Encerra quando passar do limite.
    Reagir,
}

/// Vários sinais do mesmo processo, contados como uma história só.
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub struct Incidente {
    /// Número crescente, a partir de 1.
    pub numero: u32,
    /// Quem fez.
    pub quem: Nome,
    /// Gravidade do pior sinal.
    pub gravidade: u8,
    /// Técnica do pior sinal.
    pub tecnica: &'static str,
    /// Descrição do pior sinal.
    pub titulo: &'static str,
    /// Quantos sinais foram vistos.
    pub sinais: u32,
    /// O que o Vigia fez.
    pub reacao: Reacao,
    /// Pulso do primeiro sinal.
    pub quando: u64,
}

#[derive(Clone, Copy)]
struct Ficha {
    quem: Nome,
    modo: Modo,
    peso: u32,
    sinais: u32,
    primeiro: u64,
    pior: Option<Sinal>,
    /// Gavetas trocadas há pouco, com o pulso de cada troca.
    trocas: [Option<(usize, u64)>; TROCAS],
    /// Número do incidente já aberto.
    incidente: Option<u32>,
}

/// Acompanha até `P` processos.
pub struct Motor<const P: usize> {
    fichas: [Option<Ficha>; P],
    incidentes: [Option<Incidente>; GUARDADOS],
    total: u32,
}

impl<const P: usize> Default for Motor<P> {
    fn default() -> Self {
        Self::novo()
    }
}

impl<const P: usize> Motor<P> {
    /// Começa sem suspeitar de ninguém.
    pub const fn novo() -> Self {
        Self { fichas: [None; P], incidentes: [None; GUARDADOS], total: 0 }
    }

    /// Passa a acompanhar um processo, esquecendo quem usou o número antes.
    pub fn nasceu(&mut self, processo: usize, quem: Nome, modo: Modo) {
        self.fichas[processo] = Some(Ficha {
            quem,
            modo,
            peso: 0,
            sinais: 0,
            primeiro: 0,
            pior: None,
            trocas: [None; TROCAS],
            incidente: None,
        });
    }

    /// Deixa de acompanhar e devolve o incidente que ele causou, já completo.
    pub fn morreu(&mut self, processo: usize) -> Option<Incidente> {
        let numero = self.fichas[processo].take()?.incidente?;
        self.incidentes().find(|i| i.numero == numero).copied()
    }

    /// Anota um sinal e diz como reagir.
    pub fn sinal(&mut self, processo: usize, s: Sinal, agora: u64) -> Reacao {
        let Some(f) = self.fichas[processo].as_mut() else { return Reacao::Nada };
        let mut sequestro = false;
        if let Sinal::TrocaRadical(gaveta) = s {
            for t in &mut f.trocas {
                if t.is_some_and(|(g, quando)| g == gaveta || agora - quando > JANELA_DE_TROCAS) {
                    *t = None;
                }
            }
            if let Some(vaga) = f.trocas.iter_mut().find(|t| t.is_none()) {
                *vaga = Some((gaveta, agora));
            }
            sequestro = f.trocas.iter().all(Option::is_some);
            if !sequestro {
                return Reacao::Nada;
            }
        }
        if f.sinais == 0 {
            f.primeiro = agora;
        }
        f.sinais = f.sinais.saturating_add(1);
        f.peso = f.peso.saturating_add(if sequestro { LIMITE } else { s.regra().0 });
        if f.pior.is_none_or(|p| s.regra().1 > p.regra().1) {
            f.pior = Some(s);
        }
        let reacao = match f.modo {
            Modo::Observar => Reacao::Nada,
            Modo::Reagir if sequestro => Reacao::Desfazer,
            Modo::Reagir if f.peso >= LIMITE => Reacao::Encerrar,
            Modo::Reagir => Reacao::Nada,
        };
        if f.peso >= INCIDENTE {
            let novo = f.incidente.is_none();
            let numero = f.incidente.unwrap_or(self.total + 1);
            f.incidente = Some(numero);
            let (_, gravidade, tecnica, titulo) = f.pior.unwrap_or(s).regra();
            let i = Incidente { numero, quem: f.quem, gravidade, tecnica, titulo, sinais: f.sinais, reacao, quando: f.primeiro };
            if novo {
                self.total += 1;
            }
            self.guardar(i);
        }
        reacao
    }

    /// Registra algo que não veio de um processo, como um arquivo examinado.
    pub fn avulso(&mut self, quem: Nome, s: Sinal, agora: u64) -> Incidente {
        let (_, gravidade, tecnica, titulo) = s.regra();
        let reacao = if s == Sinal::ArquivoPerigoso { Reacao::Quarentena } else { Reacao::Avisar };
        self.total += 1;
        let i = Incidente { numero: self.total, quem, gravidade, tecnica, titulo, sinais: 1, reacao, quando: agora };
        self.guardar(i);
        i
    }

    fn guardar(&mut self, i: Incidente) {
        let vaga = &mut self.incidentes[i.numero as usize % GUARDADOS];
        // Um incidente antigo que ainda recebe sinais não apaga um mais novo.
        if vaga.is_none_or(|v| v.numero <= i.numero) {
            *vaga = Some(i);
        }
    }

    /// Gavetas que o processo trocou há pouco e que podem ser devolvidas à versão anterior.
    pub fn trocadas(&self, processo: usize) -> impl Iterator<Item = usize> + '_ {
        self.fichas[processo].iter().flat_map(|f| f.trocas.iter().flatten().map(|(g, _)| *g))
    }

    /// Diz se o processo já causou um incidente.
    pub fn suspeito(&self, processo: usize) -> bool {
        self.fichas[processo].is_some_and(|f| f.incidente.is_some())
    }

    /// Incidentes guardados, do mais novo ao mais antigo.
    pub fn incidentes(&self) -> impl Iterator<Item = &Incidente> {
        (0..GUARDADOS as u32).filter_map(|n| {
            let numero = self.total.checked_sub(n).filter(|n| *n > 0)?;
            self.incidentes[numero as usize % GUARDADOS].as_ref().filter(|i| i.numero == numero)
        })
    }

    /// Quantos incidentes já houve.
    pub fn total(&self) -> u32 {
        self.total
    }
}

/// Diz se o conteúdo novo tem quase nada do antigo. Acrescentar, apagar um trecho ou editar no
/// meio preserva o começo ou o fim; cifrar tudo não preserva nada.
pub fn troca_radical(antes: &[u8], depois: &[u8]) -> bool {
    const PEQUENO: usize = 32;
    if antes.len() < PEQUENO {
        return false;
    }
    let comeco = antes.iter().zip(depois).take_while(|(a, b)| a == b).count();
    let fim = antes.iter().rev().zip(depois.iter().rev()).take_while(|(a, b)| a == b).count();
    comeco + fim < antes.len() / 10
}
