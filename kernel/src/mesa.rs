//! O que a área de trabalho e os programas com janela podem pedir ao kernel.
//!
//! A área de trabalho também é um programa comum: vê as janelas, mas não as gavetas.
use core::fmt::Write;

use abi::{evento, programa};
use gaveta::{Falha, Gavetas, CAPACIDADE};
use miragem::Tipo;
use nucleo::{Direitos, Erro, Objeto, Processo, Rotulo};

use crate::cenario::{self, Frase};
use crate::cpu::{desligar, EntropiaCpu};
use crate::disco::Ide;
use crate::entrada::Entrada;
use crate::memoria::{Permissao, PAGINA};
use crate::processo::{EmExecucao, Espera, Fim, Papel, Programa, Recusa, Rumo, Sistema, MAX_PROCESSOS};
use crate::relogio;
use crate::serial::{Passagem, Serial};
use crate::uefi::Video;

const TELA: Objeto = Objeto(9);
const JANELAS: Objeto = Objeto(10);
const GAVETAS_DO_TEXTO: Objeto = Objeto(11);
const GAVETAS_DA_PLANILHA: Objeto = Objeto(12);
const LABORATORIO: Objeto = Objeto(13);
const SAIDA: Objeto = Objeto(14);

/// Quantas vezes a área de trabalho pode cair antes de o sistema desistir dela.
const QUEDAS: u32 = 5;
const PULSOS_POR_CONSULTA_DA_HORA: u64 = 400;
const SEM_PRAZO: u64 = u64::MAX;

/// Recursos que só existem com a área de trabalho aberta.
pub struct Mesa {
    video: Video,
    entrada: Entrada,
    gavetas: Result<Gavetas<Ide>, Falha>,
    passagem: Option<Passagem>,
    processo: Option<Processo>,
    /// Páginas de cada janela que a área de trabalho enxerga.
    anexos: [Option<usize>; MAX_PROCESSOS],
    quedas: u32,
    hora: (u32, u32),
    mostrou: bool,
}

impl Mesa {
    pub fn tem_anexo(&self, processo: usize) -> bool {
        self.anexos[processo].is_some()
    }
}

fn paginas_da_janela((largura, altura): (u32, u32)) -> usize {
    (largura as usize * altura as usize * 4).div_ceil(PAGINA)
}

fn endereco_do_anexo(processo: usize) -> u64 {
    abi::ANEXOS + processo as u64 * abi::PASSO
}

fn programa(n: u64) -> Option<&'static Programa> {
    Some(match n {
        programa::TEXTO => &cenario::TEXTO,
        programa::PLANILHA => &cenario::PLANILHA,
        programa::CALCULADORA => &cenario::CALCULADORA,
        programa::SEGURANCA => &cenario::SEGURANCA,
        _ => return None,
    })
}

