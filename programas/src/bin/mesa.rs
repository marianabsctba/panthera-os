//! Área de trabalho: junta as janelas, mostra o mouse e entrega cada tecla a um só programa.
//!
//! O nome no título vem do sistema, e não do programa: ninguém se passa por outro.
#![no_std]
#![no_main]

use core::arch::asm;
use core::slice;

use escritorio::saida::Frase;
use programas::desenho::*;
use programas::janela::esperar_bruto;
use programas::*;

const PONTOS: usize = MAIOR.0 as usize * MAIOR.1 as usize;
static FUNDO_PRONTO: Unico<[u32; PONTOS]> = Unico::novo([0; PONTOS]);
/// O que está atrás de uma janela em movimento.
static ATRAS: Unico<[u32; PONTOS]> = Unico::novo([0; PONTOS]);

const PAPEL: &[u8] = include_bytes!("../../arte/fundo.rgb");
const PAPEL_LADOS: (i32, i32) = (960, 540);
const PANTERA: &[u8] = include_bytes!("../../arte/pantera.pal");
const PANTERA_LADO: i32 = 640;
const ASSINATURA: &[u8] = include_bytes!("../../../kernel/arte/assinatura.alfa");
const ASSINATURA_LARGURA: i32 = 432;
const ICONES: &[u8] = include_bytes!("../../arte/icones60.bin");
const ICONES_PEQUENOS: &[u8] = include_bytes!("../../arte/icones24.bin");
const CURSORES: &[u8] = include_bytes!("../../arte/cursores.bin");

const TITULO: i32 = 40;
const RAIO: i32 = 12;
const SOMBRA: i32 = 26;
/// Altura ocupada pela barra, com a folga.
const BARRA: i32 = 104;
const ICONE: i32 = 60;
const VAO: i32 = 18;
const PROGRAMAS: usize = programa::NOMES.len();
const VIGIA: usize = programa::VIGIA as usize;

/// Pulsos de 5 ms.
const PACIENCIA: u64 = 1000;
const DURACAO: u64 = 36;
const DUPLO: u64 = 90;
/// Um clique logo depois de o pedido aparecer pode ter sido para outra coisa.
const SUSTO: u64 = 100;

#[derive(Clone, Copy, PartialEq, Eq)]
enum Movimento {
    Abrindo,
    Fechando,
    Minimizando,
}

#[derive(Clone, Copy)]
struct Aberta {
    processo: u64,
    programa: usize,
    /// Posição da janela com o título, e tamanho do conteúdo.
    x: i32,
    y: i32,
    l: i32,
    a: i32,
    menor: (i32, i32),
    /// Parte do conteúdo que o programa já desenhou.
    pintado: (i32, i32),
    pontos: *const u32,
    /// Tamanho que o programa ainda não foi avisado de que tem.
    avisar: bool,
    /// Onde estava antes de ocupar a tela.
    solta: Option<Ret>,
    movimento: Option<(Movimento, u64)>,
    minimizada: bool,
    fechando: bool,
    /// O programa já terminou, e só a imagem continua.
    terminou: bool,
}

impl Aberta {
    fn area(&self) -> Ret {
        Ret(self.x, self.y, self.l, self.a + TITULO)
    }
    fn conteudo(&self) -> Ret {
        Ret(self.x, self.y + TITULO, self.l, self.a)
    }
    fn com_sombra(&self) -> Ret {
        let Ret(x, y, l, a) = self.area();
        // Sobra para a sombra e para o quanto a janela anda nas animações.
        Ret(x - SOMBRA, y - SOMBRA, l + 2 * SOMBRA, a + 2 * SOMBRA + 60)
    }
    /// Minimizar, maximizar e fechar.
    fn botoes(&self) -> [Ret; 3] {
        [2, 1, 0].map(|n| Ret(self.x + self.l - 46 - n * 40, self.y + 5, 34, 30))
    }
    fn muda_de_tamanho(&self) -> bool {
        self.menor != (self.l, self.a) || self.solta.is_some()
    }
    /// Lados sob o mouse: -1, 0 ou 1 em cada direção.
    fn borda(&self, x: i32, y: i32) -> (i32, i32) {
        const PERTO: i32 = 7;
        let r = self.area();
        if !self.muda_de_tamanho() || self.solta.is_some() || !r.crescer(PERTO - 2).contem(x, y) {
            return (0, 0);
        }
        let lado = |p: i32, inicio: i32, tamanho: i32, folga: i32| {
            if p < inicio + folga { -1 } else if p >= inicio + tamanho - folga { 1 } else { 0 }
        };
        let (h, v) = (lado(x, r.0, r.2, PERTO), lado(y, r.1, r.3, PERTO));
        // Perto de um canto, vale a diagonal.
        let largo = 3 * PERTO;
        (if v != 0 { lado(x, r.0, r.2, largo) } else { h }, if h != 0 { lado(y, r.1, r.3, largo) } else { v })
    }
}

struct Pedido {
    processo: u64,
    tipo: u32,
    tamanho: u32,
    chegou: u64,
}

struct Aviso {
    texto: Frase<120>,
    ate: u64,
    /// Um clique nele abre o Vigia.
    do_vigia: bool,
}

#[derive(Clone, Copy)]
enum Arrasto {
    /// Distância do mouse até o canto da janela.
    Mover(i32, i32),
    /// Lados puxados, posição do mouse e área no começo.
    Puxar((i32, i32), (i32, i32), Ret),
    /// Dentro do programa: seleção de texto, por exemplo.
    Dentro,
}

struct Mesa {
    handle: u64,
    l: i32,
    a: i32,
    fundo: &'static [u32],
    atras: &'static mut [u32],
    /// Da mais funda à mais alta. A última recebe o teclado.
    janelas: [Option<Aberta>; PROGRAMAS],
    quantas: usize,
    mouse: (i32, i32),
    apertado: bool,
    ultimo_clique: (i32, i32, u64),
    arrasto: Option<Arrasto>,
    /// Onde a janela vai ficar se o botão for solto agora.
    previa: Option<Ret>,
    pedido: Option<Pedido>,
    aviso: Option<Aviso>,
    /// O Vigia registrou algo que a pessoa ainda não foi ver.
    novidade: bool,
    desligando: Option<u64>,
    hora: (u32, u32),
    /// Segundos e volume, enquanto o microfone está ligado.
    microfone: Option<(u32, u32)>,
    /// Áreas a refazer.
    sujas: [Ret; 6],
}

