//! Editor de texto: salva sozinho no disco cifrado e exporta PDF sem metadados.
#![no_std]
#![no_main]

use escritorio::saida::{Frase, Saida};
use escritorio::texto::{linhas, Linha, Texto, TITULO};
use escritorio::pdf;
use programas::desenho::*;
use programas::janela::*;
use programas::*;

const LISTA: i32 = 240;
const TOPO: i32 = 56;
const RODAPE: i32 = 36;
/// Folga entre a borda do papel e o texto.
const RECUO: i32 = 56;
const PAPEL_MAIOR: i32 = 860;
const ITEM: i32 = 50;
const PAPEL: u32 = 0xFFF9FC;
const TINTA: u32 = 0x24121D;
const MARCADO: u32 = 0xFFC4E4;
const MEXERAM_NA_VOZ: &str = "Alguém alterou esta gravação por fora. Não vou confiar nela.";
/// Salva depois de cerca de um segundo sem digitar.
const PAUSA: u64 = 200;

const B_TITULO: Ret = Ret(LISTA + 16, 11, 90, 34);
const B_DESFAZER: Ret = Ret(LISTA + 114, 11, 110, 34);
const B_VOZ: Ret = Ret(LISTA + 240, 11, 132, 34);
const B_APAGAR: Ret = Ret(LISTA + 380, 11, 108, 34);

static DOCUMENTO: Unico<Texto> = Unico::novo(Texto::novo());
static GAVETA_LIDA: Unico<[u8; GAVETA]> = Unico::novo([0; GAVETA]);
static ARQUIVO: Unico<[u8; EXPORTACAO_MAXIMA]> = Unico::novo([0; EXPORTACAO_MAXIMA]);

/// A gravação da folha aberta.
#[derive(Clone, Copy, PartialEq, Eq)]
enum Voz {
    Nenhuma,
    /// Bytes gravados.
    Pronta(usize),
    /// Gravando ou tocando, há tantos segundos.
    Gravando(u32),
    Tocando(u32),
    Adulterada,
}

#[derive(Clone, Copy, PartialEq, Eq)]
enum Estado {
    Salvo,
    Mudou,
    Falhou,
    Adulterado,
}

struct Editor {
    janela: Janela,
    gavetas: u64,
    saida: u64,
    doc: &'static mut Texto,
    lida: &'static mut [u8; GAVETA],
    arquivo: &'static mut [u8; EXPORTACAO_MAXIMA],
    nomes: [Frase<40>; GAVETAS_POR_PROGRAMA],
    atual: usize,
    estado: Estado,
    /// Quanto a folha foi rolada, em pontos.
    rolagem: i32,
    recado: &'static str,
    /// Copiado, só dentro deste programa.
    copiado: usize,
    /// O último clique foi no papel.
    selecionando: bool,
    vozes: u64,
    voz: Voz,
    /// Escreveu algo desde o último segundo de som.
    digitou: bool,
}

#[no_mangle]
extern "sysv64" fn efi_main(janela: u64, gavetas: u64, saida: u64, vozes: u64) -> ! {
    let mut e = Editor {
        janela: Janela::abrir(janela, (1180, 800), (900, 480)),
        gavetas,
        saida,
        doc: DOCUMENTO.tomar(),
        lida: GAVETA_LIDA.tomar(),
        arquivo: ARQUIVO.tomar(),
        nomes: [Frase::nova(); GAVETAS_POR_PROGRAMA],
        atual: 0,
        estado: Estado::Salvo,
        rolagem: 0,
        recado: "",
        copiado: 0,
        selecionando: false,
        vozes,
        voz: Voz::Nenhuma,
        digitou: false,
    };
    for i in 0..GAVETAS_POR_PROGRAMA {
        e.nomes[i] = match abrir_gaveta(gavetas, i, e.lida) {
            Gaveta::Texto(t) => nome(t),
            Gaveta::Adulterada => Frase::de(format_args!("(mexeram aqui)")),
            Gaveta::SemDisco => nome(""),
        };
    }
    e.abrir(0);
    loop {
        e.pintar();
        let prazo = (e.estado == Estado::Mudou).then_some(PAUSA);
        let mut evento = e.janela.esperar(prazo);
        // Quem digita rápido não espera o desenho: junta as teclas que já chegaram.
        for vez in 0.. {
            let tecla = matches!(evento, Evento::Tecla { .. });
            e.evento(evento);
            if !tecla || vez == 16 {
                break;
            }
            evento = match e.janela.esperar(Some(0)) {
                Evento::Nada => break,
                outro => outro,
            };
        }
    }
}

