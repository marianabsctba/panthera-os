//! O que a área de trabalho e os programas com janela podem pedir ao kernel.
//!
//! A área de trabalho também é um programa comum: vê as janelas, mas não as gavetas.
use core::fmt::Write;

use abi::{evento, programa};
use gaveta::som::{Som, BLOCO};
use gaveta::{Falha, Gavetas, CAPACIDADE};
use miragem::Tipo;
use nucleo::{Direitos, Erro, Objeto, Processo, Rotulo};
use vigia::{troca_radical, Incidente, Reacao, Sinal};

use crate::cenario::{self, Frase};
use crate::comando::Cano;
use crate::cpu::EntropiaCpu;
use crate::disco::{Armazem, Ide};
use crate::energia::{self, Botao};
use crate::entrada::Entrada;
use crate::gravacao::Estudio;
use crate::memoria::{Permissao, PAGINA};
use crate::processo::{EmExecucao, Espera, Fim, Papel, Programa, Recusa, Rumo, Sistema, MAX_PROCESSOS};
use crate::relogio;
use crate::saida::{Envio, Saida};
use crate::serial::Serial;
use crate::som::Placa;
use crate::uefi::Video;
use crate::visita::Visitas;
pub use crate::visita::SETORES_DE_VISITA;

pub const TELA: Objeto = Objeto(9);
pub const JANELAS: Objeto = Objeto(10);
pub const GAVETAS_DO_TEXTO: Objeto = Objeto(11);
pub const GAVETAS_DA_PLANILHA: Objeto = Objeto(12);
pub const LABORATORIO: Objeto = Objeto(13);
pub const SAIDA: Objeto = Objeto(14);
pub const GAVETAS_DE_TESTE: Objeto = Objeto(15);
pub const TERMINAL: Objeto = Objeto(16);
pub const RESPOSTA: Objeto = Objeto(17);
pub const LANCADOR: Objeto = Objeto(18);
pub const VIGIA: Objeto = Objeto(19);
pub const LAUDO: Objeto = Objeto(20);
pub const PASTA: Objeto = Objeto(21);
pub const VOZES: Objeto = Objeto(22);

/// Nomes que o terminal mostra em "processos".
const OBJETOS: [(Objeto, &str); 14] = [
    (TELA, "tela"),
    (JANELAS, "janela"),
    (GAVETAS_DO_TEXTO, "folhas"),
    (GAVETAS_DA_PLANILHA, "planilhas"),
    (LABORATORIO, "ataques de teste"),
    (SAIDA, "saida com clique"),
    (GAVETAS_DE_TESTE, "gavetas de teste"),
    (TERMINAL, "comandos"),
    (RESPOSTA, "resposta"),
    (LANCADOR, "abrir programas"),
    (VIGIA, "relatos do vigia"),
    (LAUDO, "laudo"),
    (PASTA, "pasta de exame"),
    (VOZES, "voz das folhas"),
];

/// Quantas vezes a área de trabalho pode cair antes de o sistema desistir dela.
const QUEDAS: u32 = 5;
const PULSOS_POR_CONSULTA_DA_HORA: u64 = 400;
const SEM_PRAZO: u64 = u64::MAX;

/// Ataques de teste soltos um depois do outro.
#[derive(Clone, Copy, Default)]
pub struct Briga {
    /// Próximo ataque da sequência, se houver.
    proximo: Option<u64>,
    pub correndo: bool,
    pub contidos: u32,
    pub escaparam: u32,
}

/// Recursos que só existem com a área de trabalho aberta.
pub struct Mesa {
    pub video: Video,
    entrada: Entrada,
    pub gavetas: Result<Gavetas<Armazem>, Falha>,
    pub saida: Saida,
    botao: Option<Botao>,
    processo: Option<Processo>,
    /// Janelas que a área de trabalho enxerga.
    anexos: [bool; MAX_PROCESSOS],
    quedas: u32,
    hora: (u32, u32),
    mostrou: bool,
    pub cano: Cano,
    pub briga: Briga,
    pub visitas: Visitas,
    pub estudio: Estudio,
}

impl Mesa {
    pub fn tem_anexo(&self, processo: usize) -> bool {
        self.anexos[processo]
    }
}

/// Toda janela reserva o tamanho da maior: mudar de tamanho não mexe na memória.
const PAGINAS_DA_JANELA: usize = (abi::LINHA * abi::MAIOR.1 as usize * 4).div_ceil(PAGINA);
const _: () = assert!(PAGINAS_DA_JANELA * PAGINA <= abi::PASSO as usize);

fn endereco_do_anexo(processo: usize) -> u64 {
    abi::ANEXOS + processo as u64 * abi::PASSO
}

fn programa(n: u64) -> Option<&'static Programa> {
    Some(match n {
        programa::TEXTO => &cenario::TEXTO,
        programa::PLANILHA => &cenario::PLANILHA,
        programa::CALCULADORA => &cenario::CALCULADORA,
        programa::TERMINAL => &cenario::TERMINAL,
        programa::VIGIA => &cenario::VIGIA,
        _ => return None,
    })
}

/// Separa largura e altura, que vêm juntas em um argumento.
fn par(n: u64) -> (u32, u32) {
    ((n >> 32) as u32, n as u32)
}

fn junto((l, a): (u32, u32)) -> u32 {
    l << 16 | a
}