#[no_mangle]
extern "sysv64" fn efi_main(handle: u64, l: u64, a: u64, com_disco: u64) -> ! {
    if l > MAIOR.0 as u64 || a > MAIOR.1 as u64 {
        sair(saida::ERRADO);
    }
    let (l, a) = (l as i32, a as i32);
    let fundo = &mut FUNDO_PRONTO.tomar()[..(l * a) as usize];
    pintar_fundo(&mut Quadro::novo(fundo, l, l, a), l, a);
    let mut m = Mesa {
        handle,
        l,
        a,
        fundo,
        atras: &mut ATRAS.tomar()[..(l * a) as usize],
        janelas: [None; PROGRAMAS],
        quantas: 0,
        mouse: (l / 2, a / 2),
        apertado: false,
        ultimo_clique: (0, 0, 0),
        arrasto: None,
        previa: None,
        pedido: None,
        aviso: None,
        novidade: false,
        desligando: None,
        hora: (0, 0),
        microfone: None,
        sujas: [Ret::default(); 6],
    };
    if com_disco == 0 {
        m.avisar(Frase::de(format_args!("Sem o disco cifrado: dá para usar, mas nada será salvo.")), false);
    }
    m.sujar(m.tudo());
    loop {
        m.mostrar();
        let mut prazo = m.prazo();
        // Junta o que já chegou, para desenhar uma vez só.
        for _ in 0..32 {
            let Some(e) = esperar_bruto(prazo) else { break };
            m.evento(e);
            prazo = Some(0);
        }
        m.passar_o_tempo();
    }
}

fn pintar_fundo(q: &mut Quadro, l: i32, a: i32) {
    /// Espalha o arredondamento, para o degradê não aparecer em faixas.
    const GRAO: [[u32; 4]; 4] = [[0, 8, 2, 10], [12, 4, 14, 6], [3, 11, 1, 9], [15, 7, 13, 5]];
    let (pl, pa) = PAPEL_LADOS;
    let ponto = |x: i32, y: i32, c: usize| PAPEL[((y * pl + x) * 3) as usize + c] as u32;
    q.cada(Ret(0, 0, l, a), |x, y, _| {
        let (fx, fy) = (x * (pl - 1) * 64 / l, y * (pa - 1) * 64 / a);
        let (x0, y0, dx, dy) = (fx / 64, fy / 64, (fx % 64) as u32, (fy % 64) as u32);
        let grao = GRAO[(y & 3) as usize][(x & 3) as usize] * 256;
        let canal = |c| {
            let cima = ponto(x0, y0, c) * (64 - dx) + ponto(x0 + 1, y0, c) * dx;
            let baixo = ponto(x0, y0 + 1, c) * (64 - dx) + ponto(x0 + 1, y0 + 1, c) * dx;
            (cima * (64 - dy) + baixo * dy + grao) >> 12
        };
        canal(0) << 16 | canal(1) << 8 | canal(2)
    });
    let (x0, y0) = ((l - PANTERA_LADO) / 2, (a - BARRA - PANTERA_LADO) / 2);
    let (paleta, indices) = PANTERA.split_at(768);
    q.cada(Ret(x0, y0, PANTERA_LADO, PANTERA_LADO), |x, y, p| {
        let n = indices[((y - y0) * PANTERA_LADO + x - x0) as usize] as usize * 3;
        // Soma luz: o preto da arte some no fundo.
        let canal = |d: u32, c: u8| ((p >> d & 0xFF) + c as u32 * 230 / 256).min(255) << d;
        canal(16, paleta[n]) | canal(8, paleta[n + 1]) | canal(0, paleta[n + 2])
    });
    let r = Ret(l - ASSINATURA_LARGURA - 30, 26, ASSINATURA_LARGURA, ASSINATURA.len() as i32 / ASSINATURA_LARGURA);
    q.cada(r, |x, y, p| {
        let (n, i) = (x - r.0, y - r.1);
        misturar(p, metal(n * 2 + i * 5), ASSINATURA[(i * ASSINATURA_LARGURA + n) as usize] as u32)
    });
}

impl Mesa {
    fn chamar(&self, numero: u64, b: u64, c: u64) -> u64 {
        chamar(numero, self.handle, b, c)
    }

    fn agora(&self) -> u64 {
        self.chamar(AGORA, 0, 0)
    }

    fn tudo(&self) -> Ret {
        Ret(0, 0, self.l, self.a)
    }

    /// Espaço das janelas que ocupam a tela.
    fn livre(&self) -> Ret {
        Ret(0, 0, self.l, self.a - BARRA)
    }

    fn da_barra(&self) -> Ret {
        let l = PROGRAMAS as i32 * (ICONE + VAO) + VAO;
        // Em tela estreita, a barra abre espaço para o relógio.
        let x = ((self.l - l) / 2).min(self.do_canto().0 - l - 12);
        Ret(x, self.a - 92, l, 80)
    }

    fn icone(&self, i: usize) -> Ret {
        let r = self.da_barra();
        Ret(r.0 + VAO + i as i32 * (ICONE + VAO), r.1 + 9, ICONE, ICONE)
    }

    /// Estado do Vigia, relógio e botão de desligar.
    fn do_canto(&self) -> Ret {
        Ret(self.l - 334, self.a - 80, 310, 56)
    }

    fn do_estado(&self) -> Ret {
        let r = self.do_canto();
        Ret(r.0 + 6, r.1 + 6, 170, 44)
    }

    fn do_desligar(&self) -> Ret {
        let r = self.do_canto();
        Ret(r.0 + r.2 - 52, r.1 + 6, 44, 44)
    }

    /// Aviso de microfone ligado e botão de desligar. Fica onde nenhuma janela alcança.
    fn do_microfone(&self) -> [Ret; 2] {
        let r = Ret(24, self.a - 80, (self.da_barra().0 - 36).min(330), 56);
        [r, Ret(r.0 + r.2 - 92, r.1 + 9, 82, 38)]
    }

    fn do_dialogo(&self) -> [Ret; 3] {
        let (x, y) = ((self.l - 640) / 2, (self.a - 250) / 2);
        [Ret(x, y, 640, 250), Ret(x + 330, y + 186, 136, 42), Ret(x + 478, y + 186, 138, 42)]
    }

    fn do_aviso(&self) -> Ret {
        let l = self.aviso.as_ref().map_or(0, |a| COMUM.medir(a.texto.texto()) + 76);
        Ret((self.l - l) / 2, 24, l, 52)
    }

