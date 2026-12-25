//! Planilha com contas exatas, em disco cifrado, que exporta CSV sem fórmulas.
#![no_std]
#![no_main]

use escritorio::planilha::{letra, Planilha, Valor, COLUNAS, LARGURA, LINHAS};
use escritorio::saida::{Frase, Saida};
use programas::desenho::*;
use programas::janela::*;
use programas::*;

const L: i32 = 1066;
const A: i32 = 640;
const CABECA: i32 = 46;
const COLUNA: i32 = 102;
const LINHA_A: i32 = 26;
const TOPO: i32 = 52 + LINHA_A;
const ABAS: i32 = 40;
const RODAPE: i32 = 32;
const VISIVEIS: usize = ((A - TOPO - ABAS - RODAPE) / LINHA_A) as usize;
const PAUSA: u64 = 200;

const BARRA: Ret = Ret(74, 9, 780, 34);
const B_CSV: Ret = Ret(L - 196, 9, 180, 34);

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
        janela: Janela::abrir(janela, L, A),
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
        match esperar(t.mudou.then_some(PAUSA)) {
            Evento::Nada => t.salvar(),
            Evento::Fechar => {
                t.confirmar();
                t.salvar();
                if !t.mudou || avisei {
                    sair(saida::CERTO);
                }
                avisei = true;
            }
            Evento::Clique(x, y) => t.clique(x, y),
            Evento::Roda(n) => {
                t.primeira = (t.primeira as i32 + n).clamp(0, (LINHAS - VISIVEIS) as i32) as usize;
            }
            Evento::Tecla { codigo, ctrl, .. } => t.tecla(codigo, ctrl),
            Evento::Resultado(..) => {}
        }
    }
}

impl Tela {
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
        self.primeira = self.primeira.min(self.celula.1).max((self.celula.1 + 1).saturating_sub(VISIVEIS));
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
            tecla::PAGINA_CIMA => (0, -(VISIVEIS as i32)),
            tecla::PAGINA_BAIXO => (0, VISIVEIS as i32),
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

    fn clique(&mut self, x: i32, y: i32) {
        self.confirmar();
        let fim = TOPO + VISIVEIS as i32 * LINHA_A;
        if B_CSV.contem(x, y) {
            let mut s = Saida::nova(self.rascunho);
            let feito = self.folha.csv(&mut s).is_ok();
            let n = s.len();
            let recado = if feito { exportar(self.saida, CSV, &self.rascunho[..n]) } else { "Não coube em um CSV." };
            self.rascunho.fill(0);
            self.dizer(recado, false);
        } else if (TOPO..fim).contains(&y) && x >= CABECA {
            let coluna = ((x - CABECA) / COLUNA) as usize;
            if coluna < COLUNAS {
                self.celula = (coluna, self.primeira + ((y - TOPO) / LINHA_A) as usize);
            }
        } else if let Some(i) = (0..GAVETAS_POR_PROGRAMA).find(|i| aba(*i).contem(x, y)) {
            self.salvar();
            if !self.mudou && i != self.aba {
                self.abrir(i);
            }
        }
    }

