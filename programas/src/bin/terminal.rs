//! Terminal em português. Ele só escreve e mostra: cada comando roda em outro processo, com
//! acesso apenas ao que o pedido citou.
#![no_std]
#![no_main]

use core::fmt::Write;

use escritorio::linha::{completar, entender, Acao, COMANDOS};
use escritorio::saida::Frase;
use programas::desenho::*;
use programas::janela::*;
use programas::*;

const LINHAS: usize = 400;
const LARGURA: usize = 200;
const HISTORICO: usize = 24;
const MARGEM: i32 = 20;
const LETRA: i32 = 10;
const ALTURA: i32 = 24;
const CONVITE: &str = "pantera> ";
/// Enquanto um comando roda, olha a resposta dele a cada 15 ms.
const ESPIADA: u64 = 3;
/// Meio segundo.
const PISCA: u64 = 100;

type Escrita = Frase<MENSAGEM>;

#[derive(Clone, Copy, PartialEq, Eq)]
enum Tom {
    Comum,
    Pedido,
    Discreto,
    Destaque,
    Grave,
}

#[derive(Clone, Copy)]
struct Linha {
    texto: Frase<LARGURA>,
    tom: Tom,
}

static TELA_DE_TEXTO: Unico<[Linha; LINHAS]> =
    Unico::novo([Linha { texto: Frase::nova(), tom: Tom::Comum }; LINHAS]);

struct Terminal {
    janela: Janela,
    comandos: u64,
    linhas: &'static mut [Linha; LINHAS],
    /// Total já escrito. A posição na memória é o resto da divisão por `LINHAS`.
    total: usize,
    /// Linhas roladas para cima.
    acima: usize,
    escrita: Escrita,
    historico: [Escrita; HISTORICO],
    guardados: usize,
    /// Quantos comandos para trás a pessoa está vendo.
    voltando: usize,
    correndo: bool,
    /// Resposta que ainda não formou uma linha.
    parte: [u8; LARGURA],
    na_parte: usize,
    pisca: bool,
}

#[no_mangle]
extern "sysv64" fn efi_main(janela: u64, comandos: u64) -> ! {
    let mut t = Terminal {
        janela: Janela::abrir(janela, (980, 620), (560, 320)),
        comandos,
        linhas: TELA_DE_TEXTO.tomar(),
        total: 0,
        acima: 0,
        escrita: Frase::nova(),
        historico: [Frase::nova(); HISTORICO],
        guardados: 0,
        voltando: 0,
        correndo: false,
        parte: [0; LARGURA],
        na_parte: 0,
        pisca: true,
    };
    t.dizer(Tom::Destaque, "Terminal do Panthera OS");
    t.dizer(Tom::Discreto, "Cada comando nasce sem acesso a nada e só recebe o que você citar.");
    t.dizer(Tom::Discreto, "Escreva \"ajuda\" para ver o que eu sei fazer. Tab completa.");
    t.dizer(Tom::Comum, "");
    loop {
        t.pintar();
        match t.janela.esperar(Some(if t.correndo { ESPIADA } else { PISCA })) {
            Evento::Nada if t.correndo => t.ouvir(),
            Evento::Nada => t.pisca = !t.pisca,
            Evento::Fechar => sair(saida::CERTO),
            Evento::Roda(n) => t.rolar(-n),
            Evento::Tecla { codigo, ctrl, .. } => t.tecla(codigo, ctrl),
            Evento::Comando(codigo) => t.acabou(codigo),
            _ => {}
        }
    }
}

impl Terminal {
    fn colunas(&self) -> usize {
        (((self.janela.tamanho().0 - 2 * MARGEM - 12) / LETRA) as usize).min(LARGURA / 2)
    }

    fn visiveis(&self) -> usize {
        ((self.janela.tamanho().1 - 2 * MARGEM - ALTURA) / ALTURA) as usize
    }

