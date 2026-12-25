//! Planilha com contas exatas, em disco cifrado, que exporta CSV sem fórmulas.
#![no_std]
#![no_main]

use escritorio::planilha::{letra, Planilha, Valor, COLUNAS, LARGURA, LINHAS};
use escritorio::saida::{Frase, Saida};
use programas::desenho::*;
use programas::janela::*;
use programas::*;

const CABECA: i32 = 50;
/// Altura de uma linha.
const ALTA: i32 = 30;
const TOPO: i32 = 56 + ALTA;
const ABAS: i32 = 48;
const RODAPE: i32 = 36;
const PAUSA: u64 = 200;

static FOLHA: Unico<Planilha> = Unico::novo(Planilha::nova());
static RASCUNHO: Unico<[u8; GAVETA]> = Unico::novo([0; GAVETA]);

const DICA: &str = "Comece com = para calcular. Exemplo: =SOMA(A1:A9)*10%";

struct Tela {
    janela: Janela,
    gavetas: u64,
    saida: u64,
    folha: &'static mut Planilha,
    rascunho: &'static mut [u8; GAVETA],
    aba: usize,
    celula: (usize, usize),
    primeira: usize,
    /// Texto da célula sendo escrita.
    escrevendo: Option<Frase<LARGURA>>,
    mudou: bool,
    /// Aberta de um disco adulterado: não pode ser alterada.
    travada: bool,
    recado: &'static str,
    grave: bool,
}

#[no_mangle]
extern "sysv64" fn efi_main(janela: u64, gavetas: u64, saida: u64) -> ! {
    let mut t = Tela {
        janela: Janela::abrir(janela, (1240, 800), (900, 480)),
        gavetas,
        saida,
        folha: FOLHA.tomar(),
        rascunho: RASCUNHO.tomar(),
        aba: 0,
        celula: (0, 0),
        primeira: 0,
        escrevendo: None,
        mudou: false,
        travada: false,
        recado: DICA,
        grave: false,
    };
    t.abrir(0);
    let mut avisei = false;
    loop {
        t.pintar();
        match t.janela.esperar(t.mudou.then_some(PAUSA)) {
            Evento::Nada => t.salvar(),
            Evento::Fechar => {
                t.confirmar();
                t.salvar();
                if !t.mudou || avisei {
                    sair(saida::CERTO);
                }
                avisei = true;
            }
            Evento::Clique { x, y, duplo } => t.clique(x, y, duplo),
            Evento::Roda(n) => {
                t.primeira = (t.primeira as i32 + n).clamp(0, (LINHAS - t.visiveis()) as i32) as usize;
            }
            Evento::Tecla { codigo, ctrl, .. } => t.tecla(codigo, ctrl),
            _ => {}
        }
    }
}

impl Tela {
    /// Linhas inteiras que cabem na janela.
    fn visiveis(&self) -> usize {
        (((self.janela.tamanho().1 - TOPO - ABAS - RODAPE) / ALTA) as usize).min(LINHAS)
    }

    fn coluna(&self) -> i32 {
        (self.janela.tamanho().0 - CABECA - 12) / COLUNAS as i32
    }

    fn b_csv(&self) -> Ret {
        Ret(self.janela.tamanho().0 - 206, 11, 190, 34)
    }

    fn aba(&self, i: usize) -> Ret {
        Ret(10 + i as i32 * 92, self.janela.tamanho().1 - RODAPE - ABAS + 8, 84, 32)
    }

    fn dizer(&mut self, recado: &'static str, grave: bool) {
        (self.recado, self.grave) = (recado, grave);
    }

    fn abrir(&mut self, aba: usize) {
        (self.aba, self.celula, self.primeira) = (aba, (0, 0), 0);
        (self.mudou, self.travada) = (false, false);
        self.dizer(DICA, false);
        self.folha.limpar();
        match abrir_gaveta(self.gavetas, aba, self.rascunho) {
            Gaveta::Texto(t) => self.folha.carregar(t),
            Gaveta::Adulterada => {
                self.travada = true;
                self.dizer("Alguém alterou esta planilha por fora. O conteúdo não é confiável.", true);
            }
            Gaveta::SemDisco => self.dizer("Sem disco: o que você escrever aqui some ao fechar.", true),
        }
        self.rascunho.fill(0);
    }

    /// Monta o que vai para o disco; `None` se não couber.
    fn montar(&mut self) -> Option<usize> {
        let mut s = Saida::nova(self.rascunho);
        self.folha.guardar(&mut s).ok()?;
        Some(s.len())
    }

    fn salvar(&mut self) {
        if !self.mudou {
            return;
        }
        let salvou = self.montar().is_some_and(|n| gravar_gaveta(self.gavetas, self.aba, &self.rascunho[..n]));
        self.rascunho.fill(0);
        self.mudou = !salvou;
        if salvou {
            self.dizer("Salvo e cifrado", false);
        } else {
            self.dizer("NÃO SALVOU. Exporte antes de fechar: fechar de novo descarta.", true);
        }
    }