    /// Qual cursor mostrar e onde ele começa.
    fn cursor(&self) -> (usize, Ret) {
        let (x, y) = self.mouse;
        let lados = match self.arrasto {
            Some(Arrasto::Puxar(lados, ..)) => lados,
            None if self.pedido.is_none() => self.sob(x, y).and_then(|i| self.janelas[i]).map_or((0, 0), |j| j.borda(x, y)),
            _ => (0, 0),
        };
        let n = match lados {
            (0, 0) => return (0, Ret(x - 3, y - 2, 28, 28)),
            (_, 0) => 1,
            (0, _) => 2,
            (h, v) if h == v => 3,
            _ => 4,
        };
        (n, Ret(x - 14, y - 14, 28, 28))
    }

    /// Marca uma área para ser refeita.
    fn sujar(&mut self, r: Ret) {
        let r = r.cruzar(self.tudo());
        if r.vazio() {
            return;
        }
        let junta = self.sujas.iter().position(|s| !s.vazio() && !s.cruzar(r).vazio());
        let vaga = junta.or_else(|| self.sujas.iter().position(|s| s.vazio())).unwrap_or(0);
        self.sujas[vaga] = self.sujas[vaga].juntar(r);
    }

    fn sujar_barra(&mut self) {
        let r = self.da_barra();
        // Sobra em cima para o nome do programa.
        self.sujar(Ret(r.0 - 70, r.1 - 60, r.2 + 140, r.3 + 70));
        self.sujar(self.do_canto().crescer(4));
    }

    fn avisar(&mut self, texto: Frase<120>, do_vigia: bool) {
        self.sujar(self.do_aviso().crescer(SOMBRA));
        self.aviso = Some(Aviso { texto, ate: self.agora() + PACIENCIA, do_vigia });
        self.sujar(self.do_aviso().crescer(SOMBRA));
    }

    fn sem_aviso(&mut self) {
        self.sujar(self.do_aviso().crescer(SOMBRA));
        self.aviso = None;
    }

    fn prazo(&self) -> Option<u64> {
        if self.janelas.iter().flatten().any(|j| j.movimento.is_some()) {
            return Some(1);
        }
        let ate = [self.aviso.as_ref().map(|a| a.ate), self.desligando];
        let ate = ate.into_iter().flatten().min()?;
        Some(ate.saturating_sub(self.agora()).max(1))
    }

    fn passar_o_tempo(&mut self) {
        let agora = self.agora();
        for i in (0..self.quantas).rev() {
            let Some(j) = self.janelas[i] else { continue };
            if j.avisar {
                self.janelas[i] = Some(Aberta { avisar: false, ..j });
                self.chamar(REDIMENSIONAR, j.processo, (j.l as u64) << 32 | j.a as u64);
            }
            let Some((movimento, desde)) = j.movimento else { continue };
            self.sujar(j.com_sombra());
            if agora - desde < DURACAO {
                continue;
            }
            if let Some(j) = self.janelas[i].as_mut() {
                j.movimento = None;
            }
            match movimento {
                Movimento::Abrindo => {}
                Movimento::Minimizando => self.esconder(i),
                Movimento::Fechando => self.remover(i),
            }
        }
        if self.aviso.as_ref().is_some_and(|a| a.ate <= agora) {
            self.sem_aviso();
        }
        let acabou = self.quantas == 0 || self.desligando.is_some_and(|ate| ate <= agora);
        if self.desligando.is_some() && acabou {
            self.chamar(DESLIGAR, 0, 0);
        }
    }

    fn evento(&mut self, e: [u32; 4]) {
        match e[0] {
            evento::PONTEIRO => self.ponteiro(e[1] as i32, e[2] as i32, e[3] == 1),
            evento::TECLA if self.pedido.is_none() => {
                if let Some(j) = self.frente() {
                    self.enviar(j.processo, e);
                }
            }
            evento::RODA if self.pedido.is_none() => {
                let (x, y) = self.mouse;
                if let Some(j) = self.sob(x, y).and_then(|i| self.janelas[i]) {
                    self.enviar(j.processo, e);
                }
            }
            evento::JANELA => self.abriu(e),
            evento::ATUALIZOU => {
                if let Some(j) = self.achar(e[1] as u64).and_then(|i| self.janelas[i].as_mut()) {
                    j.pintado = ((e[2] >> 16) as i32, (e[2] & 0xFFFF) as i32);
                    let area = j.conteudo();
                    if !j.minimizada {
                        self.sujar(area);
                    }
                }
            }
            evento::TERMINOU => self.terminou(e[1] as u64, e[2]),
            evento::HORA => {
                self.hora = (e[1], e[2]);
                self.sujar(self.do_canto());
            }
            evento::ALERTA => {
                self.novidade = true;
                self.avisar(Frase::de(format_args!("O Vigia percebeu algo estranho. Clique aqui para ver.")), true);
                self.sujar_barra();
            }
            evento::MICROFONE => {
                self.microfone = (e[3] == 1).then_some((e[1], e[2]));
                self.sujar(self.do_microfone()[0].crescer(SOMBRA));
            }
            evento::PEDIDO => {
                let chegou = self.agora();
                self.pedido = Some(Pedido { processo: e[1] as u64, tipo: e[2], tamanho: e[3], chegou });
                self.arrasto = None;
                self.previa = None;
                self.sujar(self.tudo());
            }
            _ => {}
        }
    }

    fn frente(&self) -> Option<Aberta> {
        self.janelas[self.quantas.checked_sub(1)?].filter(|j| !j.minimizada && !j.terminou)
    }

    fn achar(&self, processo: u64) -> Option<usize> {
        self.janelas.iter().position(|j| j.is_some_and(|j| j.processo == processo))
    }

    fn do_programa(&self, n: usize) -> Option<usize> {
        self.janelas.iter().position(|j| j.is_some_and(|j| j.programa == n && !j.terminou))
    }

    /// Janela sob o mouse, contando a borda por onde ela é puxada.
    fn sob(&self, x: i32, y: i32) -> Option<usize> {
        self.janelas.iter().rposition(|j| {
            j.is_some_and(|j| !j.minimizada && !j.terminou && (j.area().contem(x, y) || j.borda(x, y) != (0, 0)))
        })
    }

    fn enviar(&self, processo: u64, e: [u32; 4]) {
        self.chamar(ENVIAR, processo, e.as_ptr() as u64);
    }

