//! Arquivos do Windows para examinar.
//!
//! O kernel só carrega os bytes até um processo sem acesso a nada, a cela, e confere o laudo que
//! volta. Ele nunca interpreta o arquivo.
use core::fmt::{self, Write};

use gaveta::{Gavetas, CAPACIDADE};
use nucleo::{Direitos, Processo};
use vigia::assinatura::PUBLICA;
use vigia::exame::{Laudo, Veredito, MAIOR};
use vigia::regras::{abrir_pacote, reler, Regras, MAIOR_PACOTE};
use vigia::{Nome, Sinal};

use crate::cenario::{Frase, CELA};
use crate::cpu::EntropiaCpu;
use crate::disco::{Armazem, Ide, BLOCO};
use crate::memoria::{Permissao, PAGINA};
use crate::mesa::{GAVETA_DAS_REGRAS, LAUDO};
use crate::processo::{EmExecucao, Espera, Fim, Papel, Recusa, Sistema};
use crate::serial::Serial;

const SETOR: usize = gaveta::SETOR;
/// Um setor de apresentação, completado até um bloco, e o conteúdo.
pub const SETORES_DE_VISITA: u32 = (BLOCO + MAIOR / SETOR) as u32;
const ARQUIVO: &[u8; 16] = b"PANTHERA VISITA1";
const PACOTE: &[u8; 16] = b"PANTHERA PACOTE1";
/// Só quem tem a chave secreta deste par consegue mandar regras.
static DONA: &[u8; PUBLICA] = include_bytes!("../../regras/chave-publica.bin");
const PULSOS_ENTRE_CONSULTAS: u64 = 100;
/// Blocos de 8 KB trazidos por vez, para a tela não parar.
const BLOCOS_POR_VEZ: usize = 4;
const GUARDADOS: usize = 8;

/// Não foi possível examinar.
const SEM_EXAME: u8 = 3;

struct Visita {
    numero: u64,
    nome: Nome,
    cela: Processo,
    tamanho: usize,
    lidos: usize,
    laudo: Option<Laudo>,
}

#[derive(Clone, Copy)]
struct Guardado {
    nome: Nome,
    veredito: u8,
    laudo: Option<Laudo>,
    motivo: &'static str,
    /// Versão das regras usadas no exame.
    regras: u32,
}

/// O que chegou do Windows.
struct Apresentacao {
    numero: u64,
    tamanho: usize,
    nome: Nome,
    pacote: bool,
}

pub struct Visitas {
    disco: Option<Ide>,
    ultima: u64,
    consultar_em: u64,
    atual: Option<Visita>,
    guardados: [Option<Guardado>; GUARDADOS],
    total: usize,
    /// Pacote de regras em uso, já conferido.
    pacote: [u8; MAIOR_PACOTE],
    do_pacote: usize,
}

impl Visitas {
    pub fn novas(disco: Option<Ide>) -> Self {
        Self { disco, ultima: 0, consultar_em: 0, atual: None, guardados: [None; GUARDADOS], total: 0, pacote: [0; MAIOR_PACOTE], do_pacote: 0 }
    }