/// O nome do documento é a primeira linha dele.
fn nome(texto: &str) -> Frase<40> {
    let linha = texto.lines().map(|l| l.trim_start_matches(TITULO).trim()).find(|l| !l.is_empty());
    let mut f = Frase::nova();
    for c in linha.unwrap_or("Folha em branco").chars() {
        if COMUM.medir(f.texto()) > LISTA - 66 || !f.letra(c) {
            break;
        }
    }
    f
}

fn fonte(titulo: bool) -> &'static Fonte {
    if titulo { &GRANDE } else { &COMUM }
}

fn medir(c: char, titulo: bool) -> usize {
    fonte(titulo).letra(c) as usize
}

impl Editor {
    /// Área onde o papel aparece.
    fn folha(&self) -> Ret {
        let (l, a) = self.janela.tamanho();
        let largura = (l - LISTA - 48).min(PAPEL_MAIOR);
        Ret(LISTA + (l - LISTA - largura) / 2, TOPO, largura, a - TOPO - RODAPE)
    }

    fn medida(&self) -> usize {
        (self.folha().2 - 2 * RECUO) as usize
    }

    fn b_pdf(&self) -> Ret {
        Ret(self.janela.tamanho().0 - 156, 11, 140, 34)
    }

    fn abrir(&mut self, n: usize) {
        self.atual = n;
        self.rolagem = 0;
        self.recado = "";
        (self.estado, self.copiado) = (Estado::Salvo, self.copiado);
        match abrir_gaveta(self.gavetas, n, self.lida) {
            Gaveta::Texto(t) => self.doc.abrir(t),
            Gaveta::Adulterada => {
                self.doc.abrir("");
                self.estado = Estado::Adulterado;
            }
            Gaveta::SemDisco => {
                self.doc.abrir("");
                self.recado = "Sem disco: o que você escrever aqui some ao fechar.";
            }
        }
        self.lida.fill(0);
        self.ver_voz();
    }

    fn pedir_som(&self, acao: u64) -> u64 {
        chamar(SOM, self.vozes, acao << 32 | self.atual as u64, 0)
    }

    fn ver_voz(&mut self) {
        self.voz = match self.pedir_som(som::TAMANHO) {
            0 | NEGADO => Voz::Nenhuma,
            ADULTERADA => Voz::Adulterada,
            bytes => Voz::Pronta(bytes as usize),
        };
    }

    /// Para a gravação ou a reprodução da folha aberta. O aviso de que parou vem depois.
    fn calar(&mut self) {
        if matches!(self.voz, Voz::Gravando(_) | Voz::Tocando(_)) {
            let motivo = self.pedir_som(som::PARAR);
            self.ver_voz();
            self.contar_motivo(motivo as u32);
        }
    }

    fn contar_motivo(&mut self, motivo: u32) {
        self.recado = match motivo {
            motivo::CHEIO => "Três minutos é o máximo por folha. O que você disse está guardado.",
            motivo::PLACA => "O microfone ou o alto-falante não respondeu.",
            motivo::SILENCIO => "Só veio silêncio. Veja se o Windows deixa aplicativos usarem o microfone.",
            motivo::DISCO => "O disco falhou, e parte da gravação pode ter se perdido.",
            motivo::ADULTERADA => MEXERAM_NA_VOZ,
            _ => return,
        };
    }

    fn som(&mut self, estado: u32, segundos: u32, motivo: u32) {
        // Com som, chega um aviso por segundo, e a pausa que faz salvar nunca se completa.
        if !core::mem::take(&mut self.digitou) && self.estado == Estado::Mudou {
            self.salvar();
        }
        match (estado, self.voz) {
            (som::GRAVANDO, Voz::Gravando(_)) => self.voz = Voz::Gravando(segundos),
            (som::TOCANDO, Voz::Tocando(_)) => self.voz = Voz::Tocando(segundos),
            (som::PARADO, _) => {
                self.ver_voz();
                self.contar_motivo(motivo);
            }
            // Aviso atrasado de uma gravação que já parou.
            _ => {}
        }
    }