    fn abriu(&mut self, e: [u32; 4]) {
        let (processo, programa) = ((e[1] & 0xFFFF) as u64, (e[1] >> 16) as usize);
        let endereco = self.chamar(ANEXAR, processo, 0);
        if endereco == NEGADO || programa >= PROGRAMAS || self.quantas == PROGRAMAS {
            return;
        }
        let lados = |n: u32| ((n >> 16) as i32, (n & 0xFFFF) as i32);
        let ((l, a), menor) = (lados(e[2]), lados(e[3]));
        let livre = self.livre();
        // Em tela pequena, a janela nasce no tamanho que couber.
        let (nl, na) = (l.min(livre.2 - 24).max(menor.0), a.min(livre.3 - TITULO - 16).max(menor.1));
        let desvio = self.quantas as i32 * 34 - 34;
        self.janelas[self.quantas] = Some(Aberta {
            processo,
            programa,
            x: ((livre.2 - nl) / 2 + desvio).clamp(0, (livre.2 - nl).max(0)),
            y: ((livre.3 - na - TITULO) / 2 + desvio).clamp(0, (livre.3 - na - TITULO).max(0)),
            l: nl,
            a: na,
            menor,
            pintado: (0, 0),
            pontos: endereco as *const u32,
            avisar: (nl, na) != (l, a),
            solta: None,
            movimento: Some((Movimento::Abrindo, self.agora())),
            minimizada: false,
            fechando: false,
            terminou: false,
        });
        self.quantas += 1;
        self.sujar(self.tudo());
    }

    fn terminou(&mut self, processo: u64, como: u32) {
        if self.pedido.as_ref().is_some_and(|p| p.processo == processo) {
            self.pedido = None;
            self.sujar(self.tudo());
        }
        let agora = self.agora();
        let Some(j) = self.achar(processo).and_then(|i| self.janelas[i].as_mut()) else {
            // Terminou antes de a janela chegar aqui.
            self.chamar(ENCERRAR, processo, 0);
            return;
        };
        j.terminou = true;
        j.movimento = Some((Movimento::Fechando, agora));
        let nome = programa::NOMES[j.programa];
        self.arrasto = None;
        self.previa = None;
        self.sujar_barra();
        match como {
            0 => {}
            2 => self.avisar(Frase::de(format_args!("O Vigia encerrou o programa {nome}: ele fez o que não devia.")), true),
            _ => self.avisar(Frase::de(format_args!("O programa {nome} caiu. Só ele: o resto nem percebeu.")), false),
        }
    }

    /// Tira a janela de um programa que já terminou e devolve a imagem ao kernel.
    fn remover(&mut self, i: usize) {
        let Some(j) = self.janelas[i] else { return };
        self.chamar(ENCERRAR, j.processo, 0);
        self.janelas[i..self.quantas].rotate_left(1);
        self.quantas -= 1;
        self.janelas[self.quantas] = None;
        self.sujar(self.tudo());
    }

    fn trazer(&mut self, i: usize) {
        self.janelas[i..self.quantas].rotate_left(1);
        for j in self.janelas.iter().flatten().map(|j| j.com_sombra()).collect_fixo() {
            self.sujar(j);
        }
        self.sujar_barra();
    }

    /// Manda a janela para o fundo da pilha, sem aparecer.
    fn esconder(&mut self, i: usize) {
        if let Some(j) = self.janelas[i].as_mut() {
            j.minimizada = true;
        }
        self.janelas[..=i].rotate_right(1);
        self.sujar(self.tudo());
    }

    fn minimizar(&mut self, i: usize) {
        let agora = self.agora();
        if let Some(j) = self.janelas[i].as_mut().filter(|j| j.movimento.is_none()) {
            j.movimento = Some((Movimento::Minimizando, agora));
        }
    }

    fn fechar(&mut self, i: usize) {
        let Some(j) = self.janelas[i].as_mut().filter(|j| !j.terminou) else { return };
        let (processo, de_novo) = (j.processo, core::mem::replace(&mut j.fechando, true));
        if de_novo {
            // Segundo pedido: o programa não quis ou não conseguiu sair sozinho.
            self.chamar(ENCERRAR, processo, 0);
        } else {
            self.enviar(processo, [evento::FECHAR, 0, 0, 0]);
        }
    }

    /// Põe a janela em uma área, contando o título.
    fn colocar(&mut self, i: usize, r: Ret, solta: Option<Ret>) {
        let Some(j) = self.janelas[i].as_mut() else { return };
        let antes = j.com_sombra();
        let (l, a) = (r.2.max(j.menor.0), (r.3 - TITULO).max(j.menor.1));
        j.avisar |= (l, a) != (j.l, j.a);
        (j.x, j.y, j.l, j.a, j.solta) = (r.0, r.1, l, a, solta);
        let depois = j.com_sombra();
        self.sujar(antes);
        self.sujar(depois);
    }

    fn maximizar(&mut self, i: usize) {
        let Some(j) = self.janelas[i].filter(|j| j.muda_de_tamanho()) else { return };
        match j.solta {
            Some(antes) => self.colocar(i, antes, None),
            None => self.colocar(i, self.livre(), Some(j.area())),
        }
    }

    /// Onde a janela arrastada até a borda da tela vai encaixar.
    fn encaixe(&self, x: i32, y: i32) -> Option<Ret> {
        let Ret(_, _, l, a) = self.livre();
        if y <= 2 {
            Some(self.livre())
        } else if x <= 2 {
            Some(Ret(0, 0, l / 2, a))
        } else if x >= l - 3 {
            Some(Ret(l / 2, 0, l - l / 2, a))
        } else {
            None
        }
    }