fn cabe((l, a): (u32, u32), menor: (u32, u32)) -> bool {
    (menor.0..=abi::MAIOR.0).contains(&l) && (menor.1..=abi::MAIOR.1).contains(&a)
}

impl Sistema {
    /// Abre a área de trabalho e cuida dela até a máquina desligar.
    #[allow(clippy::too_many_arguments, reason = "chamada uma vez, com um argumento por aparelho")]
    pub fn abrir_mesa(
        &mut self,
        video: Video,
        entrada: Entrada,
        gavetas: Result<Gavetas<Armazem>, Falha>,
        saida: Saida,
        visitas: Option<Ide>,
        placa: Option<Placa>,
        botao: Option<Botao>,
    ) -> Result<(), Erro> {
        for (o, nome) in OBJETOS {
            self.criar_objeto(o, nome, Tipo::Comum, Rotulo::LIMPO, b"")?;
        }
        // Os invasores do boot já foram conferidos e não são novidade para a pessoa.
        self.vigia = vigia::Motor::novo();
        let mut visitas = Visitas::novas(visitas);
        let mut gavetas = gavetas;
        if let Ok(g) = gavetas.as_mut() {
            visitas.lembrar_regras(g);
        }
        self.mesa = Some(Mesa {
            video,
            entrada,
            gavetas,
            saida,
            botao,
            processo: None,
            anexos: [false; MAX_PROCESSOS],
            quedas: 0,
            hora: (0, 0),
            mostrou: false,
            cano: Cano::VAZIO,
            briga: Briga::default(),
            visitas,
            estudio: Estudio::novo(placa),
        });
        self.iniciar_mesa()?;
        let (mut consultado, mut hora_em) = (0, 0);
        loop {
            self.rodada();
            self.receber_visita();
            if self.pulsos != consultado {
                consultado = self.pulsos;
                self.colher_entrada();
                self.mexer_no_som();
            }
            if self.pulsos >= hora_em {
                hora_em = self.pulsos + PULSOS_POR_CONSULTA_DA_HORA;
                self.ver_hora();
            }
        }
    }

    fn iniciar_mesa(&mut self) -> Result<(), Erro> {
        let p = self.novo_processo()?;
        let h = self.conceder(p, TELA, Direitos::ESCREVER)?;
        let mesa = self.mesa.as_mut().ok_or(Erro::Desconhecido)?;
        let (largura, altura) = mesa.video.tamanho();
        mesa.processo = Some(p);
        let hora = mesa.hora;
        let com_disco = mesa.gavetas.is_ok() as u64;
        self.carregar(p, Papel::Mesa, &cenario::MESA, [h, largura as u64, altura as u64, com_disco, 0, 0])
            .map_err(|_| Erro::SemEspaco)?;
        let vaga = self.processos[p.0 as usize].as_mut().ok_or(Erro::Desconhecido)?;
        let paginas = (largura * altura * 4).div_ceil(PAGINA);
        vaga.mapa
            .mapear_usuario(&mut self.quadros, abi::TELA, paginas, Permissao::Escrita, &[])
            .map_err(|_| Erro::SemEspaco)?;
        vaga.fila.por([evento::HORA, hora.0, hora.1, 0]);
        // Depois de uma queda, os programas continuam abertos: a nova área os reencontra.
        for i in 0..MAX_PROCESSOS {
            let Some(q) = self.processos[i].take() else { continue };
            aviso_de_janela(&q).into_iter().for_each(|e| self.avisar_mesa(e));
            self.avisar_pedido(&q);
            self.processos[i] = Some(q);
        }
        Ok(())
    }

    pub fn avisar_mesa(&mut self, e: [u32; 4]) {
        let p = self.mesa.as_ref().and_then(|m| m.processo);
        if let Some(q) = p.and_then(|p| self.processos[p.0 as usize].as_mut()) {
            q.fila.por(e);
        }
    }

    /// Entrega um evento a um programa com janela, se ele estiver aberto.
    pub fn avisar_programa(&mut self, n: u64, e: [u32; 4]) {
        if let Some(q) = self.processos.iter_mut().flatten().find(|q| q.papel == Papel::Aplicativo(n)) {
            q.fila.por(e);
        }
    }

    fn colher_entrada(&mut self) {
        let Some(m) = self.mesa.as_mut() else { return };
        let destino = m.processo.and_then(|p| self.processos[p.0 as usize].as_mut());
        let Some(p) = destino else { return };
        m.entrada.colher(|e| p.fila.por(e));
    }

    fn ver_hora(&mut self) {
        let Some(m) = self.mesa.as_mut() else { return };
        if let Some(agora) = relogio::hora().filter(|h| *h != m.hora) {
            m.hora = agora;
            self.avisar_mesa([evento::HORA, agora.0, agora.1, 0]);
        }
    }