    /// Botão da voz: grava, toca ou para, conforme o momento.
    fn clique_na_voz(&mut self) {
        self.recado = "";
        match self.voz {
            Voz::Nenhuma => match self.pedir_som(som::GRAVAR) {
                1 => self.voz = Voz::Gravando(0),
                0 => self.recado = "Microfone continua desligado. Seu segredo com a pantera está a salvo.",
                _ => self.recado = "Não consegui ligar o microfone. Sem placa de som ou sem disco, não dá.",
            },
            Voz::Pronta(_) => match self.pedir_som(som::OUVIR) {
                0 => self.voz = Voz::Tocando(0),
                ADULTERADA => self.recado = MEXERAM_NA_VOZ,
                _ => self.recado = "O alto-falante não respondeu.",
            },
            Voz::Gravando(_) | Voz::Tocando(_) => self.calar(),
            Voz::Adulterada => self.recado = MEXERAM_NA_VOZ,
        }
    }

    fn apagar_voz(&mut self) {
        self.recado = match self.pedir_som(som::APAGAR) {
            1 => "Voz apagada. A chave dela não existe mais.",
            0 => "A voz continua guardada.",
            _ => "Não consegui apagar a voz.",
        };
        self.ver_voz();
    }

    fn salvar(&mut self) {
        if matches!(self.estado, Estado::Mudou | Estado::Falhou) {
            let certo = gravar_gaveta(self.gavetas, self.atual, self.doc.texto().as_bytes());
            self.estado = if certo { Estado::Salvo } else { Estado::Falhou };
            self.nomes[self.atual] = nome(self.doc.texto());
        }
    }

    fn mudou(&mut self, coube: bool) {
        self.estado = Estado::Mudou;
        self.digitou = true;
        self.recado = if coube { "" } else { "Folha cheia. Nem Machado escrevia tudo numa só." };
    }