    fn ponteiro(&mut self, x: i32, y: i32, apertado: bool) {
        let antes = self.mouse;
        self.sujar(self.cursor().1);
        self.mouse = (x, y);
        let clicou = apertado && !self.apertado;
        let soltou = !apertado && self.apertado;
        self.apertado = apertado;
        let topo = self.quantas.checked_sub(1);
        match (self.arrasto, topo.and_then(|i| Some((i, self.janelas[i]?)))) {
            (Some(Arrasto::Mover(dx, dy)), Some((i, j))) if apertado => {
                let (dx, dy, r) = match j.solta {
                    // Puxar uma janela que ocupa a tela a devolve ao tamanho dela, sob o mouse.
                    Some(s) if (x - antes.0, y - antes.1) != (0, 0) => {
                        let dx = dx * s.2 / j.l;
                        self.arrasto = Some(Arrasto::Mover(dx, dy));
                        (dx, dy, Ret(0, 0, s.2, s.3))
                    }
                    Some(_) => (dx, dy, Ret::default()),
                    None => (dx, dy, j.area()),
                };
                if !r.vazio() {
                    let alto = (y - dy).clamp(0, self.a - BARRA - TITULO);
                    self.colocar(i, Ret((x - dx).clamp(120 - r.2, self.l - 120), alto, r.2, r.3), None);
                    let previa = self.encaixe(x, y).filter(|_| j.muda_de_tamanho());
                    if previa != self.previa {
                        self.sujar(self.previa.unwrap_or_default().juntar(previa.unwrap_or_default()));
                        self.previa = previa;
                    }
                }
            }
            (Some(Arrasto::Puxar((h, v), (ox, oy), r)), Some((i, j))) if apertado => {
                let puxar = |lado: i32, inicio: i32, tamanho: i32, quanto: i32, menor: i32| match lado {
                    1 => (inicio, (tamanho + quanto).max(menor)),
                    -1 => {
                        let novo = (tamanho - quanto).max(menor);
                        (inicio + tamanho - novo, novo)
                    }
                    _ => (inicio, tamanho),
                };
                let x = x.clamp(0, self.l - 1);
                let y = y.clamp(0, self.a - BARRA);
                let (nx, l) = puxar(h, r.0, r.2, x - ox, j.menor.0);
                let (ny, a) = puxar(v, r.1, r.3, y - oy, j.menor.1 + TITULO);
                let (l, a) = (l.min(MAIOR.0 as i32), a.min(MAIOR.1 as i32));
                self.colocar(i, Ret(nx, ny.max(0), l, a), None);
            }
            (Some(Arrasto::Dentro), Some((_, j))) => self.contar_mouse(&j, x, y),
            _ => {}
        }
        if soltou {
            if let (Some(Arrasto::Mover(..)), Some(r), Some(i)) = (self.arrasto, self.previa.take(), topo) {
                let solta = self.janelas[i].map(|j| Ret(j.x, j.y.max(60), j.l, j.a + TITULO));
                self.colocar(i, r, solta);
                self.sujar(r);
            }
            self.arrasto = None;
        }
        if self.arrasto.is_none() {
            // Avisa a janela em que ele entrou e também a que ele deixou.
            let (velha, nova) = (self.sob(antes.0, antes.1), self.sob(x, y));
            for i in [velha.filter(|v| Some(*v) != nova), nova].into_iter().flatten() {
                if let Some(j) = self.janelas[i] {
                    self.contar_mouse(&j, x, y);
                    if y < j.y + TITULO || antes.1 < j.y + TITULO {
                        let [minimizar, _, fechar] = j.botoes();
                        self.sujar(minimizar.juntar(fechar));
                    }
                }
            }
            let perto = |p: (i32, i32)| p.1 >= self.a - BARRA;
            if perto(antes) || perto((x, y)) {
                self.sujar_barra();
            }
            if self.microfone.is_some() {
                self.sujar(self.do_microfone()[1]);
            }
            if self.pedido.is_some() {
                self.sujar(self.do_dialogo()[1].juntar(self.do_dialogo()[2]));
            }
        }
        self.sujar(self.cursor().1);
        if clicou {
            self.clique(x, y);
        }
    }

    fn contar_mouse(&self, j: &Aberta, x: i32, y: i32) {
        let c = j.conteudo();
        let segura = matches!(self.arrasto, Some(Arrasto::Dentro)) && self.apertado;
        let dentro = segura || c.contem(x, y) && self.sob(x, y).and_then(|i| self.janelas[i]).is_some_and(|k| k.processo == j.processo);
        let (dx, dy) = if dentro { (x - c.0, y - c.1) } else { (-1, -1) };
        self.enviar(j.processo, [evento::MOVEU, dx as u32, dy as u32, segura as u32]);
    }

    fn abrir_ou_trazer(&mut self, n: usize) {
        if n == VIGIA {
            self.novidade = false;
        }
        let agora = self.agora();
        match self.do_programa(n) {
            Some(i) if self.frente().is_some_and(|j| j.programa == n) => self.minimizar(i),
            Some(i) => {
                if let Some(j) = self.janelas[i].as_mut().filter(|j| j.minimizada) {
                    j.minimizada = false;
                    j.movimento = Some((Movimento::Abrindo, agora));
                }
                self.trazer(i);
            }
            None => {
                self.chamar(INICIAR, n as u64, 0);
            }
        }
    }

    fn clique(&mut self, x: i32, y: i32) {
        let agora = self.agora();
        let (ax, ay, quando) = core::mem::replace(&mut self.ultimo_clique, (x, y, agora));
        let duplo = agora - quando < DUPLO && (x - ax).abs() < 6 && (y - ay).abs() < 6;
        // Antes de tudo, até de uma pergunta aberta: desligar o microfone sempre funciona.
        if self.microfone.is_some() && self.do_microfone()[1].contem(x, y) {
            self.chamar(DESLIGAR_MICROFONE, 0, 0);
            self.microfone = None;
            self.sujar(self.do_microfone()[0].crescer(SOMBRA));
            return;
        }
        if let Some(p) = &self.pedido {
            let [_, nao, sim] = self.do_dialogo();
            if agora - p.chegou > SUSTO && (nao.contem(x, y) || sim.contem(x, y)) {
                let feito = self.chamar(LIBERAR, p.processo, sim.contem(x, y) as u64);
                if p.tipo as u64 == MICROFONE && feito == 1 {
                    self.microfone = Some((0, 0));
                }
                self.pedido = None;
                self.sujar(self.tudo());
            }
            return;
        }
        if self.do_aviso().contem(x, y) {
            let do_vigia = self.aviso.as_ref().is_some_and(|a| a.do_vigia);
            self.sem_aviso();
            if do_vigia && self.frente().is_none_or(|j| j.programa != VIGIA) {
                self.abrir_ou_trazer(VIGIA);
            }
            return;
        }
        if self.do_desligar().contem(x, y) {
            self.desligando = Some(agora + PACIENCIA);
            self.avisar(Frase::de(format_args!("Guardando tudo e apagando a luz...")), false);
            (0..self.quantas).for_each(|i| self.fechar(i));
            return;
        }
        if self.do_estado().contem(x, y) {
            return self.abrir_ou_trazer(VIGIA);
        }
        if let Some(n) = (0..PROGRAMAS).find(|n| self.icone(*n).crescer(VAO / 2).contem(x, y)) {
            return self.abrir_ou_trazer(n);
        }
        let Some(i) = self.sob(x, y) else { return };
        if i + 1 != self.quantas {
            self.trazer(i);
        }
        let topo = self.quantas - 1;
        let Some(j) = self.janelas[topo] else { return };
        let botao = j.botoes().iter().position(|b| b.contem(x, y));
        let borda = j.borda(x, y);
        match botao {
            Some(0) => self.minimizar(topo),
            Some(1) => self.maximizar(topo),
            Some(_) => self.fechar(topo),
            None if borda != (0, 0) => self.arrasto = Some(Arrasto::Puxar(borda, (x, y), j.area())),
            None if y < j.y + TITULO && duplo => self.maximizar(topo),
            None if y < j.y + TITULO => self.arrasto = Some(Arrasto::Mover(x - j.x, y - j.y)),
            None => {
                self.arrasto = Some(Arrasto::Dentro);
                let (x, y) = (x - j.x, y - j.y - TITULO);
                self.enviar(j.processo, [evento::CLIQUE, x as u32, y as u32, 1 + duplo as u32]);
            }
        }
    }