    /// Regras em uso, além das que já vêm no sistema.
    pub fn regras(&self) -> Regras<'_> {
        reler(&self.pacote[..self.do_pacote]).1
    }

    /// Volta a usar as regras guardadas no disco cifrado, conferindo a assinatura outra vez.
    pub fn lembrar_regras(&mut self, g: &mut Gavetas<Armazem>) {
        let mut dados = [0; CAPACIDADE];
        let Ok(n @ 1..=MAIOR_PACOTE) = g.ler(GAVETA_DAS_REGRAS, &mut dados) else { return };
        match abrir_pacote(&dados[..n], DONA) {
            Ok(_) => {
                self.pacote[..n].copy_from_slice(&dados[..n]);
                self.do_pacote = n;
            }
            Err(e) => {
                let _ = writeln!(Serial, "VIGIA: regras guardadas recusadas: {e}");
            }
        }
    }

    pub fn total(&self) -> usize {
        self.total
    }

    /// Escreve um laudo, do mais novo ao mais antigo, com um campo por linha.
    pub fn descrever(&self, n: usize, f: &mut impl Write) -> fmt::Result {
        let guardado = self.total.checked_sub(n + 1).filter(|_| n < GUARDADOS);
        let Some(g) = guardado.and_then(|i| self.guardados[i % GUARDADOS].as_ref()) else { return Ok(()) };
        write!(f, "{}\n{}\n{}\n", g.veredito, g.nome.texto(), g.laudo.map_or("arquivo", |l| l.tipo.nome()))?;
        impressao(f, &g.laudo)?;
        f.write_char('\n')?;
        motivos(f, g, self.regras())
    }

    /// Lê a apresentação do próximo arquivo, se houver um novo.
    fn apresentacao(&mut self) -> Option<Apresentacao> {
        let mut bloco = [0; BLOCO * SETOR];
        self.disco.as_mut()?.ler_bloco(0, &mut bloco).ok()?;
        let numero = u64::from_le_bytes(*bloco[16..].first_chunk()?);
        let pacote = bloco[..16] == *PACOTE;
        if !pacote && bloco[..16] != *ARQUIVO || numero == self.ultima {
            return None;
        }
        let tamanho = u64::from_le_bytes(*bloco[24..].first_chunk()?);
        let nome = &bloco[33..33 + bloco[32] as usize];
        self.ultima = numero;
        let nome = Nome::novo(core::str::from_utf8(nome).unwrap_or("?"));
        Some(Apresentacao { numero, tamanho: usize::try_from(tamanho).unwrap_or(usize::MAX), nome, pacote })
    }

    /// Recebe um pacote de regras. Só troca as atuais se tudo estiver certo.
    fn receber_pacote(&mut self, tamanho: usize, gavetas: Option<&mut Gavetas<Armazem>>) -> Result<(), &'static str> {
        const ESPACO: usize = MAIOR_PACOTE.next_multiple_of(BLOCO * SETOR);
        let mut dados = [0; ESPACO];
        if tamanho > MAIOR_PACOTE {
            return Err("não é um pacote de regras");
        }
        let disco = self.disco.as_mut().ok_or("sem disco")?;
        let blocos = dados[..tamanho.next_multiple_of(BLOCO * SETOR)].as_chunks_mut().0;
        for (i, bloco) in blocos.iter_mut().enumerate() {
            disco.ler_bloco((BLOCO * (i + 1)) as u32, bloco).map_err(|_| "a leitura falhou")?;
        }
        let dados = &dados[..tamanho];
        let novas = abrir_pacote(dados, DONA)?;
        // Um pacote antigo é verdadeiro, mas traria de volta regras já superadas.
        if novas.versao <= self.regras().versao {
            return Err("não é mais novo que o atual");
        }
        // Sem guardar, o próximo boot aceitaria um pacote antigo.
        let gavetas = gavetas.ok_or("sem o disco cifrado, não há onde guardar")?;
        gavetas.gravar(GAVETA_DAS_REGRAS, dados, &mut EntropiaCpu::nova()).map_err(|_| "o disco falhou")?;
        self.pacote[..tamanho].copy_from_slice(dados);
        self.do_pacote = tamanho;
        Ok(())
    }
}

fn impressao(f: &mut impl Write, l: &Option<Laudo>) -> fmt::Result {
    match l {
        Some(l) => l.impressao.iter().try_for_each(|b| write!(f, "{b:02x}")),
        None => f.write_char('?'),
    }
}

fn motivos(f: &mut impl Write, g: &Guardado, regras: Regras) -> fmt::Result {
    f.write_str(g.motivo)?;
    let Some(l) = &g.laudo else { return Ok(()) };
    // Com outras regras em uso, a posição de cada uma mudou.
    let regras = if regras.versao == g.regras { regras } else { Regras::default() };
    let do_sistema = l.achados().map(|a| (a.texto(), a.tecnica()));
    for (i, (texto, tecnica)) in do_sistema.chain(l.acusaram(regras).map(|r| (r.texto, r.tecnica))).enumerate() {
        write!(f, "{}{texto} ({tecnica})", if i == 0 { "" } else { "; " })?;
    }
    Ok(())
}