impl Sistema {
    /// Abre a área de trabalho e cuida dela até a máquina desligar.
    pub fn abrir_mesa(
        &mut self,
        video: Video,
        entrada: Entrada,
        gavetas: Result<Gavetas<Ide>, Falha>,
        passagem: Option<Passagem>,
    ) -> Result<(), Erro> {
        for o in [TELA, JANELAS, GAVETAS_DO_TEXTO, GAVETAS_DA_PLANILHA, LABORATORIO, SAIDA] {
            self.criar_objeto(o, "", Tipo::Comum, Rotulo::LIMPO, b"")?;
        }
        self.mesa = Some(Mesa {
            video,
            entrada,
            gavetas,
            passagem,
            processo: None,
            anexos: [None; MAX_PROCESSOS],
            quedas: 0,
            hora: (0, 0),
            mostrou: false,
        });
        self.iniciar_mesa()?;
        let (mut consultado, mut hora_em) = (0, 0);
        loop {
            self.rodada();
            if self.pulsos != consultado {
                consultado = self.pulsos;
                self.colher_entrada();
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
            if let Some((aviso, pedido)) = self.processos[i].as_ref().and_then(|q| Some((aviso_de_janela(q)?, aviso_de_pedido(q)))) {
                self.avisar_mesa(aviso);
                pedido.into_iter().for_each(|e| self.avisar_mesa(e));
            }
        }
        Ok(())
    }

    fn avisar_mesa(&mut self, e: [u32; 4]) {
        let p = self.mesa.as_ref().and_then(|m| m.processo);
        if let Some(q) = p.and_then(|p| self.processos[p.0 as usize].as_mut()) {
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

    /// Cuida do que sobra de um processo que terminou com a área de trabalho aberta.
    pub fn despedir(&mut self, p: &mut EmExecucao, fim: Fim) {
        let i = p.id.0 as usize;
        match p.papel {
            Papel::Invasor(n) => {
                let (contido, miragem) = cenario::julgar(self, n, p.id);
                let certo = contido && miragem && cenario::intacto(self);
                let painel = Papel::Aplicativo(programa::SEGURANCA);
                if let Some(q) = self.processos.iter_mut().flatten().find(|q| q.papel == painel) {
                    q.fila.por([evento::RESULTADO, n as u32, certo as u32, 0]);
                }
            }
            Papel::Aplicativo(_) => {
                let falhou = !matches!(fim, Fim::Saiu(abi::saida::CERTO) | Fim::Encerrado);
                if falhou {
                    let _ = writeln!(Serial, "programa {i} caiu: {fim:x?}");
                }
                let Some(m) = self.mesa.as_mut() else { return };
                // A área de trabalho pode estar desenhando esta janela agora: a imagem passa a
                // ser dela, que a devolve quando souber que o programa terminou.
                if let Some(paginas) = m.anexos[i] {
                    if let Some(mesa) = m.processo.and_then(|d| self.processos[d.0 as usize].as_mut()) {
                        mesa.mapa.herdar(&mut p.mapa, abi::SUPERFICIE, endereco_do_anexo(i), paginas);
                    }
                }
                self.avisar_mesa([evento::TERMINOU, i as u32, falhou as u32, 0]);
            }
            Papel::Mesa => {
                let Some(m) = self.mesa.as_mut() else { return };
                m.processo = None;
                m.anexos = [None; MAX_PROCESSOS];
                m.quedas += 1;
                let _ = writeln!(Serial, "MESA: caiu ({fim:x?}). Levantando outra.");
                assert!(m.quedas <= QUEDAS, "a área de trabalho não para em pé");
                self.iniciar_mesa().expect("sem recursos para outra área de trabalho");
            }
            Papel::Prova => {}
        }
    }

    pub fn chamada_da_mesa(&mut self, p: &mut EmExecucao, numero: u64, [a, b, c]: [u64; 3]) -> Result<Rumo, Recusa> {
        let id = p.id;
        let resposta = match numero {
            abi::JANELA => {
                self.autorizar(id, a, JANELAS)?;
                self.abrir_janela(p, b, c)?
            }
            abi::ATUALIZAR => {
                self.autorizar(id, a, JANELAS)?;
                p.janela.ok_or(Recusa::Negado)?;
                self.avisar_mesa([evento::ATUALIZOU, id.0 as u32, 0, 0]);
                0
            }
            abi::EVENTO => {
                let tem_fila = p.papel == Papel::Mesa || p.janela.is_some();
                if !tem_fila || !p.mapa.acessivel(a, 16, true) {
                    return Err(Recusa::Negado);
                }
                let prazo = if b == SEM_PRAZO { b } else { self.pulsos.saturating_add(b) };
                p.espera = Espera::Evento { destino: a, prazo };
                return Ok(Rumo::PassarAVez);
            }
            abi::ABRIR => {
                let n = self.gaveta(id, a, b)?;
                let mut dados = [0; CAPACIDADE];
                match self.gavetas()?.ler(n, &mut dados) {
                    Ok(tamanho) if p.mapa.copiar_para(c, &dados) => tamanho as u64,
                    Err(Falha::Adulterado) => abi::ADULTERADA,
                    _ => return Err(Recusa::Negado),
                }
            }
            abi::GRAVAR => {
                let n = self.gaveta(id, a, b >> 32)?;
                let mut dados = [0; CAPACIDADE];
                let dados = dados.get_mut(..(b & 0xFFFF_FFFF) as usize).ok_or(Recusa::Negado)?;
                if !p.mapa.copiar_de(c, dados) {
                    return Err(Recusa::Negado);
                }
                self.gavetas()?.gravar(n, dados, &mut EntropiaCpu::nova()).map_err(|_| Recusa::Negado)?;
                0
            }
            abi::EXPORTAR => {
                self.autorizar(id, a, SAIDA)?;
                let (tipo, tamanho) = (b >> 32, (b & 0xFFFF_FFFF) as usize);
                let valido = matches!(tipo, abi::PDF | abi::CSV) && (1..=abi::EXPORTACAO_MAXIMA).contains(&tamanho);
                let tem_passagem = self.mesa.as_ref().is_some_and(|m| m.passagem.is_some());
                if !valido || !tem_passagem || !p.mapa.acessivel(c, tamanho, false) {
                    return Err(Recusa::Negado);
                }
                // Parado até a resposta: não há como trocar o conteúdo depois do "sim".
                p.espera = Espera::Exportacao { tipo, origem: c, tamanho };
                aviso_de_pedido(p).into_iter().for_each(|e| self.avisar_mesa(e));
                return Ok(Rumo::PassarAVez);
            }
            abi::SOLTAR => {
                self.autorizar(id, a, LABORATORIO)?;
                if b >= abi::ATAQUES as u64 {
                    return Err(Recusa::Negado);
                }
                self.esquecer_miragens();
                cenario::soltar(self, b).map_err(|_| Recusa::Negado)?;
                0
            }
            abi::DESCREVER => {
                self.autorizar(id, a, LABORATORIO)?;
                let texto = self.descrever(b).ok_or(Recusa::Negado)?;
                if !p.mapa.copiar_para(c, texto.texto().as_bytes()) {
                    return Err(Recusa::Negado);
                }
                texto.texto().len() as u64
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
                let alvo = self.processos[i].as_ref().ok_or(Recusa::Negado)?;
                let paginas = paginas_da_janela(alvo.janela.ok_or(Recusa::Negado)?);
                let mesa = self.mesa.as_mut().ok_or(Recusa::Negado)?;
                if mesa.anexos[i].is_some() {
                    return Err(Recusa::Negado);
                }
                p.mapa
                    .emprestar(&mut self.quadros, &alvo.mapa, abi::SUPERFICIE, endereco_do_anexo(i), paginas)
                    // Um empréstimo pela metade não tem conserto: recomeça com outra mesa.
                    .map_err(|_| Recusa::Fatal(Fim::Encerrado))?;
                mesa.anexos[i] = Some(paginas);
                Ok(endereco_do_anexo(i))
            }
            abi::ENVIAR => {
                let mut bytes = [0; 16];
                if !p.mapa.copiar_de(c, &mut bytes) {
                    return Err(Recusa::Negado);
                }
                let e = [0, 1, 2, 3].map(|i| u32::from_le_bytes(bytes.as_chunks::<4>().0[i]));
                let permitido = matches!(e[0], evento::TECLA | evento::CLIQUE | evento::RODA | evento::FECHAR);
                let alvo = self.processos[i].as_mut().filter(|q| permitido && q.janela.is_some());
                alvo.ok_or(Recusa::Negado)?.fila.por(e);
                Ok(0)
            }
            abi::MOSTRAR => self.mostrar_trecho(p, (b >> 32, b & 0xFFFF_FFFF), (c >> 32, c & 0xFFFF_FFFF)),
            abi::INICIAR => self.iniciar_programa(b),
            abi::ENCERRAR => {
                if let Some(q) = self.processos[i].as_mut() {
                    if !matches!(q.papel, Papel::Aplicativo(_)) {
                        return Err(Recusa::Negado);
                    }
                    q.condenado = true;
                } else if let Some(paginas) = self.mesa.as_mut().and_then(|m| m.anexos[i].take()) {
                    p.mapa.descartar(&mut self.quadros, endereco_do_anexo(i), paginas);
                }
                Ok(0)
            }
            abi::LIBERAR => {
                let q = self.processos[i].as_mut().ok_or(Recusa::Negado)?;
                let Espera::Exportacao { tipo, origem, tamanho } = q.espera else { return Err(Recusa::Negado) };
                let passagem = self.mesa.as_mut().and_then(|m| m.passagem.as_mut());
                if let (1, Some(passagem)) = (c, passagem) {
                    let mapa = &q.mapa;
                    let blocos = (0..tamanho).step_by(256).flat_map(|inicio| {
                        let mut bloco = [0; 256];
                        let n = (tamanho - inicio).min(256);
                        mapa.copiar_de(origem + inicio as u64, &mut bloco[..n]);
                        bloco.into_iter().take(n)
                    });
                    passagem.enviar(tipo, blocos, tamanho);
                }
                q.contexto.rax = (c == 1) as u64;
                q.espera = Espera::Nada;
                Ok(0)
            }
            abi::DESLIGAR => {
                let _ = writeln!(Serial, "MESA: desligando. Boa noite.");
                desligar()
            }
            _ => Err(Recusa::Negado),
        }
    }

    fn abrir_janela(&mut self, p: &mut EmExecucao, largura: u64, altura: u64) -> Result<u64, Recusa> {
        let Papel::Aplicativo(programa) = p.papel else { return Err(Recusa::Negado) };
        let (maior_l, maior_a) = abi::JANELA_MAXIMA;
        let cabe = (64..=maior_l as u64).contains(&largura) && (64..=maior_a as u64).contains(&altura);
        if !cabe || p.janela.is_some() {
            return Err(Recusa::Negado);
        }
        let tamanho = (largura as u32, altura as u32);
        p.mapa
            .mapear_usuario(&mut self.quadros, abi::SUPERFICIE, paginas_da_janela(tamanho), Permissao::Escrita, &[])
            .map_err(|_| Recusa::Negado)?;
        p.janela = Some(tamanho);
        self.avisar_mesa([evento::JANELA, p.id.0 as u32, programa as u32, tamanho.0 << 16 | tamanho.1]);
        Ok(0)
    }

    fn mostrar_trecho(&mut self, p: &EmExecucao, (x, y): (u64, u64), (l, a): (u64, u64)) -> Result<u64, Recusa> {
        const PEDACO: usize = 256;
        let mesa = self.mesa.as_mut().ok_or(Recusa::Negado)?;
        let (largura, altura) = mesa.video.tamanho();
        if x + l > largura as u64 || y + a > altura as u64 {
            return Err(Recusa::Negado);
        }
        for y in y as usize..(y + a) as usize {
            for x0 in (x as usize..(x + l) as usize).step_by(PEDACO) {
                let n = PEDACO.min((x + l) as usize - x0);
                let mut bytes = [0; PEDACO * 4];
                let origem = abi::TELA + ((y * largura + x0) * 4) as u64;
                if !p.mapa.copiar_de(origem, &mut bytes[..n * 4]) {
                    return Err(Recusa::Negado);
                }
                let mut pontos = [0; PEDACO];
                for (ponto, b) in pontos.iter_mut().zip(bytes.as_chunks::<4>().0) {
                    *ponto = u32::from_le_bytes(*b);
                }
                mesa.video.mostrar_linha(x0, y, &pontos[..n]);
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
        let mut dar = |o| self.conceder(p, o, Direitos::ESCREVER);
        let janela = dar(JANELAS)?;
        let (extra, saida) = match n {
            programa::TEXTO => (dar(GAVETAS_DO_TEXTO)?, dar(SAIDA)?),
            programa::PLANILHA => (dar(GAVETAS_DA_PLANILHA)?, dar(SAIDA)?),
            programa::SEGURANCA => (dar(LABORATORIO)?, 0),
            _ => (0, 0),
        };
        if let Err(e) = self.carregar(p, papel, programa, [janela, extra, saida, 0, 0, 0]) {
            let _ = writeln!(Serial, "programa {n} não abriu: {e:?}");
            self.desistir(p);
            return Err(Recusa::Negado);
        }
        Ok(p.0 as u64)
    }

    /// Número real de uma gaveta. Cada programa só alcança as suas.
    fn gaveta(&mut self, p: Processo, h: u64, n: u64) -> Result<usize, Recusa> {
        let n = usize::try_from(n).ok().filter(|n| *n < abi::GAVETAS_POR_PROGRAMA).ok_or(Recusa::Negado)?;
        if self.autorizar(p, h, GAVETAS_DO_TEXTO).is_ok() {
            Ok(n)
        } else {
            self.autorizar(p, h, GAVETAS_DA_PLANILHA).map(|()| abi::GAVETAS_POR_PROGRAMA + n)
        }
    }

    fn gavetas(&mut self) -> Result<&mut Gavetas<Ide>, Recusa> {
        self.mesa.as_mut().and_then(|m| m.gavetas.as_mut().ok()).ok_or(Recusa::Negado)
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
}

const _: () = assert!(CAPACIDADE == abi::GAVETA && 2 * abi::GAVETAS_POR_PROGRAMA <= gaveta::GAVETAS);

fn aviso_de_janela(q: &EmExecucao) -> Option<[u32; 4]> {
    let Papel::Aplicativo(programa) = q.papel else { return None };
    let (l, a) = q.janela?;
    Some([evento::JANELA, q.id.0 as u32, programa as u32, l << 16 | a])
}

fn aviso_de_pedido(q: &EmExecucao) -> Option<[u32; 4]> {
    let Espera::Exportacao { tipo, tamanho, .. } = q.espera else { return None };
    Some([evento::PEDIDO, q.id.0 as u32, tipo as u32, tamanho as u32])
}