    /// Refaz as áreas marcadas e as mostra.
    fn mostrar(&mut self) {
        for r in core::mem::take(&mut self.sujas) {
            if !r.vazio() {
                self.compor(r);
                self.chamar(MOSTRAR, (r.0 as u64) << 32 | r.1 as u64, (r.2 as u64) << 32 | r.3 as u64);
            }
        }
    }

    /// Redesenha uma área, de baixo para cima.
    fn compor(&mut self, area: Ret) {
        let agora = self.agora();
        // SAFETY: o kernel mapeou o rascunho da tela com este tamanho, só para este programa, e
        // esta é a única referência a ele.
        let tela = unsafe { slice::from_raw_parts_mut(TELA as *mut u32, (self.l * self.a) as usize) };
        let mut q = Quadro::novo(tela, self.l, self.l, self.a);
        q.recortar(area);
        // O que uma janela cobre por inteiro não precisa ser desenhado.
        let tapada = |j: &Aberta| {
            let c = j.conteudo();
            !j.minimizada && j.movimento.is_none() && Ret(c.0, c.1, c.2, c.3 - RAIO).cobre(area)
        };
        let primeira = self.janelas.iter().rposition(|j| j.as_ref().is_some_and(tapada));
        if primeira.is_none() {
            for y in area.1..area.1 + area.3 {
                let inicio = (y * self.l + area.0) as usize;
                q.faixa(area.0, y, area.2).1.copy_from_slice(&self.fundo[inicio..inicio + area.2 as usize]);
            }
        }
        for i in primeira.unwrap_or(0)..self.quantas {
            let Some(j) = self.janelas[i].filter(|j| !j.minimizada) else { continue };
            let na_frente = i + 1 == self.quantas;
            match j.movimento {
                None => pintar_janela(&mut q, &j, na_frente, self.mouse),
                Some((movimento, desde)) => {
                    let t = ((agora - desde) * 256 / DURACAO).min(256) as i32;
                    // Começa rápido e chega devagar.
                    let t = 256 - (256 - t) * (256 - t) / 256;
                    let (visto, desce) = match movimento {
                        Movimento::Abrindo => (t, (256 - t) * 26 / 256),
                        Movimento::Fechando => (256 - t, t * 14 / 256),
                        Movimento::Minimizando => (256 - t, t * 56 / 256),
                    };
                    let r = j.com_sombra().cruzar(area);
                    let atras = &mut self.atras;
                    let l = self.l;
                    let lugar = |x: i32, y: i32| (y * l + x) as usize;
                    q.cada(r, |x, y, p| {
                        atras[lugar(x, y)] = p;
                        p
                    });
                    pintar_janela(&mut q, &Aberta { y: j.y + desce, ..j }, na_frente, self.mouse);
                    q.cada(r, |x, y, p| misturar(atras[lugar(x, y)], p, visto.min(255) as u32));
                }
            }
        }
        if let Some(r) = self.previa {
            let r = r.crescer(-8);
            q.cantos(r, RAIO, 60, |_, _| ROSA);
            q.contorno(r, RAIO, |x| metal(x * 2));
        }
        self.pintar_barra(&mut q);
        self.pintar_canto(&mut q);
        self.pintar_aviso(&mut q);
        self.pintar_pedido(&mut q);
        self.pintar_microfone(&mut q);
        let (n, r) = self.cursor();
        q.imagem(r.0, r.1, 28, &CURSORES[n * 28 * 28 * 4..]);
    }

    /// Painel de vidro escuro, com brilho metálico na borda.
    fn vidro(q: &mut Quadro, r: Ret, raio: i32) {
        q.sombra(Ret(r.0, r.1 + 8, r.2, r.3), 18, 150);
        q.cantos(r, raio, 214, |_, _| 0x170C15);
        q.contorno(r, raio, |x| misturar(0x2A1525, metal(x * 2), 120));
    }

    fn pintar_barra(&self, q: &mut Quadro) {
        let r = self.da_barra();
        if q.recorte().cruzar(Ret(r.0 - 70, r.1 - 60, r.2 + 140, r.3 + 90)).vazio() {
            return;
        }
        Self::vidro(q, r, 22);
        let frente = self.frente().map(|j| j.programa);
        for (n, nome) in programa::NOMES.iter().enumerate() {
            let i = self.icone(n);
            let sobre = self.pedido.is_none() && self.arrasto.is_none() && i.crescer(VAO / 2).contem(self.mouse.0, self.mouse.1);
            let sobe = if sobre { 7 } else { 0 };
            if sobre {
                q.sombra(Ret(i.0 + 4, i.1 + 6, i.2 - 8, i.3 - 6), 10, 170);
            }
            q.imagem(i.0, i.1 - sobe, ICONE, &ICONES[n * (ICONE * ICONE * 4) as usize..]);
            if self.do_programa(n).is_some() {
                let l = if frente == Some(n) { 22 } else { 6 };
                q.cantos(Ret(i.0 + (ICONE - l) / 2, r.1 + r.3 - 8, l, 4), 2, 255, |x, _| if l > 6 { metal(x * 14) } else { SUAVE });
            }
            if sobre {
                let l = FORTE.medir(nome) + 28;
                let balao = Ret(i.0 + (ICONE - l) / 2, i.1 - 52, l, 34);
                q.cantos(balao, 10, 240, |_, _| 0x2A1424);
                q.contorno(balao, 10, |_| 0x6B3A5B);
                q.centro(&FORTE, balao, nome, TEXTO);
            }
        }
    }