    /// Conta um incidente à pessoa e ao Windows, que pode repassá-lo ao Wazuh.
    pub fn alertar(&mut self, i: &Incidente, de_teste: bool) {
        let reacao = nome_da_reacao(i.reacao);
        let (quem, teste) = (i.quem, if de_teste { "teste" } else { "real" });
        if let Some(p) = self.mesa.as_mut().and_then(|m| m.saida.windows()) {
            p.contar(format_args!(
                "ALERTA\t{}\t{}\t{}\t{teste}\t{}\t{reacao}\t{}\t{}",
                i.numero, i.gravidade, i.tecnica, i.sinais, quem.texto(), i.titulo
            ));
        }
        let _ = writeln!(Serial, "VIGIA: {} ({}, {}). Reação: {reacao}.", i.titulo, quem.texto(), i.tecnica);
        if !de_teste {
            self.avisar_mesa([evento::ALERTA, i.numero, i.gravidade as u32, 0]);
        }
        self.avisar_programa(programa::VIGIA, [evento::ALERTA, i.numero, i.gravidade as u32, 0]);
    }

    /// Cuida do que sobra de um processo que terminou com a área de trabalho aberta.
    pub fn despedir(&mut self, p: &mut EmExecucao, fim: Fim, incidente: Option<Incidente>) {
        let i = p.id.0 as usize;
        self.parar_som_de(p.id);
        if let Some(incidente) = incidente {
            self.alertar(&incidente, matches!(p.papel, Papel::Invasor(_)));
        }
        match p.papel {
            Papel::Invasor(n) => {
                let (contido, miragem) = cenario::julgar(self, n, p.id);
                let visto = incidente.is_some();
                let certo = contido && miragem && visto && cenario::intacto(self) && self.documentos_intactos(n);
                self.contar_resultado(n, certo);
            }
            Papel::Aplicativo(n) => {
                let falhou = !matches!(fim, Fim::Saiu(abi::saida::CERTO) | Fim::Encerrado);
                if falhou {
                    let _ = writeln!(Serial, "programa {i} caiu: {fim:x?}");
                }
                if n == programa::TERMINAL {
                    let comandos = self.processos.iter_mut().flatten().filter(|q| matches!(q.papel, Papel::Comando(_)));
                    comandos.for_each(|q| q.condenado = true);
                }
                let Some(m) = self.mesa.as_mut() else { return };
                // A área de trabalho pode estar desenhando esta janela agora: a imagem passa a
                // ser dela, que a devolve quando souber que o programa terminou.
                if m.anexos[i] {
                    if let Some(mesa) = m.processo.and_then(|d| self.processos[d.0 as usize].as_mut()) {
                        mesa.mapa.herdar(&mut p.mapa, abi::SUPERFICIE, endereco_do_anexo(i), PAGINAS_DA_JANELA);
                    }
                }
                let como = if fim == Fim::Vigia { 2 } else { falhou as u32 };
                self.avisar_mesa([evento::TERMINOU, i as u32, como, 0]);
            }
            Papel::Comando(_) => self.comando_terminou(fim),
            Papel::Cela => self.visita_terminou(p.id, fim),
            Papel::Mesa => {
                let Some(m) = self.mesa.as_mut() else { return };
                m.processo = None;
                m.anexos = [false; MAX_PROCESSOS];
                m.quedas += 1;
                // Sem quem mostre o aviso, o microfone não fica ligado.
                self.parar_som(abi::motivo::PEDIDO);
                let Some(m) = self.mesa.as_mut() else { return };
                let _ = writeln!(Serial, "MESA: caiu ({fim:x?}). Levantando outra.");
                assert!(m.quedas <= QUEDAS, "a área de trabalho não para em pé");
                self.iniciar_mesa().expect("sem recursos para outra área de trabalho");
            }
            Papel::Prova => {}
        }
    }

    // Ataques de teste.

    fn comecar_briga(&mut self, n: u64) -> Result<(), Recusa> {
        let todos = n == abi::TODOS;
        let m = self.mesa.as_mut().ok_or(Recusa::Negado)?;
        if m.briga.correndo || !todos && n >= abi::ATAQUES as u64 {
            return Err(Recusa::Negado);
        }
        m.briga = Briga { proximo: todos.then_some(1), correndo: true, contidos: 0, escaparam: 0 };
        self.soltar(if todos { 0 } else { n });
        Ok(())
    }

    fn soltar(&mut self, n: u64) {
        self.esquecer_miragens();
        let solto = match n {
            abi::ataque::SEQUESTRAR => self.escrever_documentos().and_then(|()| cenario::soltar_com(self, n, GAVETAS_DE_TESTE)),
            abi::ataque::GRAMPEAR => cenario::soltar_com(self, n, VOZES),
            _ => cenario::soltar(self, n),
        };
        if let Err(motivo) = solto {
            let _ = writeln!(Serial, "ataque {n} não foi solto: {motivo}");
            // Sem disco, não há documentos para sequestrar: a prova fica de fora da conta.
            self.avisar_programa(programa::VIGIA, [evento::RESULTADO, n as u32, 2, 0]);
            self.proximo_ataque();
        }
    }

    fn contar_resultado(&mut self, n: u64, certo: bool) {
        self.avisar_programa(programa::VIGIA, [evento::RESULTADO, n as u32, certo as u32, 0]);
        if let Some(m) = self.mesa.as_mut() {
            if certo { m.briga.contidos += 1 } else { m.briga.escaparam += 1 }
        }
        self.proximo_ataque();
    }

    fn proximo_ataque(&mut self) {
        let Some(m) = self.mesa.as_mut() else { return };
        match m.briga.proximo.filter(|n| *n < abi::ATAQUES as u64) {
            Some(n) => {
                m.briga.proximo = Some(n + 1);
                self.soltar(n);
            }
            None => m.briga.correndo = false,
        }
    }