    /// Acrescenta uma linha, quebrada entre palavras se não couber.
    fn dizer(&mut self, tom: Tom, texto: &str) {
        let mut resto = texto;
        loop {
            let colunas = self.colunas();
            let limite = resto.char_indices().nth(colunas).map_or(resto.len(), |(i, _)| i);
            let corte = if limite == resto.len() {
                limite
            } else {
                resto[..limite].rfind(' ').filter(|i| *i > limite / 2).map_or(limite, |i| i + 1)
            };
            let mut linha = Linha { texto: Frase::nova(), tom };
            // Tab e outros controles bagunçariam as colunas.
            resto[..corte].chars().map(|c| if c.is_control() { ' ' } else { c }).all(|c| linha.texto.letra(c));
            self.linhas[self.total % LINHAS] = linha;
            self.total += 1;
            resto = &resto[corte..];
            if resto.is_empty() {
                return;
            }
        }
    }

    fn rolar(&mut self, n: i32) {
        let cabe = self.total.min(LINHAS).saturating_sub(self.visiveis());
        self.acima = (self.acima as i32 + n).clamp(0, cabe as i32) as usize;
    }

    fn tecla(&mut self, codigo: u32, ctrl: bool) {
        self.pisca = true;
        match codigo {
            tecla::PAGINA_CIMA => return self.rolar(self.visiveis() as i32),
            tecla::PAGINA_BAIXO => return self.rolar(-(self.visiveis() as i32)),
            _ => {}
        }
        // Enquanto o comando roda, a digitação não vai para lugar nenhum.
        if self.correndo {
            return;
        }
        self.acima = 0;
        match codigo {
            tecla::ENTER => self.enviar(),
            tecla::APAGAR => self.escrita.apagar(),
            tecla::ESC => self.escrita.limpar(),
            tecla::TAB => {
                if let Some(falta) = completar(self.escrita.texto()) {
                    falta.chars().all(|c| self.escrita.letra(c));
                }
            }
            tecla::CIMA => self.voltar(self.voltando + 1),
            tecla::BAIXO => self.voltar(self.voltando.saturating_sub(1)),
            _ if ctrl => {
                if codigo == 'l' as u32 {
                    self.total = 0;
                }
            }
            _ => {
                if let Some(c) = char::from_u32(codigo).filter(|c| !c.is_control()) {
                    self.escrita.letra(c);
                }
            }
        }
    }

    fn voltar(&mut self, n: usize) {
        self.voltando = n.min(self.guardados.min(HISTORICO));
        self.escrita = match self.voltando {
            0 => Frase::nova(),
            n => self.historico[(self.guardados - n) % HISTORICO],
        };
    }

    fn enviar(&mut self) {
        let linha = core::mem::replace(&mut self.escrita, Frase::nova());
        let texto = linha.texto().trim();
        let mut eco = Frase::<LARGURA>::nova();
        let _ = write!(eco, "{CONVITE}{texto}");
        self.dizer(Tom::Pedido, eco.texto());
        self.voltando = 0;
        if !texto.is_empty() {
            self.historico[self.guardados % HISTORICO] = linha;
            self.guardados += 1;
        }
        match entender(texto) {
            Acao::Nada => {}
            Acao::Dizer(resposta) => self.dizer(Tom::Destaque, resposta),
            Acao::Limpar => self.total = 0,
            Acao::Sair => sair(saida::CERTO),
            Acao::Ajuda => {
                for (comando, explicacao) in COMANDOS {
                    let mut f = Frase::<LARGURA>::nova();
                    let _ = write!(f, "  {comando:<24}{explicacao}");
                    self.dizer(Tom::Comum, f.texto());
                }
            }
            Acao::Rodar(id, n, resto) => {
                let mut pedido = [0; MENSAGEM];
                pedido[..resto.len()].copy_from_slice(resto.as_bytes());
                let qual = (id as u64) << 32 | n as u64;
                self.correndo = chamar(EXECUTAR, self.comandos, qual, pedido.as_ptr() as u64) != NEGADO;
                if !self.correndo {
                    self.dizer(Tom::Grave, "O sistema não deixou este comando nascer.");
                }
                return;
            }
        }
        self.dizer(Tom::Comum, "");
    }