    /// Grava na célula o que estava sendo escrito.
    fn confirmar(&mut self) {
        let Some(novo) = self.escrevendo.take() else { return };
        let mut antigo = Frase::<LARGURA>::nova();
        self.folha.conteudo(self.celula).chars().all(|c| antigo.letra(c));
        self.folha.escrever(self.celula, novo.texto());
        if self.montar().is_none() {
            self.folha.escrever(self.celula, antigo.texto());
            self.dizer("Planilha cheia. Use outra aba.", true);
            return;
        }
        self.mudou = true;
        self.dizer("Salvando...", false);
    }

    fn mover(&mut self, coluna: i32, linha: i32) {
        let ir = |de: usize, passo: i32, total: usize| (de as i32 + passo).clamp(0, total as i32 - 1) as usize;
        self.celula = (ir(self.celula.0, coluna, COLUNAS), ir(self.celula.1, linha, LINHAS));
        self.primeira = self.primeira.min(self.celula.1).max((self.celula.1 + 1).saturating_sub(self.visiveis()));
    }

    fn tecla(&mut self, codigo: u32, ctrl: bool) {
        if ctrl {
            if codigo == 's' as u32 {
                self.confirmar();
                self.salvar();
            }
            return;
        }
        let (coluna, linha) = match codigo {
            tecla::ESQUERDA => (-1, 0),
            tecla::DIREITA | tecla::TAB => (1, 0),
            tecla::CIMA => (0, -1),
            tecla::BAIXO => (0, 1),
            tecla::PAGINA_CIMA => (0, -(self.visiveis() as i32)),
            tecla::PAGINA_BAIXO => (0, self.visiveis() as i32),
            tecla::INICIO => (-(COLUNAS as i32), 0),
            tecla::FIM => (COLUNAS as i32, 0),
            _ => (0, 0),
        };
        if (coluna, linha) != (0, 0) {
            self.confirmar();
            return self.mover(coluna, linha);
        }
        if self.travada {
            return;
        }
        match codigo {
            tecla::ESC => self.escrevendo = None,
            tecla::DELETE => {
                self.escrevendo = Some(Frase::nova());
                self.confirmar();
            }
            tecla::ENTER if self.escrevendo.is_some() => {
                self.confirmar();
                self.mover(0, 1);
            }
            tecla::ENTER | tecla::APAGAR => {
                let texto = self.escrevendo.get_or_insert_with(|| Frase::de(format_args!("{}", self.folha.conteudo(self.celula))));
                if codigo == tecla::APAGAR {
                    texto.apagar();
                }
            }
            _ => {
                if let Some(c) = char::from_u32(codigo).filter(|c| !c.is_control()) {
                    if !self.escrevendo.get_or_insert_with(Frase::nova).letra(c) {
                        self.dizer("A célula encheu. Ela é pequena, mas é honesta.", true);
                    }
                }
            }
        }
    }

    fn clique(&mut self, x: i32, y: i32, duplo: bool) {
        self.confirmar();
        let fim = TOPO + self.visiveis() as i32 * ALTA;
        if self.b_csv().contem(x, y) {
            let mut s = Saida::nova(self.rascunho);
            let feito = self.folha.csv(&mut s).is_ok();
            let n = s.len();
            let recado = if feito { exportar(self.saida, CSV, &self.rascunho[..n]) } else { "Não coube em um CSV." };
            self.rascunho.fill(0);
            self.dizer(recado, false);
        } else if (TOPO..fim).contains(&y) && x >= CABECA {
            let coluna = ((x - CABECA) / self.coluna()) as usize;
            if coluna < COLUNAS {
                self.celula = (coluna, self.primeira + ((y - TOPO) / ALTA) as usize);
                if duplo {
                    self.tecla(tecla::ENTER, false);
                }
            }
        } else if let Some(i) = (0..GAVETAS_POR_PROGRAMA).find(|i| self.aba(*i).contem(x, y)) {
            self.salvar();
            if !self.mudou && i != self.aba {
                self.abrir(i);
            }
        }
    }