impl Sistema {
    /// Traz um pouco do arquivo que está chegando, ou vê se há outro.
    pub fn receber_visita(&mut self) {
        let Some(m) = self.mesa.as_mut() else { return };
        let v = &mut m.visitas;
        if v.atual.is_some() {
            return self.trazer();
        }
        if v.disco.is_none() || self.pulsos < v.consultar_em {
            return;
        }
        v.consultar_em = self.pulsos + PULSOS_ENTRE_CONSULTAS;
        let Some(Apresentacao { numero, tamanho, nome, pacote }) = v.apresentacao() else { return };
        let regras = v.regras().versao;
        if pacote {
            let resultado = v.receber_pacote(tamanho, m.gavetas.as_mut().ok());
            let r = v.regras();
            let _ = match resultado {
                Ok(()) => writeln!(Serial, "VIGIA: regras versão {} aceitas, com {} regras", r.versao, r.iter().count()),
                Err(e) => writeln!(Serial, "VIGIA: pacote de regras recusado: {e}"),
            };
            if let Some(passagem) = m.saida.windows() {
                let (certo, motivo) = (resultado.is_ok() as u8, resultado.err().unwrap_or("aceito"));
                passagem.contar(format_args!("REGRAS\t{numero}\t{certo}\t{}\t{motivo}", r.versao));
            }
            return self.avisar_programa(abi::programa::VIGIA, [abi::evento::ALERTA, 0, 0, 0]);
        }
        if tamanho > MAIOR {
            return self.concluir(numero, Guardado { nome, veredito: SEM_EXAME, laudo: None, motivo: "passa de 8 MB", regras });
        }
        match self.preparar_cela(tamanho, nome) {
            Some(cela) => {
                if let Some(m) = self.mesa.as_mut() {
                    m.visitas.atual = Some(Visita { numero, nome, cela, tamanho, lidos: 0, laudo: None });
                }
            }
            None => self.concluir(numero, Guardado { nome, veredito: SEM_EXAME, laudo: None, motivo: "faltou memória", regras }),
        }
    }

    /// Cria o processo que vai examinar, ainda parado e sem o arquivo.
    fn preparar_cela(&mut self, tamanho: usize, nome: Nome) -> Option<Processo> {
        let p = self.novo_processo().ok()?;
        let montar = |s: &mut Self| -> Option<()> {
            let h = s.conceder(p, LAUDO, Direitos::ESCREVER).ok()?;
            let nome = nome.texto().as_bytes();
            let v = &s.mesa.as_ref()?.visitas;
            let mut copia = [0; MAIOR_PACOTE];
            let texto = reler(&v.pacote[..v.do_pacote]).0.as_bytes();
            let das_regras = texto.len();
            copia[..das_regras].copy_from_slice(texto);
            s.carregar(p, Papel::Cela, &CELA, [h, tamanho as u64, nome.len() as u64, das_regras as u64, 0, 0]).ok()?;
            let cela = s.processos[p.0 as usize].as_mut()?;
            cela.espera = Espera::Carga;
            // O nome fica na primeira página, e o conteúdo começa na segunda.
            let paginas = 1 + tamanho.div_ceil(PAGINA);
            let mapeou = cela.mapa.mapear_usuario(&mut s.quadros, abi::VISITA, paginas, Permissao::Escrita, nome);
            let mapeou = mapeou.and_then(|()| {
                let paginas = das_regras.div_ceil(PAGINA).max(1);
                cela.mapa.mapear_usuario(&mut s.quadros, abi::REGRAS, paginas, Permissao::Leitura, &copia[..das_regras])
            });
            cela.condenado = mapeou.is_err();
            mapeou.ok()
        };
        if montar(self).is_none() {
            if self.processos[p.0 as usize].is_none() {
                self.desistir(p);
            }
            return None;
        }
        Some(p)
    }

