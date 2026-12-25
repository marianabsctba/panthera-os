//! Comandos do terminal: cada um roda em um processo novo, só com o acesso que o pedido cita.
//!
//! O terminal não tem acesso a documento nenhum, e só pode pedir um comando por Enter que a
//! pessoa apertou. Quem decide o acesso de cada comando é a tabela daqui.
use core::fmt::Write;

use abi::{comando, evento, programa};
use nucleo::{Direitos, Objeto};

use crate::cenario::{Frase, COMANDO};
use crate::memoria::Permissao;
use crate::mesa::*;
use crate::processo::{EmExecucao, Fim, Papel, Recusa, Sistema};

const CAPACIDADE: usize = 8192;

/// Resposta de um comando que o terminal ainda não leu.
pub struct Cano {
    dados: [u8; CAPACIDADE],
    inicio: usize,
    fim: usize,
}

impl Cano {
    pub const VAZIO: Self = Self { dados: [0; CAPACIDADE], inicio: 0, fim: 0 };

    /// Guarda o que couber e devolve quanto coube.
    fn por(&mut self, dados: &[u8]) -> usize {
        self.dados.copy_within(self.inicio..self.fim, 0);
        (self.inicio, self.fim) = (0, self.fim - self.inicio);
        let n = dados.len().min(CAPACIDADE - self.fim);
        self.dados[self.fim..self.fim + n].copy_from_slice(&dados[..n]);
        self.fim += n;
        n
    }

    fn tirar(&mut self, n: usize) -> &[u8] {
        let de = self.inicio;
        self.inicio = (de + n).min(self.fim);
        &self.dados[de..self.inicio]
    }
}

/// O que um comando pode alcançar, com a explicação que a pessoa lê antes da resposta.
struct Acesso {
    objetos: [Option<Objeto>; 2],
    so_uma_gaveta: bool,
    explicacao: &'static str,
}

fn acesso(id: u32) -> Option<Acesso> {
    const fn so(explicacao: &'static str, objetos: [Option<Objeto>; 2], so_uma_gaveta: bool) -> Acesso {
        Acesso { objetos, so_uma_gaveta, explicacao }
    }
    Some(match id {
        comando::FOLHAS | comando::PROCURAR => so("ler as folhas", [Some(GAVETAS_DO_TEXTO), None], false),
        comando::PLANILHAS => so("ler as planilhas", [Some(GAVETAS_DA_PLANILHA), None], false),
        comando::MOSTRAR_FOLHA => so("ler a folha", [Some(GAVETAS_DO_TEXTO), None], true),
        comando::MOSTRAR_PLANILHA => so("ler a planilha", [Some(GAVETAS_DA_PLANILHA), None], true),
        comando::EXPORTAR_FOLHA => so("pedir para exportar a folha", [Some(GAVETAS_DO_TEXTO), Some(SAIDA)], true),
        comando::EXPORTAR_PLANILHA => so("pedir para exportar a planilha", [Some(GAVETAS_DA_PLANILHA), Some(SAIDA)], true),
        comando::CALCULAR => so("nada", [None; 2], false),
        comando::SOLTAR => so("soltar os ataques de teste", [Some(LABORATORIO), Some(VIGIA)], false),
        comando::ALERTAS | comando::LAUDOS | comando::REGRAS | comando::PROCESSOS => so("ler os relatos do Vigia", [Some(VIGIA), None], false),
        comando::EXAMINAR => so("mostrar a pasta de exame", [Some(PASTA), None], false),
        comando::ABRIR => so("abrir um programa", [Some(LANCADOR), None], false),
        _ => return None,
    })
}

