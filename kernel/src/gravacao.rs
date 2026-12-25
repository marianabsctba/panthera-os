//! Gravar e ouvir a voz de cada folha.
//!
//! O programa pede, mas nunca vê o som: do microfone ele vai direto para o disco cifrado, e do
//! disco para o alto-falante ou para o PDF. Só a resposta da pessoa, na pergunta do sistema, liga
//! o microfone, e ele nunca fica ligado sem o aviso na tela.
use core::fmt::Write;

use abi::{evento, motivo, som};
use gaveta::som::{Som, BLOCO, MAIOR_SOM};
use gaveta::{Falha, Gavetas};
use nucleo::Processo;
use vigia::Sinal;

use crate::cenario::Frase;
use crate::cpu::EntropiaCpu;
use crate::disco::Armazem;
use crate::mesa::VOZES;
use crate::processo::{EmExecucao, Espera, Recusa, Rumo, Sistema};
use crate::serial::Serial;
use crate::som::{Canal, Placa, AMOSTRAS};

const _: () = assert!(gaveta::som::SONS == abi::GAVETAS_POR_PROGRAMA && MAIOR_SOM < abi::ADULTERADA as usize);
/// Blocos entre dois avisos do volume: cerca de 0,2 s.
const BLOCOS_POR_AVISO: usize = 3;

enum Uso {
    Nada,
    Gravando { dono: Processo, som: Som, maior: i16, avisados: usize },
    Tocando { dono: Processo, som: Som, proximo: usize, usados: usize, tocados: usize, avisados: usize },
}

/// A placa e o que ela está fazendo.
pub struct Estudio {
    placa: Option<Placa>,
    uso: Uso,
    /// Som ainda não gravado, ou ainda não tocado.
    balde: [u8; BLOCO],
    no_balde: usize,
    /// Blocos vindos do microfone, para avisar de tempos em tempos.
    blocos: usize,
}

impl Estudio {
    pub fn novo(placa: Option<Placa>) -> Self {
        Self { placa, uso: Uso::Nada, balde: [0; BLOCO], no_balde: 0, blocos: 0 }
    }

    /// Desliga a placa, esquece a chave da gravação e limpa a memória usada.
    fn calar(&mut self) {
        if let Some(p) = self.placa.as_mut() {
            p.parar();
        }
        self.uso = Uso::Nada;
        self.balde.fill(0);
        (self.no_balde, self.blocos) = (0, 0);
    }

    /// Leva ao disco o que está no balde.
    fn despejar(&mut self, gavetas: &mut Gavetas<Armazem>) -> Result<(), Falha> {
        let Uso::Gravando { som, .. } = &mut self.uso else { return Ok(()) };
        if self.no_balde == 0 {
            return Ok(());
        }
        let feito = gavetas.juntar_som(som, &self.balde[..self.no_balde], &mut EntropiaCpu::nova());
        self.balde.fill(0);
        self.no_balde = 0;
        feito
    }
}

impl Sistema {
    pub fn chamada_do_som(&mut self, p: &mut EmExecucao, h: u64, pedido: u64) -> Result<Rumo, Recusa> {
        self.autorizar(p.id, h, VOZES)?;
        let (acao, n) = (pedido >> 32, (pedido & 0xFFFF_FFFF) as usize);
        if n >= abi::GAVETAS_POR_PROGRAMA {
            return Err(Recusa::Negado);
        }
        // Sem janela não há a quem perguntar, nem de quem seja o som que toca.
        if acao != som::TAMANHO && p.janela.is_none() {
            self.notar(p.id, Sinal::AcessoNegado);
            return Err(Recusa::Negado);
        }
        let m = self.mesa.as_mut().ok_or(Recusa::Negado)?;
        let g = m.gavetas.as_mut().map_err(|_| Recusa::Negado)?;
        let tamanho = match g.abrir_som(n) {
            Ok(som) => som.map_or(0, |s| s.tamanho() as u64),
            Err(Falha::Adulterado) => abi::ADULTERADA,
            Err(_) => return Err(Recusa::Negado),
        };
        let livre = m.estudio.placa.is_some() && matches!(m.estudio.uso, Uso::Nada);
        p.contexto.rax = match acao {
            som::TAMANHO => tamanho,
            som::GRAVAR if livre && tamanho == 0 => {
                p.espera = Espera::Pedido { tipo: abi::MICROFONE, origem: n as u64, tamanho: 0 };
                self.avisar_pedido(p);
                return Ok(Rumo::PassarAVez);
            }
            som::APAGAR if livre && tamanho != 0 => {
                p.espera = Espera::Pedido { tipo: abi::APAGAR_VOZ, origem: n as u64, tamanho: tamanho as usize };
                self.avisar_pedido(p);
                return Ok(Rumo::PassarAVez);
            }
            som::OUVIR if livre && tamanho != 0 && tamanho != abi::ADULTERADA => {
                self.comecar_a_tocar(p.id, n)?;
                // O dono está no meio desta chamada: se já parou, a notícia vai na resposta.
                if self.dono_do_som().is_some() { 0 } else { abi::ADULTERADA }
            }
            som::PARAR if self.dono_do_som() == Some(p.id) => {
                self.parar_som(motivo::PEDIDO) as u64
            }
            _ => return Err(Recusa::Negado),
        };
        Ok(Rumo::Continuar)
    }