    /// Enche as gavetas de teste com documentos de mentira.
    fn escrever_documentos(&mut self) -> Result<(), &'static str> {
        let g = self.mesa.as_mut().and_then(|m| m.gavetas.as_mut().ok()).ok_or("sem disco")?;
        for n in 0..abi::GAVETAS_POR_PROGRAMA {
            let texto = documento_de_mentira(n);
            g.gravar(inicio_das_gavetas(GAVETAS_DE_TESTE) + n, texto.texto().as_bytes(), &mut EntropiaCpu::nova())
                .map_err(|_| "o disco falhou")?;
        }
        Ok(())
    }

    /// Depois do sequestro, tudo precisa ter voltado.
    fn documentos_intactos(&mut self, n: u64) -> bool {
        if n != abi::ataque::SEQUESTRAR {
            return true;
        }
        let Ok(g) = self.gavetas() else { return false };
        let mut dados = [0; CAPACIDADE];
        let certo = (0..abi::GAVETAS_POR_PROGRAMA).all(|n| {
            let lido = g.ler(inicio_das_gavetas(GAVETAS_DE_TESTE) + n, &mut dados);
            lido.is_ok_and(|t| dados[..t] == *documento_de_mentira(n).texto().as_bytes())
        });
        if !certo {
            let _ = writeln!(Serial, "[FALHOU] Um documento sequestrado não voltou");
        }
        certo
    }

    // Chamadas.

    pub fn chamada_da_mesa(&mut self, p: &mut EmExecucao, numero: u64, [a, b, c]: [u64; 3]) -> Result<Rumo, Recusa> {
        let id = p.id;
        let resposta = match numero {
            abi::JANELA => {
                self.autorizar(id, a, JANELAS)?;
                self.abrir_janela(p, par(b), par(c))?
            }
            abi::ATUALIZAR => {
                self.autorizar(id, a, JANELAS)?;
                let [tamanho, _] = p.janela.ok_or(Recusa::Negado)?;
                let (l, a) = par(b);
                let pintado = junto((l.min(tamanho.0), a.min(tamanho.1)));
                self.avisar_mesa([evento::ATUALIZOU, id.0 as u32, pintado, 0]);
                0
            }
            abi::EVENTO => {
                let tem_fila = p.janela.is_some() || matches!(p.papel, Papel::Mesa | Papel::Comando(_));
                if !tem_fila {
                    return Err(Recusa::Negado);
                }
                if !p.mapa.acessivel(a, 16, true) {
                    return Err(Recusa::Ponteiro);
                }
                let prazo = if b == SEM_PRAZO { b } else { self.pulsos.saturating_add(b) };
                p.espera = Espera::Evento { destino: a, prazo };
                return Ok(Rumo::PassarAVez);
            }
            abi::ABRIR => {
                let n = self.gaveta(p, a, b, Direitos::LER)?;
                let mut dados = [0; CAPACIDADE];
                match self.gavetas()?.ler(n, &mut dados) {
                    Ok(_) if !p.mapa.copiar_para(c, &dados) => return Err(Recusa::Ponteiro),
                    Ok(tamanho) => tamanho as u64,
                    Err(Falha::Adulterado) => {
                        let quem = vigia::Nome::novo(Frase::<32>::de(format_args!("gaveta {n}")).texto());
                        let incidente = self.vigia.avulso(quem, Sinal::DiscoAlterado, self.pulsos);
                        self.alertar(&incidente, false);
                        abi::ADULTERADA
                    }
                    Err(_) => return Err(Recusa::Negado),
                }
            }
            abi::GRAVAR => {
                let n = self.gaveta(p, a, b >> 32, Direitos::ESCREVER)?;
                let mut dados = [0; CAPACIDADE];
                let dados = dados.get_mut(..(b & 0xFFFF_FFFF) as usize).ok_or(Recusa::Ponteiro)?;
                if !p.mapa.copiar_de(c, dados) {
                    return Err(Recusa::Ponteiro);
                }
                self.gravar_vigiado(id, n, dados)?;
                0
            }
            abi::EXPORTAR => {
                self.autorizar(id, a, SAIDA)?;
                let (tipo, tamanho) = (b >> 32, (b & 0xFFFF_FFFF) as usize);
                let valido = matches!(tipo, abi::PDF | abi::CSV | abi::PDF_COM_VOZ)
                    && (1..=abi::EXPORTACAO_MAXIMA).contains(&tamanho);
                let tem_saida = self.mesa.as_ref().is_some_and(|m| !matches!(m.saida, Saida::Nenhuma));
                if !valido || !tem_saida {
                    return Err(Recusa::Negado);
                }
                if !p.mapa.acessivel(c, tamanho, false) {
                    return Err(Recusa::Ponteiro);
                }
                // Parado até a resposta: não há como trocar o conteúdo depois do "sim".
                if tipo == abi::PDF_COM_VOZ {
                    self.voz_do_pedido(p, c, tamanho)?;
                }
                p.espera = Espera::Pedido { tipo, origem: c, tamanho };
                self.avisar_pedido(p);
                return Ok(Rumo::PassarAVez);
            }
            abi::SOM => return self.chamada_do_som(p, a, b),
            abi::SOLTAR => {
                self.autorizar(id, a, LABORATORIO)?;
                self.comecar_briga(b)?;
                0
            }
            abi::DESCREVER => {
                self.autorizar(id, a, LABORATORIO)?;
                let texto = self.descrever(b).ok_or(Recusa::Negado)?;
                devolver_texto(p, c, texto.texto())?
            }
            abi::VIGIAR => {
                self.autorizar(id, a, VIGIA)?;
                let texto = self.relatar(b);
                devolver_texto(p, c, texto.texto())?
            }
            abi::MOSTRAR_PASTA => {
                self.autorizar(id, a, PASTA)?;
                let passagem = self.mesa.as_mut().and_then(|m| m.saida.windows());
                passagem.ok_or(Recusa::Negado)?.contar(format_args!("PASTA"));
                0
            }
            abi::EXECUTAR => {
                self.autorizar(id, a, TERMINAL)?;
                self.executar_comando(p, b, c)?
            }
            abi::OUVIR => {
                self.autorizar(id, a, TERMINAL)?;
                self.ouvir_comando(p, b, c)?
            }
            abi::DIZER => {
                self.autorizar(id, a, RESPOSTA)?;
                self.dizer_ao_terminal(p, b, c)?
            }
            abi::LAUDAR => {
                self.autorizar(id, a, LAUDO)?;
                self.receber_laudo(p, b)?
            }
            abi::INICIAR if self.tem(id, a, LANCADOR) => {
                self.autorizar(id, a, LANCADOR)?;
                self.iniciar_programa(b)?
            }
            _ => {
                self.autorizar(id, a, TELA)?;
                self.chamada_da_tela(p, numero, b, c)?
            }
        };
        p.contexto.rax = resposta;
        Ok(Rumo::Continuar)
    }

    /// Chamadas que só a área de trabalho pode fazer, já autorizadas.
    fn chamada_da_tela(&mut self, p: &mut EmExecucao, numero: u64, b: u64, c: u64) -> Result<u64, Recusa> {
        let i = usize::try_from(b).ok().filter(|i| *i < MAX_PROCESSOS).unwrap_or(0);
        match numero {
            abi::ANEXAR => {
                let alvo = self.processos[i].as_ref().filter(|q| q.janela.is_some()).ok_or(Recusa::Negado)?;
                let mesa = self.mesa.as_mut().ok_or(Recusa::Negado)?;
                if mesa.anexos[i] {
                    return Err(Recusa::Negado);
                }
                p.mapa
                    .emprestar(&mut self.quadros, &alvo.mapa, abi::SUPERFICIE, endereco_do_anexo(i), PAGINAS_DA_JANELA)
                    // Um empréstimo pela metade não tem conserto: recomeça com outra mesa.
                    .map_err(|_| Recusa::Fatal(Fim::Encerrado))?;
                mesa.anexos[i] = true;
                Ok(endereco_do_anexo(i))
            }
            abi::ENVIAR => {
                let mut bytes = [0; 16];
                if !p.mapa.copiar_de(c, &mut bytes) {
                    return Err(Recusa::Ponteiro);
                }
                let e = [0, 1, 2, 3].map(|i| u32::from_le_bytes(bytes.as_chunks::<4>().0[i]));
                let permitido = matches!(
                    e[0],
                    evento::TECLA | evento::CLIQUE | evento::RODA | evento::FECHAR | evento::MOVEU
                );
                let alvo = self.processos[i].as_mut().filter(|q| permitido && q.janela.is_some());
                let alvo = alvo.ok_or(Recusa::Negado)?;
                alvo.enter |= e[0] == evento::TECLA && e[1] == abi::tecla::ENTER;
                alvo.fila.por(e);
                Ok(0)
            }
            abi::REDIMENSIONAR => {
                let alvo = self.processos[i].as_mut().ok_or(Recusa::Negado)?;
                let [tamanho, menor] = alvo.janela.as_mut().ok_or(Recusa::Negado)?;
                if !cabe(par(c), *menor) {
                    return Err(Recusa::Negado);
                }
                *tamanho = par(c);
                alvo.fila.por([evento::TAMANHO, tamanho.0, tamanho.1, 0]);
                Ok(0)
            }
            abi::AGORA => Ok(self.pulsos),
            abi::MOSTRAR => self.mostrar_trecho(p, (b >> 32, b & 0xFFFF_FFFF), (c >> 32, c & 0xFFFF_FFFF)),
            abi::INICIAR => self.iniciar_programa(b),
            abi::ENCERRAR => {
                if let Some(q) = self.processos[i].as_mut() {
                    if !matches!(q.papel, Papel::Aplicativo(_)) {
                        return Err(Recusa::Negado);
                    }
                    q.condenado = true;
                } else if self.mesa.as_mut().is_some_and(|m| core::mem::take(&mut m.anexos[i])) {
                    p.mapa.descartar(&mut self.quadros, endereco_do_anexo(i), PAGINAS_DA_JANELA);
                }
                Ok(0)
            }
            abi::LIBERAR => {
                let q = self.processos[i].as_mut().ok_or(Recusa::Negado)?;
                let Espera::Pedido { tipo, origem, tamanho } = q.espera else { return Err(Recusa::Negado) };
                q.espera = Espera::Nada;
                let dono = q.id;
                let certo = match tipo {
                    _ if c != 1 => false,
                    abi::MICROFONE | abi::APAGAR_VOZ => self.atender_pedido_de_som(dono, tipo, origem as usize),
                    _ => self.mandar_arquivo(i, tipo, origem, tamanho).is_some(),
                };
                if let Some(q) = self.processos[i].as_mut() {
                    // Um "sim" que não deu certo não pode passar por um "não".
                    let no_pendrive = self.mesa.as_ref().is_some_and(|m| matches!(m.saida, Saida::Pendrive(_)));
                    q.contexto.rax = match certo {
                        true if no_pendrive && !matches!(tipo, abi::MICROFONE | abi::APAGAR_VOZ) => abi::NO_PENDRIVE,
                        true => 1,
                        false if c != 1 => 0,
                        false => abi::NEGADO,
                    };
                }
                Ok(certo as u64)
            }
            abi::DESLIGAR_MICROFONE => {
                self.parar_som(abi::motivo::PEDIDO);
                Ok(0)
            }
            abi::DESLIGAR => {
                let _ = writeln!(Serial, "MESA: desligando. Boa noite.");
                let m = self.mesa.as_mut().ok_or(Recusa::Negado)?;
                energia::desligar(m.botao, &mut m.video)
            }
            _ => Err(Recusa::Negado),
        }
    }

    /// Conta à área de trabalho o que um programa acabou de pedir.
    pub fn avisar_pedido(&mut self, p: &EmExecucao) {
        let voz = match p.espera {
            Espera::Pedido { tipo: abi::PDF_COM_VOZ, origem, tamanho } => {
                self.voz_do_pedido(p, origem, tamanho).map_or(0, |(_, som)| som.tamanho())
            }
            _ => 0,
        };
        if let Some([e, quem, tipo, tamanho]) = aviso_de_pedido(p) {
            self.avisar_mesa([e, quem, tipo, tamanho + voz as u32]);
        }
    }

    /// Confere o que vem antes de um PDF com voz: a posição do som e a gravação.
    fn voz_do_pedido(&mut self, p: &EmExecucao, origem: u64, tamanho: usize) -> Result<(usize, Som), Recusa> {
        let mut antes = [0; abi::PEDIDO_DE_VOZ];
        if !p.mapa.copiar_de(origem, &mut antes) {
            return Err(Recusa::Ponteiro);
        }
        let numero = |i: usize| u32::from_le_bytes([antes[i], antes[i + 1], antes[i + 2], antes[i + 3]]) as usize;
        let handle = numero(0) as u64 | (numero(4) as u64) << 32;
        self.autorizar(p.id, handle, VOZES)?;
        let posicao = numero(12);
        if tamanho < abi::PEDIDO_DE_VOZ || posicao > tamanho - abi::PEDIDO_DE_VOZ {
            return Err(Recusa::Negado);
        }
        let som = self.gavetas()?.abrir_som(numero(8)).ok().flatten();
        som.map(|s| (posicao, s)).ok_or(Recusa::Negado)
    }

    /// Tira do sistema o arquivo que a pessoa deixou sair. `None` se não deu.
    fn mandar_arquivo(&mut self, i: usize, tipo: u64, origem: u64, tamanho: usize) -> Option<()> {
        let q = self.processos[i].take()?;
        let voz = if tipo == abi::PDF_COM_VOZ { self.voz_do_pedido(&q, origem, tamanho).ok().map(Some) } else { Some(None) };
        let q = self.processos[i].insert(q);
        let voz = voz?;
        let m = self.mesa.as_mut()?;
        let mandar = |envio: &mut Envio, inicio: usize, fim: usize| {
            for n in (inicio..fim).step_by(256) {
                let mut bloco = [0; 256];
                let bloco = &mut bloco[..(fim - n).min(256)];
                q.mapa.copiar_de(origem + n as u64, bloco);
                envio.por(bloco);
            }
        };
        let Some((posicao, som)) = voz else {
            let mut envio = m.saida.enviar(tipo, tamanho)?;
            mandar(&mut envio, 0, tamanho);
            return envio.terminar(true);
        };
        let gavetas = m.gavetas.as_mut().ok()?;
        let (inicio, meio) = (abi::PEDIDO_DE_VOZ, abi::PEDIDO_DE_VOZ + posicao);
        let mut envio = m.saida.enviar(abi::PDF, tamanho - inicio + som.tamanho())?;
        mandar(&mut envio, inicio, meio);
        let mut bloco = [0; BLOCO];
        let mut inteiro = true;
        for n in 0..som.tamanho().div_ceil(BLOCO) {
            // Bloco adulterado vira silêncio, e o arquivo é descartado no fim.
            inteiro &= gavetas.ler_som(&som, n, &mut bloco).is_ok();
            envio.por(&bloco[..(som.tamanho() - n * BLOCO).min(BLOCO)]);
        }
        mandar(&mut envio, meio, tamanho);
        let saiu = envio.terminar(inteiro);
        if !inteiro {
            self.alertar_voz_mexida(som.numero());
        }
        saiu
    }

    fn abrir_janela(&mut self, p: &mut EmExecucao, tamanho: (u32, u32), menor: (u32, u32)) -> Result<u64, Recusa> {
        let Papel::Aplicativo(programa) = p.papel else { return Err(Recusa::Negado) };
        if !cabe(tamanho, menor) || !cabe(menor, (64, 64)) || p.janela.is_some() {
            return Err(Recusa::Negado);
        }
        p.mapa
            .mapear_usuario(&mut self.quadros, abi::SUPERFICIE, PAGINAS_DA_JANELA, Permissao::Escrita, &[])
            .map_err(|_| Recusa::Negado)?;
        p.janela = Some([tamanho, menor]);
        self.avisar_mesa([evento::JANELA, p.id.0 as u32 | (programa as u32) << 16, junto(tamanho), junto(menor)]);
        Ok(0)
    }

    fn mostrar_trecho(&mut self, p: &EmExecucao, (x, y): (u64, u64), (l, a): (u64, u64)) -> Result<u64, Recusa> {
        let mesa = self.mesa.as_mut().ok_or(Recusa::Negado)?;
        let (largura, altura) = mesa.video.tamanho();
        if x + l > largura as u64 || y + a > altura as u64 {
            return Err(Recusa::Negado);
        }
        let (x, l) = (x as usize, l as usize);
        for y in y as usize..(y + a) as usize {
            let origem = abi::TELA + ((y * largura + x) * 4) as u64;
            if !p.mapa.percorrer(origem, l, |n, pontos| mesa.video.mostrar_linha(x + n, y, pontos)) {
                return Err(Recusa::Ponteiro);
            }
        }
        if !mesa.mostrou {
            mesa.mostrou = true;
            let mouse = if mesa.entrada.tem_mouse() { "com" } else { "SEM" };
            let disco = match &mesa.gavetas {
                Ok(_) => "disco cifrado aberto",
                Err(Falha::ChaveErrada) => "disco com OUTRA CHAVE, intocado",
                Err(_) => "SEM disco: nada será salvo",
            };
            let _ = writeln!(Serial, "MESA: aberta, {mouse} mouse, {disco}, {} quadros livres", self.quadros.livres());
        }
        Ok(0)
    }

    fn iniciar_programa(&mut self, n: u64) -> Result<u64, Recusa> {
        let programa = programa(n).ok_or(Recusa::Negado)?;
        let papel = Papel::Aplicativo(n);
        // Um de cada: dois abertos disputariam as mesmas gavetas.
        if self.processos.iter().flatten().any(|q| q.papel == papel) {
            return Err(Recusa::Negado);
        }
        let p = self.novo_processo()?;
        let ler_e_escrever = Direitos::LER.mais(Direitos::ESCREVER);
        let mut dar = |o| self.conceder(p, o, if o == GAVETAS_DO_TEXTO || o == GAVETAS_DA_PLANILHA { ler_e_escrever } else { Direitos::ESCREVER });
        let janela = dar(JANELAS)?;
        let extras = match n {
            programa::TEXTO => [dar(GAVETAS_DO_TEXTO)?, dar(SAIDA)?, dar(VOZES)?],
            programa::PLANILHA => [dar(GAVETAS_DA_PLANILHA)?, dar(SAIDA)?, 0],
            programa::TERMINAL => [dar(TERMINAL)?, 0, 0],
            programa::VIGIA => [dar(LABORATORIO)?, dar(VIGIA)?, dar(PASTA)?],
            _ => [0; 3],
        };
        if let Err(e) = self.carregar(p, papel, programa, [janela, extras[0], extras[1], extras[2], 0, 0]) {
            let _ = writeln!(Serial, "programa {n} não abriu: {e:?}");
            self.desistir(p);
            return Err(Recusa::Negado);
        }
        Ok(p.0 as u64)
    }

    /// Número real de uma gaveta. Cada programa só alcança as suas.
    fn gaveta(&mut self, p: &EmExecucao, h: u64, n: u64, d: Direitos) -> Result<usize, Recusa> {
        let n = usize::try_from(n).ok().filter(|n| *n < abi::GAVETAS_POR_PROGRAMA).ok_or(Recusa::Negado)?;
        let grupos = [GAVETAS_DO_TEXTO, GAVETAS_DA_PLANILHA, GAVETAS_DE_TESTE];
        let grupo = grupos.into_iter().find(|o| self.tem(p.id, h, *o)).unwrap_or(GAVETAS_DO_TEXTO);
        self.autorizar_com(p.id, h, grupo, d)?;
        let n = inicio_das_gavetas(grupo) + n;
        if p.gaveta_unica.is_some_and(|unica| unica != n) {
            self.notar(p.id, Sinal::AcessoNegado);
            return Err(Recusa::Negado);
        }
        Ok(n)
    }

    fn gavetas(&mut self) -> Result<&mut Gavetas<Armazem>, Recusa> {
        self.mesa.as_mut().and_then(|m| m.gavetas.as_mut().ok()).ok_or(Recusa::Negado)
    }

    /// Grava uma gaveta, a menos que o Vigia reconheça um sequestro de documentos. Nesse caso,
    /// as gavetas já trocadas voltam à versão anterior.
    fn gravar_vigiado(&mut self, p: Processo, n: usize, dados: &[u8]) -> Result<(), Recusa> {
        let mut antes = [0; CAPACIDADE];
        let tamanho = self.gavetas()?.ler(n, &mut antes).unwrap_or(0);
        let i = p.0 as usize;
        if troca_radical(&antes[..tamanho], dados)
            && self.vigia.sinal(i, Sinal::TrocaRadical(n), self.pulsos) == Reacao::Desfazer
        {
            self.sentenca = true;
            let mut trocadas = [None; 8];
            trocadas.iter_mut().zip(self.vigia.trocadas(i).filter(|g| *g != n)).for_each(|(v, g)| *v = Some(g));
            for g in trocadas.into_iter().flatten() {
                let voltou = self.gavetas()?.restaurar(g, &mut EntropiaCpu::nova()).is_ok();
                let _ = writeln!(Serial, "VIGIA: gaveta {g} {}", if voltou { "voltou ao que era" } else { "NÃO VOLTOU" });
            }
            return Err(Recusa::Negado);
        }
        self.gavetas()?.gravar(n, dados, &mut EntropiaCpu::nova()).map_err(|_| Recusa::Negado)
    }

    fn descrever(&self, n: u64) -> Option<Frase<{ abi::MENSAGEM }>> {
        let n = usize::try_from(n).ok()?;
        let mut f = Frase::nova();
        let _ = match n.checked_sub(abi::ATAQUES) {
            None => {
                let (_, nome, _, deboche) = &cenario::ataques()[n];
                write!(f, "{nome}\n{deboche}")
            }
            Some(i) => {
                let (pensou, aconteceu) = self.passeio.as_ref()?.get(i)?;
                write!(f, "{}\n{}", pensou.texto(), aconteceu.texto())
            }
        };
        Some(f)
    }

    /// Texto de [`abi::VIGIAR`], com um campo por linha. Vazio se não houver nada na posição.
    fn relatar(&self, pergunta: u64) -> Frase<{ abi::FICHA }> {
        let (mut f, n) = (Frase::nova(), (pergunta & 0xFFFF_FFFF) as usize);
        let Some(m) = &self.mesa else { return f };
        let _ = match pergunta & !0xFFFF_FFFF {
            abi::assunto::RESUMO => {
                let b = &m.briga;
                let (total, exames) = (self.vigia.total(), m.visitas.total());
                let r = m.visitas.regras();
                write!(
                    f, "{total}\n{exames}\n{}\n{}\n{}\n{}\n{}\n{}",
                    b.contidos, b.escaparam, b.correndo as u8, r.versao, r.data, r.iter().count()
                )
            }
            abi::assunto::INCIDENTE => match self.vigia.incidentes().nth(n) {
                Some(i) => write!(
                    f, "{}\n{}\n{}\n{}\n{}\n{}\n{}\n{}",
                    i.numero, i.gravidade, i.tecnica, i.quem.texto(), i.titulo, i.sinais, nome_da_reacao(i.reacao),
                    (self.pulsos - i.quando) / 200
                ),
                None => Ok(()),
            },
            abi::assunto::LAUDO => m.visitas.descrever(n, &mut f),
            abi::assunto::PROCESSO => match self.processos.get(n).and_then(|q| q.as_ref()) {
                Some(q) => {
                    let _ = writeln!(f, "{}", q.papel.nome());
                    self.acessos(q.id).enumerate().try_for_each(|(i, (nome, d))| {
                        let so_ler = if d == Direitos::LER { " (so ler)" } else { "" };
                        write!(f, "{}{}{so_ler}", if i == 0 { "" } else { ", " }, nome.texto())
                    })
                }
                None => Ok(()),
            },
            _ => Ok(()),
        };
        f
    }
}