    fn trazer(&mut self) {
        let Some(v) = self.mesa.as_mut().map(|m| &mut m.visitas) else { return };
        let (Some(atual), Some(disco)) = (v.atual.as_mut(), v.disco.as_mut()) else { return };
        let Some(cela) = self.processos[atual.cela.0 as usize].as_mut() else { return };
        if !matches!(cela.espera, Espera::Carga) {
            return;
        }
        for _ in 0..BLOCOS_POR_VEZ {
            let falta = atual.tamanho - atual.lidos;
            if falta == 0 {
                cela.espera = Espera::Nada;
                return;
            }
            let mut bloco = [0; BLOCO * SETOR];
            let setor = (BLOCO + atual.lidos / SETOR) as u32;
            let n = falta.min(bloco.len());
            let destino = abi::VISITA + (PAGINA + atual.lidos) as u64;
            if disco.ler_bloco(setor, &mut bloco).is_err() || !cela.mapa.copiar_para(destino, &bloco[..n]) {
                cela.condenado = true;
                return;
            }
            atual.lidos += n;
        }
    }

    pub fn receber_laudo(&mut self, p: &EmExecucao, origem: u64) -> Result<u64, Recusa> {
        let mut bytes = [0; abi::LAUDO];
        if !p.mapa.copiar_de(origem, &mut bytes) {
            return Err(Recusa::Ponteiro);
        }
        let v = self.mesa.as_mut().map(|m| &mut m.visitas).ok_or(Recusa::Negado)?;
        let laudo = Laudo::de_bytes(&bytes, v.regras()).ok_or(Recusa::Negado)?;
        let atual = v.atual.as_mut().filter(|v| v.cela == p.id && v.laudo.is_none());
        atual.ok_or(Recusa::Negado)?.laudo = Some(laudo);
        Ok(0)
    }

    /// A cela terminou: com laudo, ou derrubada pelo arquivo.
    pub fn visita_terminou(&mut self, p: Processo, fim: Fim) {
        let Some(v) = self.mesa.as_mut().and_then(|m| m.visitas.atual.take()).filter(|v| v.cela == p) else { return };
        // Enquanto um arquivo é examinado, nenhum pacote entra: as regras ainda são as mesmas.
        let Some(regras) = self.mesa.as_ref().map(|m| m.visitas.regras()) else { return };
        let (veredito, motivo) = match (&v.laudo, fim) {
            (Some(l), _) => (l.veredito(regras) as u8, ""),
            (_, Fim::Encerrado) => (SEM_EXAME, "o arquivo mudou ou a leitura falhou"),
            // Arquivo que derruba quem o examina não merece ser aberto.
            _ => (Veredito::Perigoso as u8, "derrubou o examinador, que estava em uma cela sem saída"),
        };
        let regras = regras.versao;
        self.concluir(v.numero, Guardado { nome: v.nome, veredito, laudo: v.laudo, motivo, regras });
    }

    fn concluir(&mut self, numero: u64, g: Guardado) {
        let sinal = match g.veredito {
            1 => Some(Sinal::ArquivoSuspeito),
            2 => Some(Sinal::ArquivoPerigoso),
            _ => None,
        };
        if let Some(m) = self.mesa.as_mut() {
            m.visitas.guardados[m.visitas.total % GUARDADOS] = Some(g);
            m.visitas.total += 1;
            let (mut sha, mut porque) = (Frase::<64>::nova(), Frase::<{ abi::FICHA }>::nova());
            let _ = impressao(&mut sha, &g.laudo);
            let _ = motivos(&mut porque, &g, m.visitas.regras());
            if let Some(passagem) = m.saida.windows() {
                passagem.contar(format_args!("LAUDO\t{numero}\t{}\t{}\t{}", g.veredito, sha.texto(), porque.texto()));
            }
        }
        if let Some(s) = sinal {
            let incidente = self.vigia.avulso(g.nome, s, self.pulsos);
            self.alertar(&incidente, false);
        }
        // Mesmo sem perigo, quem está olhando quer saber que terminou.
        self.avisar_programa(abi::programa::VIGIA, [abi::evento::ALERTA, 0, 0, 0]);
    }
}

const _: () = assert!(abi::LAUDO == vigia::exame::LAUDO);