    fn pintar(&mut self) {
        let (l, a) = self.janela.tamanho();
        let (visiveis, larga, b_csv) = (self.visiveis(), self.coluna(), self.b_csv());
        self.primeira = self.primeira.min(LINHAS - visiveis);
        let abas: [Ret; GAVETAS_POR_PROGRAMA] = core::array::from_fn(|i| self.aba(i));
        let (celula, primeira, da_aba) = (self.celula, self.primeira, self.aba);
        let (folha, escrevendo) = (&*self.folha, self.escrevendo.as_ref());
        let (recado, grave) = (self.recado, self.grave);
        self.janela.pintar(|q| {
            q.ret(Ret(0, 0, l, a), FUNDO);
            let nome = Frase::<8>::de(format_args!("{}{}", letra(celula.0), celula.1 + 1));
            q.cartao(Ret(10, 11, 58, 34), 9, REALCE);
            q.centro(&FORTE, Ret(10, 11, 58, 34), nome.texto(), ROSA);
            let barra = Ret(76, 11, b_csv.0 - 88, 34);
            q.cartao(barra, 9, PAINEL);
            q.contorno(barra, 9, |_| if escrevendo.is_some() { ROSA } else { BORDA });
            let texto = escrevendo.map_or(folha.conteudo(celula), |f| f.texto());
            q.recortar(barra.crescer(-4));
            let x = q.texto(&COMUM, barra.0 + 14, barra.1 + 4, texto, TEXTO);
            if escrevendo.is_some() {
                q.ret(Ret(x + 1, barra.1 + 7, 2, 20), ROSA);
            }
            q.sem_recorte();
            q.botao(b_csv, "Exportar para Excel", true);

            let (grade_l, grade_a) = (larga * COLUNAS as i32, visiveis as i32 * ALTA);
            q.ret(Ret(0, TOPO - ALTA, CABECA + grade_l, ALTA), PAINEL);
            q.ret(Ret(0, TOPO, CABECA, grade_a), PAINEL);
            // A linha e a coluna da célula ficam um pouco mais claras.
            q.ret(Ret(CABECA + celula.0 as i32 * larga, TOPO - ALTA, larga, ALTA), REALCE);
            for c in 0..COLUNAS {
                let r = Ret(CABECA + c as i32 * larga, TOPO - ALTA, larga, ALTA);
                q.centro(&FORTE, r, letra(c).encode_utf8(&mut [0; 4]), if c == celula.0 { ROSA } else { SUAVE });
                q.ret(Ret(r.0 + larga, TOPO, 1, grade_a), 0x2A1826);
            }
            for i in 0..visiveis {
                let n = primeira + i;
                let y = TOPO + i as i32 * ALTA;
                if n == celula.1 {
                    q.ret(Ret(0, y, CABECA, ALTA), REALCE);
                }
                let numero = Frase::<4>::de(format_args!("{}", n + 1));
                q.centro(&PEQUENA, Ret(0, y, CABECA, ALTA), numero.texto(), if n == celula.1 { ROSA } else { SUAVE });
                q.ret(Ret(CABECA, y + ALTA - 1, grade_l, 1), 0x2A1826);
                for c in 0..COLUNAS {
                    let r = Ret(CABECA + c as i32 * larga, y, larga, ALTA);
                    // Um texto comprido continua por cima das células vazias ao lado.
                    let livres = (c + 1..COLUNAS).take_while(|c| folha.valor((*c, n)) == Valor::Vazio).count();
                    let sobra = if folha.valor((c, n)) == Valor::Texto { livres as i32 * larga } else { 0 };
                    q.recortar(Ret(r.0 + 5, r.1, r.2 - 9 + sobra, r.3));
                    let direita = |t: &str| r.0 + r.2 - 8 - COMUM.medir(t);
                    match folha.valor((c, n)) {
                        Valor::Vazio | Valor::Pendente => {}
                        Valor::Texto => {
                            q.texto(&COMUM, r.0 + 8, y + 2, folha.conteudo((c, n)), TEXTO);
                        }
                        Valor::Numero(v) => {
                            let t = Frase::<48>::de(format_args!("{v}"));
                            // Um número cortado engana; melhor dizer que não coube.
                            let cabe = direita(t.texto()) >= r.0 + 5;
                            let t = if cabe { t.texto() } else { "não coube" };
                            q.texto(&COMUM, direita(t), y + 2, t, if cabe { TEXTO } else { SUAVE });
                        }
                        Valor::Erro(e) => {
                            q.texto(&COMUM, r.0 + 8, y + 2, e.texto(), ALERTA);
                        }
                    }
                    q.sem_recorte();
                }
            }
            if let Some(i) = celula.1.checked_sub(primeira).filter(|i| *i < visiveis) {
                let r = Ret(CABECA + celula.0 as i32 * larga, TOPO + i as i32 * ALTA, larga + 1, ALTA);
                q.contorno(r, 4, |_| ROSA);
                q.contorno(r.crescer(-1), 3, |_| ROSA);
            }
            q.rolagem(Ret(0, TOPO, l, grade_a), visiveis as i32, LINHAS as i32, primeira as i32);
            for (i, r) in abas.iter().enumerate() {
                let nome = Frase::<16>::de(format_args!("Aba {}", i + 1));
                q.botao(*r, nome.texto(), i == da_aba);
            }
            q.ret(Ret(0, a - RODAPE, l, RODAPE), PAINEL);
            q.texto(&PEQUENA, 18, a - RODAPE + 7, recado, if grave { ALERTA } else { SUAVE });
        });
    }
}