fn nome_da_reacao(r: Reacao) -> &'static str {
    match r {
        Reacao::Nada => "o kernel já tinha barrado",
        Reacao::Avisar => "avisei você",
        Reacao::Quarentena => "mandei para a quarentena",
        Reacao::Encerrar => "encerrei o programa",
        Reacao::Desfazer => "encerrei e desfiz o estrago",
    }
}

fn devolver_texto(p: &mut EmExecucao, destino: u64, texto: &str) -> Result<u64, Recusa> {
    if p.mapa.copiar_para(destino, texto.as_bytes()) { Ok(texto.len() as u64) } else { Err(Recusa::Ponteiro) }
}

pub fn inicio_das_gavetas(grupo: Objeto) -> usize {
    abi::GAVETAS_POR_PROGRAMA * match grupo {
        GAVETAS_DO_TEXTO => 0,
        GAVETAS_DA_PLANILHA => 1,
        _ => 2,
    }
}

/// Depois das gavetas dos programas: nenhum deles alcança esta.
pub const GAVETA_DAS_REGRAS: usize = 3 * abi::GAVETAS_POR_PROGRAMA;
const _: () = assert!(CAPACIDADE == abi::GAVETA && GAVETA_DAS_REGRAS < gaveta::som::GAVETA_DOS_SONS);

fn documento_de_mentira(n: usize) -> Frase<96> {
    Frase::de(format_args!("Documento de mentira {n}: aqui estaria a foto do pavê da família, sem cópia nenhuma."))
}

fn aviso_de_janela(q: &EmExecucao) -> Option<[u32; 4]> {
    let Papel::Aplicativo(programa) = q.papel else { return None };
    let [tamanho, menor] = q.janela?;
    Some([evento::JANELA, q.id.0 as u32 | (programa as u32) << 16, junto(tamanho), junto(menor)])
}

fn aviso_de_pedido(q: &EmExecucao) -> Option<[u32; 4]> {
    let Espera::Pedido { tipo, tamanho, .. } = q.espera else { return None };
    Some([evento::PEDIDO, q.id.0 as u32, tipo as u32, tamanho as u32])
}