    fn pintar(&mut self) {
        let (celula, primeira, da_aba) = (self.celula, self.primeira, self.aba);
        let (folha, escrevendo) = (&*self.folha, self.escrevendo.as_ref());
        let (recado, grave) = (self.recado, self.grave);
        self.janela.pintar(|q| {
            q.ret(Ret(0, 0, L, A), FUNDO);
            let nome = Frase::<8>::de(format_args!("{}{}", letra(celula.0), celula.1 + 1));
            q.centro(&COMUM, Ret(8, 9, 60, 34), nome.texto(), ROSA);
            q.ret(BARRA, PAINEL);
            q.contorno(BARRA, if escrevendo.is_some() { ROSA } else { LINHA });
            let texto = escrevendo.map_or(folha.conteudo(celula), |f| f.texto());
            let x = q.texto(&COMUM, BARRA.0 + 12, BARRA.1 + 5, texto, TEXTO);
            if escrevendo.is_some() {
                q.ret(Ret(x + 1, BARRA.1 + 7, 2, 20), ROSA);
            }
            q.botao(B_CSV, "Exportar para Excel", true);

            q.ret(Ret(0, TOPO - LINHA_A, L, LINHA_A), PAINEL);
            q.ret(Ret(0, TOPO, CABECA, VISIVEIS as i32 * LINHA_A), PAINEL);
            for c in 0..COLUNAS {
                let r = Ret(CABECA + c as i32 * COLUNA, TOPO - LINHA_A, COLUNA, LINHA_A);
                q.centro(&COMUM, r, letra(c).encode_utf8(&mut [0; 4]), if c == celula.0 { ROSA } else { SUAVE });
            }
            for i in 0..VISIVEIS {
                let l = primeira + i;
                let y = TOPO + i as i32 * LINHA_A;
                let numero = Frase::<4>::de(format_args!("{}", l + 1));
                q.centro(&COMUM, Ret(0, y, CABECA, LINHA_A), numero.texto(), if l == celula.1 { ROSA } else { SUAVE });
                for c in 0..COLUNAS {
                    q.contorno(Ret(CABECA + c as i32 * COLUNA, y, COLUNA + 1, LINHA_A + 1), 0x2A1624);
                }
                for c in 0..COLUNAS {
                    let r = Ret(CABECA + c as i32 * COLUNA, y, COLUNA, LINHA_A);
                    // Um texto comprido continua por cima das células vazias ao lado.
                    let livres = (c + 1..COLUNAS).take_while(|c| folha.valor((*c, l)) == Valor::Vazio).count();
                    let sobra = if folha.valor((c, l)) == Valor::Texto { livres as i32 * COLUNA } else { 0 };
                    q.recortar(Ret(r.0 + 5, r.1, r.2 - 9 + sobra, r.3));
                    let direita = |t: &str| r.0 + r.2 - 6 - COMUM.medir(t);
                    match folha.valor((c, l)) {
                        Valor::Vazio | Valor::Pendente => {}
                        Valor::Texto => {
                            q.texto(&COMUM, r.0 + 6, y + 1, folha.conteudo((c, l)), TEXTO);
                        }
                        Valor::Numero(n) => {
                            let t = Frase::<48>::de(format_args!("{n}"));
                            // Um número cortado engana; melhor dizer que não coube.
                            let cabe = direita(t.texto()) >= r.0 + 5;
                            let t = if cabe { t.texto() } else { "não coube" };
                            q.texto(&COMUM, direita(t), y + 1, t, if cabe { TEXTO } else { SUAVE });
                        }
                        Valor::Erro(e) => {
                            q.texto(&COMUM, r.0 + 6, y + 1, e.texto(), ALERTA);
                        }
                    }
                    q.recortar(Ret(0, 0, L, A));
                }
            }
            if let Some(i) = celula.1.checked_sub(primeira).filter(|i| *i < VISIVEIS) {
                let r = Ret(CABECA + celula.0 as i32 * COLUNA, TOPO + i as i32 * LINHA_A, COLUNA + 1, LINHA_A + 1);
                q.contorno(r, ROSA);
                q.contorno(Ret(r.0 + 1, r.1 + 1, r.2 - 2, r.3 - 2), ROSA);
            }
            for i in 0..GAVETAS_POR_PROGRAMA {
                let nome = Frase::<16>::de(format_args!("Aba {}", i + 1));
                q.botao(aba(i), nome.texto(), i == da_aba);
            }
            q.ret(Ret(0, A - RODAPE, L, RODAPE), PAINEL);
            q.texto(&COMUM, 16, A - RODAPE + 4, recado, if grave { ALERTA } else { SUAVE });
        });
    }
}

fn aba(i: usize) -> Ret {
    Ret(8 + i as i32 * 88, A - RODAPE - ABAS + 4, 82, 32)
}