    fn pintar_canto(&self, q: &mut Quadro) {
        let r = self.do_canto();
        if q.recorte().cruzar(r.crescer(SOMBRA)).vazio() {
            return;
        }
        Self::vidro(q, r, 18);
        let sobre = |b: Ret| self.pedido.is_none() && b.contem(self.mouse.0, self.mouse.1);
        let (estado, desligar) = (self.do_estado(), self.do_desligar());
        if sobre(estado) {
            q.cantos(estado, 13, 255, |_, _| REALCE);
        }
        let (cor, texto) = if self.novidade { (ALERTA, "Vigia: veja isto") } else { (CERTO, "Vigia de olho") };
        q.cantos(Ret(estado.0 + 12, estado.1 + 17, 10, 10), 5, 255, |_, _| cor);
        q.texto(&PEQUENA, estado.0 + 32, estado.1 + 11, texto, if self.novidade { ALERTA } else { TEXTO });
        let hora = Frase::<8>::de(format_args!("{:02}:{:02}", self.hora.0, self.hora.1));
        q.centro(&FORTE, Ret(estado.0 + estado.2, r.1, desligar.0 - estado.0 - estado.2, r.3), hora.texto(), TEXTO);
        if sobre(desligar) {
            q.cantos(desligar, 13, 255, |_, _| 0x8E1A5C);
        }
        // Símbolo de desligar: um anel aberto em cima e um traço.
        let (cx, cy) = (desligar.0 + 22, desligar.1 + 23);
        q.cada(Ret(cx - 10, cy - 10, 20, 20), |x, y, p| {
            let (dx, dy) = (2 * (x - cx) + 1, 2 * (y - cy) + 1);
            let d = ((dx * dx + dy * dy) * 64).isqrt();
            let anel = (255 - ((d - 136).abs() - 8).max(0) * 16).clamp(0, 255);
            let aberto = dy < 0 && dx.abs() < 8;
            misturar(p, TEXTO, if aberto { 0 } else { anel as u32 })
        });
        q.ret(Ret(cx - 1, cy - 11, 2, 11), TEXTO);
    }

    fn pintar_aviso(&self, q: &mut Quadro) {
        let Some(a) = &self.aviso else { return };
        let r = self.do_aviso();
        Self::vidro(q, r, 16);
        let cor = if a.do_vigia { ALERTA } else { ROSA };
        q.cantos(Ret(r.0 + 22, r.1 + 21, 10, 10), 5, 255, |_, _| cor);
        q.texto(&COMUM, r.0 + 46, r.1 + 13, a.texto.texto(), TEXTO);
    }

    fn pintar_microfone(&self, q: &mut Quadro) {
        let Some((segundos, volume)) = self.microfone else { return };
        let [r, parar] = self.do_microfone();
        Self::vidro(q, r, 18);
        q.contorno(r, 18, |_| ALERTA);
        q.cantos(Ret(r.0 + 18, r.1 + 15, 12, 12), 6, 255, |_, _| ALERTA);
        let texto = Frase::<40>::de(format_args!("Gravando {}:{:02}", segundos / 60, segundos % 60));
        q.texto(&FORTE, r.0 + 40, r.1 + 6, texto.texto(), TEXTO);
        let trilho = Ret(r.0 + 18, r.1 + 38, parar.0 - r.0 - 34, 6);
        q.cantos(trilho, 3, 255, |_, _| 0x3A2131);
        let cheio = Ret(trilho.0, trilho.1, trilho.2 * volume.min(255) as i32 / 255, trilho.3);
        if cheio.2 > 6 {
            q.cantos(cheio, 3, 255, |x, _| metal(x * 3));
        }
        q.botao(parar, "Parar", true);
    }

    fn pintar_pedido(&self, q: &mut Quadro) {
        let Some(p) = &self.pedido else { return };
        q.veu(self.tudo(), 0, 150);
        let [r, nao, sim] = self.do_dialogo();
        let janela = self.achar(p.processo).and_then(|i| self.janelas[i]);
        let nome = janela.map_or("Um comando", |j| programa::NOMES[j.programa]);
        let segundos = voz::segundos(p.tamanho as usize);
        let (titulo, linhas, botoes) = match p.tipo as u64 {
            MICROFONE => (
                Frase::<64>::de(format_args!("{nome} quer ligar o microfone")),
                [Frase::<96>::de(format_args!("A voz vai cifrada para o disco, e nem o programa a ouve.")),
                 Frase::de(format_args!("Um aviso fica na tela enquanto ele estiver ligado."))],
                ["Não deixar", "Gravar"],
            ),
            APAGAR_VOZ => (
                Frase::de(format_args!("{nome} quer apagar uma gravação")),
                [if p.tamanho == ADULTERADA as u32 {
                    Frase::de(format_args!("Ela foi alterada por fora e já não toca."))
                 } else {
                    Frase::de(format_args!("São {}:{:02} de voz.", segundos / 60, segundos % 60))
                 },
                 Frase::de(format_args!("Não tem volta: a chave dela deixa de existir."))],
                ["Manter", "Apagar"],
            ),
            tipo => (
                Frase::de(format_args!("{nome} quer mandar um {} para fora", if tipo == CSV { "CSV" } else { "PDF" })),
                [Frase::de(format_args!(
                    "São {} KB{}, sem nome, data nem autor escondidos.", p.tamanho.div_ceil(1024),
                    if tipo == PDF_COM_VOZ { " com a sua voz" } else { "" }
                 )),
                 Frase::de(format_args!("Fora daqui ele não fica cifrado. Nada sai sem o seu clique."))],
                ["Não deixar", "Deixar sair"],
            ),
        };
        q.sombra(r, SOMBRA, 200);
        q.cartao(r, 18, PAINEL);
        q.contorno(r, 18, |x| metal(x * 2));
        q.texto(&GRANDE, r.0 + 28, r.1 + 22, titulo.texto(), TEXTO);
        for (n, linha) in linhas.iter().enumerate() {
            q.texto(&COMUM, r.0 + 28, r.1 + 80 + n as i32 * 28, linha.texto(), SUAVE);
        }
        q.botao(nao, botoes[0], false);
        q.botao(sim, botoes[1], true);
    }
}

/// Copia as poucas áreas de um percurso, para poder alterar a mesa enquanto as usa.
trait ColetarFixo {
    fn collect_fixo(self) -> [Ret; PROGRAMAS];
}