impl Sistema {
    pub fn executar_comando(&mut self, p: &mut EmExecucao, qual: u64, texto: u64) -> Result<u64, Recusa> {
        let mut pedido = [0; abi::MENSAGEM];
        if !p.mapa.copiar_de(texto, &mut pedido) {
            return Err(Recusa::Ponteiro);
        }
        let (id, n) = ((qual >> 32) as u32, (qual & 0xFFFF_FFFF) as usize);
        let a = acesso(id).filter(|a| !a.so_uma_gaveta || n < abi::GAVETAS_POR_PROGRAMA).ok_or(Recusa::Negado)?;
        let ocupado = self.processos.iter().flatten().any(|q| matches!(q.papel, Papel::Comando(_)));
        // Um terminal invadido não roda nada sozinho: precisa do Enter da pessoa a cada vez.
        if ocupado || !core::mem::take(&mut p.enter) {
            return Err(Recusa::Negado);
        }
        let c = self.novo_processo()?;
        let resposta = self.conceder(c, RESPOSTA, Direitos::ESCREVER)?;
        let mut handles = [0; 2];
        for (h, o) in handles.iter_mut().zip(a.objetos) {
            if let Some(o) = o {
                let gavetas = matches!(o, GAVETAS_DO_TEXTO | GAVETAS_DA_PLANILHA);
                *h = self.conceder(c, o, if gavetas { Direitos::LER } else { Direitos::ESCREVER })?;
            }
        }
        let argumentos = [resposta, handles[0], handles[1], id as u64, n as u64, 0];
        if self.carregar(c, Papel::Comando(id), &COMANDO, argumentos).is_err() {
            self.desistir(c);
            return Err(Recusa::Negado);
        }
        let novo = self.processos[c.0 as usize].as_mut().ok_or(Recusa::Negado)?;
        if a.so_uma_gaveta {
            let grupo = a.objetos[0].unwrap_or(GAVETAS_DO_TEXTO);
            novo.gaveta_unica = Some(inicio_das_gavetas(grupo) + n);
        }
        if novo.mapa.mapear_usuario(&mut self.quadros, abi::PEDIDO, 1, Permissao::Leitura, &pedido).is_err() {
            novo.condenado = true;
        }
        let mut aviso = Frase::<96>::nova();
        // O primeiro byte pede ao terminal uma cor discreta.
        let _ = write!(aviso, "\u{1}este comando pode: {}", a.explicacao);
        let _ = if a.so_uma_gaveta { writeln!(aviso, " {}", n + 1) } else { writeln!(aviso) };
        if let Some(m) = self.mesa.as_mut() {
            m.cano = Cano::VAZIO;
            m.cano.por(aviso.texto().as_bytes());
        }
        Ok(0)
    }

    pub fn ouvir_comando(&mut self, p: &mut EmExecucao, destino: u64, tamanho: u64) -> Result<u64, Recusa> {
        let tamanho = usize::try_from(tamanho).ok().filter(|t| *t <= abi::FICHA).ok_or(Recusa::Ponteiro)?;
        if !p.mapa.acessivel(destino, tamanho, true) {
            return Err(Recusa::Ponteiro);
        }
        let trecho = self.mesa.as_mut().ok_or(Recusa::Negado)?.cano.tirar(tamanho);
        p.mapa.copiar_para(destino, trecho);
        Ok(trecho.len() as u64)
    }

    pub fn dizer_ao_terminal(&mut self, p: &EmExecucao, origem: u64, tamanho: u64) -> Result<u64, Recusa> {
        let mut dados = [0; abi::MENSAGEM];
        let dados = usize::try_from(tamanho).ok().and_then(|t| dados.get_mut(..t)).ok_or(Recusa::Ponteiro)?;
        if !p.mapa.copiar_de(origem, dados) {
            return Err(Recusa::Ponteiro);
        }
        Ok(self.mesa.as_mut().ok_or(Recusa::Negado)?.cano.por(dados) as u64)
    }

    /// Conta ao terminal como o comando terminou.
    pub fn comando_terminou(&mut self, fim: Fim) {
        let codigo = match fim {
            Fim::Saiu(n) => n as u32,
            Fim::Vigia => 1000,
            Fim::TempoEsgotado => 1001,
            _ => 1002,
        };
        self.avisar_programa(programa::TERMINAL, [evento::COMANDO, codigo, 0, 0]);
    }
}