    /// Cumpre um pedido de som que a pessoa aceitou. Devolve se deu certo.
    pub fn atender_pedido_de_som(&mut self, dono: Processo, tipo: u64, n: usize) -> bool {
        let Some(m) = self.mesa.as_mut() else { return false };
        let (Ok(g), Uso::Nada) = (m.gavetas.as_mut(), &m.estudio.uso) else { return false };
        if tipo == abi::APAGAR_VOZ {
            return g.apagar_som(n, &mut EntropiaCpu::nova()).is_ok();
        }
        let (Ok(som), Some(placa)) = (g.novo_som(n, &mut EntropiaCpu::nova()), m.estudio.placa.as_mut()) else { return false };
        if !placa.ligar(Canal::Microfone, self.pulsos) {
            return false;
        }
        m.estudio.uso = Uso::Gravando { dono, som, maior: 0, avisados: usize::MAX };
        let _ = writeln!(Serial, "SOM: microfone ligado, com autorização");
        true
    }

    fn comecar_a_tocar(&mut self, dono: Processo, n: usize) -> Result<(), Recusa> {
        let m = self.mesa.as_mut().ok_or(Recusa::Negado)?;
        let g = m.gavetas.as_mut().map_err(|_| Recusa::Negado)?;
        let som = g.abrir_som(n).ok().flatten().ok_or(Recusa::Negado)?;
        let placa = m.estudio.placa.as_mut().ok_or(Recusa::Negado)?;
        if !placa.ligar(Canal::AltoFalante, self.pulsos) {
            return Err(Recusa::Negado);
        }
        m.estudio.uso = Uso::Tocando { dono, som, proximo: 0, usados: 0, tocados: 0, avisados: 0 };
        self.encher_alto_falante();
        if let Some(p) = self.mesa.as_ref().and_then(|m| m.estudio.placa.as_ref()).filter(|p| !p.parada()) {
            p.andar();
        }
        Ok(())
    }

    fn dono_do_som(&self) -> Option<Processo> {
        match self.mesa.as_ref()?.estudio.uso {
            Uso::Nada => None,
            Uso::Gravando { dono, .. } | Uso::Tocando { dono, .. } => Some(dono),
        }
    }

    /// Para o som de um processo que terminou.
    pub fn parar_som_de(&mut self, p: Processo) {
        if self.dono_do_som() == Some(p) {
            self.parar_som(motivo::PEDIDO);
        }
    }

    /// Para o que estiver tocando ou gravando, e guarda o que foi dito até agora. Devolve o motivo
    /// que o dono do som deve conhecer.
    pub fn parar_som(&mut self, motivo: u32) -> u32 {
        let Some(m) = self.mesa.as_mut() else { return motivo };
        let mut motivo = motivo;
        let e = &mut m.estudio;
        let mut mexida = None;
        let (dono, segundos, gravava) = match &e.uso {
            Uso::Nada => return motivo,
            Uso::Gravando { dono, som, maior, .. } => {
                let bytes = som.tamanho() + e.no_balde;
                if *maior == 0 && bytes > 0 && matches!(motivo, motivo::PEDIDO | motivo::CHEIO) {
                    motivo = motivo::SILENCIO;
                }
                (*dono, voz::segundos(bytes), true)
            }
            Uso::Tocando { dono, som, .. } => {
                mexida = (motivo == motivo::ADULTERADA).then_some(som.numero());
                (*dono, 0, false)
            }
        };
        if gravava && m.gavetas.as_mut().map_or(true, |g| e.despejar(g).is_err()) {
            motivo = motivo::DISCO;
        }
        e.calar();
        if gravava {
            let _ = writeln!(Serial, "SOM: microfone desligado, {segundos} s gravados");
            self.avisar_mesa([evento::MICROFONE, segundos as u32, 0, 0]);
        } else {
            let _ = writeln!(Serial, "SOM: alto-falante desligado");
        }
        if let Some(q) = self.processos[dono.0 as usize].as_mut().filter(|q| q.id == dono) {
            q.fila.por([evento::SOM, som::PARADO, segundos as u32, motivo]);
        }
        if let Some(n) = mexida {
            self.alertar_voz_mexida(n);
        }
        motivo
    }

    /// Conta ao Vigia que alguém alterou uma gravação por fora.
    pub fn alertar_voz_mexida(&mut self, n: usize) {
        let quem = vigia::Nome::novo(Frase::<32>::de(format_args!("voz da folha {}", n + 1)).texto());
        let incidente = self.vigia.avulso(quem, Sinal::DiscoAlterado, self.pulsos);
        self.alertar(&incidente, false);
    }

    /// Chamada a cada pulso: leva o som de um lado para o outro.
    pub fn mexer_no_som(&mut self) {
        match self.mesa.as_ref().map(|m| &m.estudio.uso) {
            Some(Uso::Gravando { .. }) => self.colher_microfone(),
            Some(Uso::Tocando { .. }) => self.encher_alto_falante(),
            _ => {}
        }
    }