    /// Linhas com a posição vertical de cada uma.
    fn linhas(&self) -> impl Iterator<Item = (i32, Linha)> + '_ {
        let mut y = 0;
        linhas(self.doc.texto(), self.medida(), medir).map(move |l| {
            let aqui = y;
            y += fonte(l.titulo).altura;
            (aqui, l)
        })
    }

    /// Linha do cursor e distância dele até a margem.
    fn do_cursor(&self) -> (i32, Linha, i32) {
        let c = self.doc.cursor();
        let (y, l) = self.linhas().filter(|(_, l)| l.inicio <= c).last().unwrap_or((0, Linha { inicio: 0, fim: 0, titulo: false }));
        (y, l, fonte(l.titulo).medir(&self.doc.texto()[l.inicio..c]))
    }

    /// Posição no texto do ponto mais próximo de `(x, y)`.
    fn posicao(&self, x: i32, y: i32) -> usize {
        let Some((_, l)) = self.linhas().take_while(|(topo, _)| *topo <= y.max(0)).last() else { return 0 };
        let trecho = &self.doc.texto()[l.inicio..l.fim];
        let mut largura = 0;
        for (i, c) in trecho.char_indices() {
            let da_letra = fonte(l.titulo).letra(c);
            if x < largura + da_letra / 2 {
                return l.inicio + i;
            }
            largura += da_letra;
        }
        // No fim de uma linha quebrada, a posição seguinte já é a outra linha.
        let quebrada = self.doc.texto().as_bytes().get(l.fim).is_some_and(|b| *b != b'\n');
        if quebrada { self.doc.antes(l.fim) } else { l.fim }
    }

    fn rolar(&mut self, quanto: i32) {
        let total = self.linhas().last().map_or(0, |(y, l)| y + fonte(l.titulo).altura) + 2 * RECUO;
        self.rolagem = (self.rolagem + quanto).clamp(0, (total - self.folha().3).max(0));
    }

    fn mostrar_cursor(&mut self) {
        let (y, l, _) = self.do_cursor();
        let fim = y + fonte(l.titulo).altura + RECUO + 24;
        self.rolagem = self.rolagem.min(y).max(fim - self.folha().3);
    }

    fn vertical(&mut self, passo: i32, shift: bool) {
        let (y, l, x) = self.do_cursor();
        let alvo = if passo < 0 { y + passo } else { y + fonte(l.titulo).altura + passo };
        let p = if alvo < 0 { 0 } else { self.posicao(x, alvo) };
        self.doc.ir(p, shift);
    }

    fn evento(&mut self, evento: Evento) {
        match evento {
            Evento::Nada => self.salvar(),
            Evento::Fechar => {
                self.salvar();
                // Se não deu para salvar, avisa em vez de sumir com o texto.
                if self.estado != Estado::Falhou || self.doc.texto().is_empty() {
                    sair(saida::CERTO);
                }
            }
            Evento::Clique { x, y, .. } => self.clique(x, y),
            Evento::Arrasto(x, y) => self.arrastar(x, y),
            Evento::Roda(n) => self.rolar(n * COMUM.altura),
            Evento::Tecla { codigo, ctrl, shift } => self.tecla(codigo, ctrl, shift),
            Evento::Som { estado, segundos, motivo } => self.som(estado, segundos, motivo),
            _ => {}
        }
    }

    fn tecla(&mut self, codigo: u32, ctrl: bool, shift: bool) {
        if ctrl {
            self.atalho(codigo);
            self.mostrar_cursor();
            return;
        }
        let c = self.doc.cursor();
        match codigo {
            tecla::ESQUERDA => self.doc.ir(self.doc.antes(c), shift),
            tecla::DIREITA => self.doc.ir(self.doc.depois(c), shift),
            tecla::CIMA => self.vertical(-1, shift),
            tecla::BAIXO => self.vertical(0, shift),
            tecla::PAGINA_CIMA => self.vertical(-self.folha().3, shift),
            tecla::PAGINA_BAIXO => self.vertical(self.folha().3, shift),
            tecla::INICIO => self.doc.ir(self.do_cursor().1.inicio, shift),
            tecla::FIM => {
                let fim = self.do_cursor().1.fim;
                self.doc.ir(fim, shift);
            }
            _ if self.estado == Estado::Adulterado => {}
            tecla::APAGAR | tecla::DELETE => {
                self.doc.apagar(codigo == tecla::APAGAR);
                self.mudou(true);
            }
            tecla::ESC => {}
            _ => {
                let texto = match codigo {
                    tecla::ENTER => Some('\n'),
                    tecla::TAB => Some(' '),
                    _ => char::from_u32(codigo),
                };
                if let Some(c) = texto {
                    let coube = self.doc.escrever(c.encode_utf8(&mut [0; 4]));
                    self.mudou(coube);
                }
            }
        }
        self.mostrar_cursor();
    }

    fn atalho(&mut self, codigo: u32) {
        let letra = char::from_u32(codigo).map(|c| c.to_ascii_lowercase());
        let editavel = self.estado != Estado::Adulterado;
        match letra {
            Some('a') => self.doc.tudo(),
            Some('s') => {
                self.salvar();
                self.recado = "Já estava salvo. Mas entendo: hábito de sobrevivência.";
            }
            Some('z') if editavel => self.desfazer(),
            Some('c' | 'x') => {
                let trecho = self.doc.selecao();
                if !trecho.is_empty() {
                    self.lida.fill(0);
                    self.copiado = trecho.len();
                    self.lida[..self.copiado].copy_from_slice(&self.doc.texto().as_bytes()[trecho]);
                    if letra == Some('x') && editavel {
                        self.doc.apagar(true);
                        self.mudou(true);
                    }
                }
            }
            Some('v') if editavel => {
                let texto = core::str::from_utf8(&self.lida[..self.copiado]).unwrap_or("");
                let coube = self.doc.escrever(texto);
                self.mudou(coube);
            }
            _ => {}
        }
    }

    fn desfazer(&mut self) {
        if self.doc.desfazer() {
            self.mudou(true);
        } else {
            self.recado = "Não há mais o que desfazer. Na vida também é assim.";
        }
    }

    /// Põe o cursor no ponto do papel mais próximo do mouse.
    fn apontar(&mut self, x: i32, y: i32, selecionar: bool) {
        let folha = self.folha();
        let p = self.posicao(x - folha.0 - RECUO, y - folha.1 - RECUO + self.rolagem);
        self.doc.ir(p, selecionar);
    }

    /// Seleciona com o mouse. Fora do papel, a folha rola.
    fn arrastar(&mut self, x: i32, y: i32) {
        if self.selecionando {
            let folha = self.folha();
            let fora = (y - folha.1).min(0) + (y - folha.1 - folha.3).max(0);
            self.rolar(fora / 2);
            self.apontar(x, y, true);
        }
    }

    fn clique(&mut self, x: i32, y: i32) {
        self.selecionando = self.folha().contem(x, y);
        if self.selecionando {
            self.apontar(x, y, false);
        } else if x < LISTA && y >= TOPO + 4 {
            let n = ((y - TOPO - 4) / ITEM) as usize;
            if n < GAVETAS_POR_PROGRAMA && n != self.atual {
                self.calar();
                self.salvar();
                if self.estado == Estado::Falhou {
                    self.recado = "Não consegui salvar esta folha, então fico nela.";
                } else {
                    self.copiado = 0;
                    self.abrir(n);
                }
            }
        } else if self.b_pdf().contem(x, y) {
            self.exportar();
        } else if B_VOZ.contem(x, y) {
            self.clique_na_voz();
        } else if B_APAGAR.contem(x, y) && matches!(self.voz, Voz::Pronta(_) | Voz::Adulterada) {
            self.apagar_voz();
        } else if self.estado != Estado::Adulterado {
            if B_TITULO.contem(x, y) {
                self.doc.alternar_titulo();
                self.mudou(true);
            } else if B_DESFAZER.contem(x, y) {
                self.desfazer();
            }
        }
    }

    fn exportar(&mut self) {
        if self.doc.texto().trim().is_empty() {
            self.recado = "Folha em branco não precisa de PDF.";
            return;
        }
        self.calar();
        let som = match self.voz {
            Voz::Pronta(bytes) => Some(bytes),
            Voz::Adulterada => {
                self.recado = "A gravação desta folha foi alterada por fora. Apague-a para exportar o texto.";
                return;
            }
            _ => None,
        };
        let (antes, resto) = self.arquivo.split_at_mut(PEDIDO_DE_VOZ);
        let mut s = Saida::nova(resto);
        let feito = pdf::exportar(self.doc.texto(), som, &mut s);
        let tamanho = PEDIDO_DE_VOZ + s.len();
        self.recado = match feito.map(|f| f.vaga) {
            Ok(None) => exportar(self.saida, PDF, &self.arquivo[PEDIDO_DE_VOZ..tamanho]),
            Ok(Some(vaga)) => {
                antes[..8].copy_from_slice(&self.vozes.to_le_bytes());
                antes[8..12].copy_from_slice(&(self.atual as u32).to_le_bytes());
                antes[12..].copy_from_slice(&(vaga as u32).to_le_bytes());
                exportar(self.saida, PDF_COM_VOZ, &self.arquivo[..tamanho])
            }
            Err(_) => "Não coube em um PDF.",
        };
        self.arquivo[..tamanho].fill(0);
    }

    fn pintar(&mut self) {
        let (y_cursor, do_cursor, x_cursor) = self.do_cursor();
        let (estado, cor) = match self.estado {
            _ if !self.recado.is_empty() => (self.recado, ROSA),
            Estado::Salvo => ("Salvo e cifrado", SUAVE),
            Estado::Mudou => ("Salvando...", SUAVE),
            Estado::Falhou => ("NÃO SALVOU. Exporte antes de fechar: fechar de novo descarta.", ALERTA),
            Estado::Adulterado => ("Alguém alterou esta folha por fora. O conteúdo não é confiável.", ALERTA),
        };
        let relogio = |nome: &str, s: usize| Frase::<32>::de(format_args!("{nome} {}:{:02}", s / 60, s % 60));
        let rotulo = match self.voz {
            Voz::Nenhuma | Voz::Adulterada => Frase::de(format_args!("Gravar voz")),
            Voz::Pronta(bytes) => relogio("Ouvir", voz::segundos(bytes)),
            Voz::Gravando(s) | Voz::Tocando(s) => relogio("Parar", s as usize),
        };
        let (ativa, tem_voz) = (matches!(self.voz, Voz::Gravando(_) | Voz::Tocando(_)), matches!(self.voz, Voz::Pronta(_) | Voz::Adulterada));
        let texto = self.doc.texto();
        let quantas = texto.split_whitespace().filter(|p| *p != "#").count();
        let palavras = Frase::<64>::de(format_args!(
            "{quantas} palavra{}  •  0 metadados", if quantas == 1 { "" } else { "s" }
        ));
        let total = self.linhas().last().map_or(0, |(y, l)| y + fonte(l.titulo).altura) + 2 * RECUO;
        let (l, a) = self.janela.tamanho();
        let (folha, medida, b_pdf) = (self.folha(), self.medida(), self.b_pdf());
        self.rolagem = self.rolagem.clamp(0, (total - folha.3).max(0));
        let (selecao, rolagem, atual, nomes) = (self.doc.selecao(), self.rolagem, self.atual, &self.nomes);
        self.janela.pintar(|q| {
            q.ret(Ret(LISTA, 0, l - LISTA, a), FUNDO);
            q.ret(Ret(0, 0, LISTA, a), PAINEL);
            q.texto(&GRANDE, 20, 8, "Folhas", ROSA);
            for (i, nome) in nomes.iter().enumerate() {
                let r = Ret(10, TOPO + 4 + i as i32 * ITEM, LISTA - 20, ITEM - 6);
                let sobre = q.reage(r);
                if i == atual || sobre {
                    q.cartao(r, 10, if i == atual { REALCE } else { ELEVADO });
                }
                if i == atual {
                    q.cantos(Ret(r.0 + 6, r.1 + 11, 4, r.3 - 22), 2, 255, |_, y| metal(y * 16));
                }
                q.texto(&COMUM, r.0 + 20, r.1 + 9, nome.texto(), if i == atual { TEXTO } else { SUAVE });
            }
            q.ret(Ret(LISTA, 0, 1, a), BORDA);
            q.botao(B_TITULO, "Título", do_cursor.titulo);
            q.botao(B_DESFAZER, "Desfazer", false);
            q.botao(B_VOZ, rotulo.texto(), ativa);
            if tem_voz {
                q.botao(B_APAGAR, "Apagar voz", false);
            }
            q.botao(b_pdf, "Exportar PDF", true);

            q.recortar(Ret(LISTA + 1, TOPO, l - LISTA - 1, a - TOPO - RODAPE));
            let papel = Ret(folha.0, folha.1 + 8 - rolagem, folha.2, total.max(folha.3 + 40));
            q.sombra(papel, 12, 150);
            q.cartao(papel, 6, PAPEL);
            let (x0, y0) = (folha.0 + RECUO, folha.1 + RECUO - rolagem);
            let mut y = y0;
            for linha in linhas(texto, medida, medir) {
                let f = fonte(linha.titulo);
                if y + f.altura > folha.1 && y < folha.1 + folha.3 {
                    let mut x = x0;
                    for (i, c) in texto[linha.inicio..linha.fim].char_indices() {
                        let i = linha.inicio + i;
                        let largura = f.letra(c);
                        if selecao.contains(&i) {
                            q.ret(Ret(x, y, largura, f.altura), MARCADO);
                        }
                        let marca = linha.titulo && c == '#' && (i == 0 || texto.as_bytes()[i - 1] == b'\n');
                        x = q.texto(f, x, y, c.encode_utf8(&mut [0; 4]), if marca { 0xE7C9DA } else if linha.titulo { 0xB4176F } else { TINTA });
                    }
                }
                y += f.altura;
            }
            q.ret(Ret(x0 + x_cursor, y0 + y_cursor + 2, 2, fonte(do_cursor.titulo).altura - 4), 0xD6339A);
            q.sem_recorte();
            q.rolagem(Ret(0, TOPO + 6, l, a - TOPO - RODAPE - 12), folha.3, total, rolagem);

            q.ret(Ret(LISTA + 1, a - RODAPE, l, RODAPE), PAINEL);
            let das_palavras = PEQUENA.medir(palavras.texto());
            q.caber(&PEQUENA, LISTA + 18, a - RODAPE + 7, l - LISTA - 60 - das_palavras, estado, cor);
            q.texto(&PEQUENA, l - 20 - das_palavras, a - RODAPE + 7, palavras.texto(), SUAVE);
        });
    }
}