    /// Lê o que o comando já respondeu.
    fn ouvir(&mut self) {
        loop {
            let mut pedaco = [0; FICHA];
            let n = chamar(OUVIR, self.comandos, pedaco.as_mut_ptr() as u64, FICHA as u64);
            if n == NEGADO || n == 0 {
                return;
            }
            for b in &pedaco[..n as usize] {
                if *b == b'\n' {
                    self.fechar_linha();
                } else {
                    if self.na_parte == LARGURA {
                        self.fechar_linha();
                    }
                    self.parte[self.na_parte] = *b;
                    self.na_parte += 1;
                }
            }
        }
    }

    fn fechar_linha(&mut self) {
        let parte = self.parte;
        // Uma linha enorme é cortada em bytes: o pedaço de letra que sobrar é descartado.
        let mut texto = parte[..self.na_parte].utf8_chunks().map(|c| c.valid()).filter(|t| !t.is_empty());
        let (texto, sobra) = (texto.next().unwrap_or(""), texto.next());
        self.na_parte = 0;
        let (tom, texto) = match texto.as_bytes().first() {
            Some(1) => (Tom::Discreto, &texto[1..]),
            Some(2) => (Tom::Destaque, &texto[1..]),
            Some(3) => (Tom::Grave, &texto[1..]),
            _ => (Tom::Comum, texto),
        };
        self.dizer(tom, texto);
        if let Some(sobra) = sobra {
            self.dizer(tom, sobra);
        }
    }

    fn acabou(&mut self, codigo: u32) {
        self.ouvir();
        if self.na_parte > 0 {
            self.fechar_linha();
        }
        match codigo {
            0 => {}
            1000 => self.dizer(Tom::Grave, "O Vigia encerrou este comando: ele fez o que não devia."),
            1001 => self.dizer(Tom::Grave, "O comando demorou demais e foi encerrado."),
            _ => self.dizer(Tom::Grave, "O comando falhou. Só ele: o resto está inteiro."),
        }
        self.dizer(Tom::Comum, "");
        self.correndo = false;
    }

    fn pintar(&mut self) {
        let (l, a) = self.janela.tamanho();
        let visiveis = self.visiveis();
        let guardadas = self.total.min(LINHAS);
        let fim = self.total - self.acima.min(guardadas);
        let inicio = fim.saturating_sub(visiveis).max(self.total - guardadas);
        let (linhas, escrita) = (&*self.linhas, self.escrita.texto());
        let (correndo, pisca, acima) = (self.correndo, self.pisca, self.acima as i32);
        // O fim do que está escrito fica sempre à vista.
        let cabem = self.colunas().saturating_sub(CONVITE.chars().count() + 1);
        let pular = escrita.chars().count().saturating_sub(cabem);
        let a_vista = escrita.char_indices().nth(pular).map_or("", |(i, _)| &escrita[i..]);
        let sugestao = if escrita.is_empty() { "" } else { completar(escrita).unwrap_or("") };
        self.janela.pintar(|q| {
            q.ret(Ret(0, 0, l, a), 0x0E080D);
            let mut y = MARGEM;
            for linha in (inicio..fim).map(|i| &linhas[i % LINHAS]) {
                let cor = match linha.tom {
                    Tom::Comum => TEXTO,
                    Tom::Pedido => 0xFFB3E1,
                    Tom::Discreto => 0x8D7384,
                    Tom::Destaque => ROSA,
                    Tom::Grave => ALERTA,
                };
                q.texto(&MONO, MARGEM, y, linha.texto.texto(), cor);
                y += ALTURA;
            }
            if acima == 0 {
                if correndo {
                    q.texto(&MONO, MARGEM, y, "…", ROSA);
                } else {
                    let x = q.texto(&MONO, MARGEM, y, CONVITE, ROSA);
                    let x = q.texto(&MONO, x, y, a_vista, TEXTO);
                    q.texto(&MONO, x, y, sugestao, 0x5E4454);
                    if pisca {
                        q.ret(Ret(x, y + 3, 2, ALTURA - 6), ROSA);
                    }
                }
            }
            let sobra = guardadas as i32 - visiveis as i32;
            q.rolagem(Ret(0, 6, l, a - 12), visiveis as i32, guardadas as i32, sobra - acima);
        });
    }
}