impl<I: Iterator<Item = Ret>> ColetarFixo for I {
    fn collect_fixo(self) -> [Ret; PROGRAMAS] {
        let mut v = [Ret::default(); PROGRAMAS];
        v.iter_mut().zip(self).for_each(|(v, r)| *v = r);
        v
    }
}

fn pintar_janela(q: &mut Quadro, j: &Aberta, na_frente: bool, mouse: (i32, i32)) {
    let r = j.area();
    if q.recorte().cruzar(j.com_sombra()).vazio() {
        return;
    }
    let raio = if j.solta.is_some() { 1 } else { RAIO };
    // Quando só o conteúdo mudou, não há sombra nem título para refazer.
    let c = j.conteudo();
    if !Ret(c.0, c.1, c.2, c.3 - raio).cobre(q.recorte()) {
        if j.solta.is_none() {
            q.sombra(Ret(r.0, r.1 + 10, r.2, r.3), SOMBRA - 10, if na_frente { 170 } else { 110 });
        }
        pintar_titulo(q, j, na_frente, mouse, raio);
    }
    let pronto = Ret(c.0, c.1, j.pintado.0.min(c.2), j.pintado.1.min(c.3));
    let reto = Ret(c.0, c.1, c.2, c.3 - raio);
    // Enquanto o programa não redesenha no tamanho novo, sobra um pedaço vazio.
    if pronto != c {
        q.ret(Ret(c.0 + pronto.2, c.1, c.2 - pronto.2, reto.3), FUNDO);
        q.ret(Ret(c.0, c.1 + pronto.3, c.2, reto.3 - pronto.3), FUNDO);
    }
    let visivel = pronto.cruzar(reto).cruzar(q.recorte());
    for y in visivel.1..visivel.1 + visivel.3 {
        let (x, pontos) = q.faixa(visivel.0, y, visivel.2);
        copiar(j, x - c.0, y - c.1, pontos);
    }
    // As últimas linhas seguem a curva dos cantos.
    let baixo = Ret(c.0, reto.1 + reto.3, c.2, raio).cruzar(q.recorte());
    for y in baixo.1..baixo.1 + baixo.3 {
        let mut linha = [FUNDO; LINHA];
        let largura = pronto.2.min(baixo.0 - c.0 + baixo.2);
        if y - c.1 < pronto.3 && largura > 0 {
            copiar(j, 0, y - c.1, &mut linha[..largura as usize]);
        }
        q.cada(Ret(baixo.0, y, baixo.2, 1), |x, _, p| {
            let dx = (c.0 + raio - 1 - x).max(x - (c.0 + c.2 - raio));
            misturar(p, linha[(x - c.0) as usize], if dx < 0 { 255 } else { curva(dx, y - reto.1 - reto.3, raio) })
        });
    }
    if j.solta.is_none() {
        q.contorno(r, raio, |x| if na_frente { misturar(0x4A2540, metal(x * 2), 150) } else { LINHA_FRACA });
    }
}

const LINHA_FRACA: u32 = 0x33202D;

fn curva(dx: i32, dy: i32, raio: i32) -> u32 {
    let (x, y) = (dx * 16 + 8, dy * 16 + 8);
    ((raio * 16 + 8 - (x * x + y * y).isqrt()) * 16).clamp(0, 255) as u32
}

fn pintar_titulo(q: &mut Quadro, j: &Aberta, na_frente: bool, mouse: (i32, i32), raio: i32) {
    let r = j.area();
    let antes = q.recorte();
    let titulo = Ret(r.0, r.1, r.2, TITULO);
    q.recortar(titulo.cruzar(antes));
    if !q.recorte().vazio() {
        // Mais alto do que o título: os cantos de baixo dele ficam fora do recorte.
        let (claro, escuro) = if na_frente { (0x4A2040, 0x2A1424) } else { (0x24161F, 0x1C1119) };
        q.cantos(Ret(r.0, r.1, r.2, TITULO + raio), raio, 244, |_, y| misturar(claro, escuro, ((y - r.1) * 255 / TITULO).min(255) as u32));
        if na_frente {
            q.traco(Ret(r.0 + raio, r.1, r.2 - 2 * raio, 1));
        }
        let cor = if na_frente { TEXTO } else { SUAVE };
        q.imagem(r.0 + 13, r.1 + 8, 24, &ICONES_PEQUENOS[j.programa * 24 * 24 * 4..]);
        q.texto(&FORTE, r.0 + 47, r.1 + 7, programa::NOMES[j.programa], cor);
        for (n, b) in j.botoes().into_iter().enumerate() {
            if b.contem(mouse.0, mouse.1) {
                q.cartao(b, 8, if n == 2 { 0xC2237F } else { 0x5A2A4A });
            }
            let (cx, cy) = (b.0 + b.2 / 2, b.1 + b.3 / 2);
            match n {
                0 => q.ret(Ret(cx - 6, cy, 12, 2), cor),
                1 if !j.muda_de_tamanho() => q.contorno(Ret(cx - 6, cy - 6, 12, 12), 3, |_| 0x5A4452),
                1 => q.contorno(Ret(cx - 6, cy - 6, 12, 12), 3, |_| cor),
                _ => q.cada(Ret(cx - 6, cy - 6, 12, 12), |x, y, p| {
                    let (dx, dy) = (x - cx + 6, y - cy + 6);
                    let perto = (dx - dy).abs().min((dx + dy - 11).abs());
                    misturar(p, cor, match perto { 0 => 255, 1 => 90, _ => 0 })
                }),
            }
        }
    }
    q.recortar(antes);
}

/// Copia um trecho de linha da imagem de uma janela.
fn copiar(j: &Aberta, x: i32, y: i32, destino: &mut [u32]) {
    assert!(x >= 0 && y >= 0 && x as usize + destino.len() <= LINHA && y < MAIOR.1 as i32);
    // SAFETY: a janela tem `LINHA * MAIOR.1` pontos mapeados para leitura até a mesa os devolver,
    // e o trecho está dentro, conferido acima. O programa pode mudá-los a qualquer momento: a
    // cópia em assembly não cria referência a eles nem deixa o compilador supor nada.
    unsafe {
        let origem = j.pontos.add(y as usize * LINHA + x as usize);
        asm!("rep movsd", inout("rsi") origem => _, inout("rdi") destino.as_mut_ptr() => _,
            inout("rcx") destino.len() => _, options(nostack, preserves_flags));
    }
}