    fn colher_microfone(&mut self) {
        let agora = self.pulsos;
        let mut amostras = [0; AMOSTRAS];
        loop {
            let Some(m) = self.mesa.as_mut() else { return };
            let (e, Ok(g)) = (&mut m.estudio, m.gavetas.as_mut()) else { return };
            let Some(placa) = e.placa.as_mut() else { return };
            if !placa.colher(&mut amostras, agora) {
                if placa.sumiu(agora) {
                    self.parar_som(motivo::PLACA);
                }
                break;
            }
            if option_env!("PANTHERA_TOM").is_some() {
                tom_de_teste(&mut amostras, e.blocos);
            }
            let pico = amostras.iter().map(|a| a.saturating_abs()).max().unwrap_or(0);
            if let Uso::Gravando { maior, .. } = &mut e.uso {
                *maior = pico.max(*maior);
            }
            let mut cheio = false;
            for a in amostras {
                e.balde[e.no_balde] = voz::comprimir(a);
                e.no_balde += 1;
                if e.no_balde == BLOCO {
                    if e.despejar(g).is_err() {
                        self.parar_som(motivo::DISCO);
                        return;
                    }
                    cheio = matches!(&e.uso, Uso::Gravando { som, .. } if som.cheio());
                    if cheio {
                        break;
                    }
                }
            }
            let Uso::Gravando { dono, som, avisados, .. } = &mut e.uso else { return };
            let (dono, segundos) = (*dono, voz::segundos(som.tamanho() + e.no_balde));
            let mudou = core::mem::replace(avisados, segundos) != segundos;
            e.blocos += 1;
            if cheio {
                self.parar_som(motivo::CHEIO);
                return;
            }
            if e.blocos.is_multiple_of(BLOCOS_POR_AVISO) {
                // A raiz aproxima o medidor de como se ouve o volume.
                let volume = (pico as u32 * 2).isqrt().min(255);
                self.avisar_mesa([evento::MICROFONE, segundos as u32, volume, 1]);
            }
            if mudou {
                self.contar_som(dono, som::GRAVANDO, segundos as u32);
            }
        }
        amostras.fill(0);
        core::hint::black_box(&amostras);
    }

    fn encher_alto_falante(&mut self) {
        let agora = self.pulsos;
        let mut fim = None;
        let mut aviso = None;
        if let Some((e, Ok(g))) = self.mesa.as_mut().map(|m| (&mut m.estudio, m.gavetas.as_mut())) {
            let (Some(placa), Uso::Tocando { dono, som, proximo, usados, tocados, avisados }) = (e.placa.as_mut(), &mut e.uso) else { return };
            while fim.is_none() && placa.cabe() {
                if *usados == e.no_balde {
                    *usados = 0;
                    match g.ler_som(som, *proximo, &mut e.balde) {
                        Ok(n) => (e.no_balde, *proximo) = (n, *proximo + 1),
                        Err(_) => {
                            e.no_balde = 0;
                            fim = Some(motivo::ADULTERADA);
                        }
                    }
                    if e.no_balde == 0 {
                        break;
                    }
                }
                let mut amostras = [0; AMOSTRAS];
                let resto = &e.balde[*usados..e.no_balde];
                let n = resto.len().min(AMOSTRAS);
                amostras.iter_mut().zip(resto).for_each(|(a, b)| *a = voz::expandir(*b));
                *usados += n;
                *tocados += n;
                placa.tocar(&amostras, agora);
            }
            let segundos = voz::segundos(tocados.saturating_sub(placa.na_fila() * AMOSTRAS));
            if segundos != *avisados {
                *avisados = segundos;
                aviso = Some((*dono, segundos as u32));
            }
            if fim.is_none() {
                fim = if e.no_balde == 0 && placa.calou() {
                    Some(motivo::PEDIDO)
                } else if placa.sumiu(agora) {
                    Some(motivo::PLACA)
                } else {
                    None
                };
            }
        }
        if let Some((dono, segundos)) = aviso {
            self.contar_som(dono, som::TOCANDO, segundos);
        }
        if let Some(motivo) = fim {
            self.parar_som(motivo);
        }
    }

    fn contar_som(&mut self, dono: Processo, estado: u32, segundos: u32) {
        if let Some(q) = self.processos[dono.0 as usize].as_mut() {
            q.fila.por([evento::SOM, estado, segundos, 0]);
        }
    }
}

/// Uma nota no lugar do microfone, para testar sem gravar ninguém. Só existe quando o sistema é
/// compilado com a variável `PANTHERA_TOM`.
fn tom_de_teste(amostras: &mut [i16; AMOSTRAS], bloco: usize) {
    const PERIODO: usize = 32;
    for (i, a) in amostras.iter_mut().enumerate() {
        let t = ((bloco * AMOSTRAS + i) % PERIODO) as i16;
        // Triângulo de 500 Hz.
        *a = ((t - 16).abs() - 8) * 1500;
    }
}
