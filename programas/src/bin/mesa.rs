//! Área de trabalho: junta as janelas, mostra o mouse e entrega cada tecla a um só programa.
//!
//! O nome no título vem do sistema, e não do programa: ninguém se passa por outro.
#![no_std]
#![no_main]

use core::slice;

use escritorio::saida::Frase;
use programas::desenho::*;
use programas::janela::esperar_bruto;
use programas::*;

const MAX_LARGURA: usize = 1920;
const MAX_ALTURA: usize = 1200;
static FUNDO_PRONTO: Unico<[u32; MAX_LARGURA * MAX_ALTURA]> = Unico::novo([0; MAX_LARGURA * MAX_ALTURA]);

const PANTERA: &[u8] = include_bytes!("../../../kernel/arte/pantera.pal");
const PANTERA_LADO: i32 = 480;
const ASSINATURA: &[u8] = include_bytes!("../../../kernel/arte/assinatura.alfa");
const ASSINATURA_LARGURA: i32 = 432;

const BARRA: i32 = 52;
const TITULO: i32 = 34;
const PROGRAMAS: usize = programa::NOMES.len();
/// Cerca de quatro segundos.
const PACIENCIA: u64 = 800;

const CURSOR: [&[u8]; 17] = [
    b"X", b"XX", b"X.X", b"X..X", b"X...X", b"X....X", b"X.....X", b"X......X", b"X.......X",
    b"X........X", b"X.....XXXXX", b"X..X..X", b"X.X X..X", b"XX  X..X", b"X    X..X", b"     X..X",
    b"      XX",
];

#[derive(Clone, Copy)]
struct Aberta {
    processo: u64,
    programa: usize,
    x: i32,
    y: i32,
    l: i32,
    a: i32,
    pontos: *const u32,
    fechando: bool,
}

impl Aberta {
    fn area(&self) -> Ret {
        Ret(self.x, self.y, self.l + 2, self.a + TITULO + 1)
    }
    fn xis(&self) -> Ret {
        Ret(self.x + self.l - 44, self.y + 1, 45, TITULO - 1)
    }
}

struct Pedido {
    processo: u64,
    tipo: u32,
    tamanho: u32,
}

struct Mesa {
    handle: u64,
    l: i32,
    a: i32,
    fundo: &'static [u32],
    tela: &'static mut [u32],
    /// Da mais funda à mais alta. A última recebe o teclado.
    janelas: [Option<Aberta>; PROGRAMAS],
    quantas: usize,
    mouse: (i32, i32),
    apertado: bool,
    arrasto: Option<(i32, i32)>,
    pedido: Option<Pedido>,
    aviso: Option<Frase<96>>,
    desligando: bool,
    hora: (u32, u32),
}

#[no_mangle]
extern "sysv64" fn efi_main(handle: u64, l: u64, a: u64, com_disco: u64) -> ! {
    if l as usize > MAX_LARGURA || a as usize > MAX_ALTURA {
        sair(saida::ERRADO);
    }
    let (l, a) = (l as i32, a as i32);
    let fundo = &mut FUNDO_PRONTO.tomar()[..(l * a) as usize];
    pintar_fundo(&mut Quadro::novo(fundo, l, a), l, a);
    // SAFETY: o kernel mapeou o rascunho da tela com este tamanho, só para este programa.
    let tela = unsafe { slice::from_raw_parts_mut(TELA as *mut u32, (l * a) as usize) };
    let mut m = Mesa {
        handle,
        l,
        a,
        fundo,
        tela,
        janelas: [None; PROGRAMAS],
        quantas: 0,
        mouse: (l / 2, a / 2),
        apertado: false,
        arrasto: None,
        pedido: None,
        aviso: None,
        desligando: false,
        hora: (0, 0),
    };
    if com_disco == 0 {
        m.aviso = Some(Frase::de(format_args!("Sem o disco cifrado: dá para usar, mas nada será salvo.")));
    }
    m.compor(Ret(0, 0, l, a));
    loop {
        let prazo = (m.aviso.is_some() || m.desligando).then_some(PACIENCIA);
        match esperar_bruto(prazo) {
            Some(e) => m.evento(e),
            None if m.desligando => m.chamar(DESLIGAR, 0, 0),
            None => m.avisar(None),
        }
        if m.desligando && m.quantas == 0 {
            m.chamar(DESLIGAR, 0, 0);
        }
    }
}

fn pintar_fundo(q: &mut Quadro, l: i32, a: i32) {
    let brilho = |x: i32, y: i32, cx: i32, cy: i32, r: i32, max: i32| {
        let d = ((x - cx).pow(2) + (y - cy).pow(2)) / 64;
        let r = r * r / 64;
        if d >= r { 0 } else { (max * ((r - d) * 255 / r).pow(2) / 65_025) as u32 }
    };
    for y in 0..a {
        for (x, p) in q.faixa(0, y, l).1.iter_mut().enumerate() {
            let x = x as i32;
            let c = misturar(0x16060F, 0x0A0612, (y * 255 / a) as u32);
            let c = misturar(c, ROSA, brilho(x, y, l * 4 / 5, a / 6, l * 2 / 5, 46));
            *p = misturar(c, 0x9646FF, brilho(x, y, l / 8, a * 7 / 8, l * 2 / 5, 42));
        }
    }
    let (x0, y0) = ((l - PANTERA_LADO) / 2, (a - BARRA - PANTERA_LADO) / 2 - 30);
    let (paleta, indices) = PANTERA.split_at(768);
    for (y, linha) in indices.as_chunks::<{ PANTERA_LADO as usize }>().0.iter().enumerate() {
        let (_, pontos) = q.faixa(x0, y0 + y as i32, PANTERA_LADO);
        for (p, n) in pontos.iter_mut().zip(linha) {
            let c = &paleta[*n as usize * 3..][..3];
            // Fica com o mais claro de cada canal: o preto da arte some no fundo.
            let canal = |d: u32, c: u8| (*p >> d & 0xFF).max(c as u32) << d;
            *p = canal(16, c[0]) | canal(8, c[1]) | canal(0, c[2]);
        }
    }
    let base = a - BARRA;
    let frase = Ret(0, base - 84, l, 24);
    q.centro(&COMUM, frase, "Escolha um programa aqui embaixo. Eu não mordo. Quem morde é a isca.", SUAVE);
    let (x, y) = (l - ASSINATURA_LARGURA - 24, base - ASSINATURA.len() as i32 / ASSINATURA_LARGURA - 14);
    for (i, linha) in ASSINATURA.as_chunks::<{ ASSINATURA_LARGURA as usize }>().0.iter().enumerate() {
        let (_, pontos) = q.faixa(x, y + i as i32, ASSINATURA_LARGURA);
        for (n, (p, alfa)) in pontos.iter_mut().zip(linha).enumerate() {
            *p = misturar(*p, metal(n as i32 * 2 + i as i32 * 5), *alfa as u32);
        }
    }
}

impl Mesa {
    fn chamar(&self, numero: u64, b: u64, c: u64) {
        chamar(numero, self.handle, b, c);
    }

    fn tudo(&self) -> Ret {
        Ret(0, 0, self.l, self.a)
    }

    fn da_barra(&self) -> Ret {
        Ret(0, self.a - BARRA, self.l, BARRA)
    }

    fn botao_do_programa(&self, i: usize) -> Ret {
        Ret(190 + i as i32 * 146, self.a - BARRA + 9, 138, 34)
    }

    fn botao_desligar(&self) -> Ret {
        Ret(self.l - 190, self.a - BARRA + 9, 110, 34)
    }

    fn do_dialogo(&self) -> [Ret; 3] {
        let (x, y) = ((self.l - 620) / 2, (self.a - 230) / 2);
        [Ret(x, y, 620, 230), Ret(x + 330, y + 170, 130, 38), Ret(x + 470, y + 170, 130, 38)]
    }

    fn do_aviso(&self) -> Ret {
        let texto = self.aviso.as_ref().map_or("", |f| f.texto());
        let l = COMUM.medir(texto) + 48;
        Ret((self.l - l) / 2, 20, l, 44)
    }

    fn do_mouse(&self) -> Ret {
        Ret(self.mouse.0, self.mouse.1, 12, CURSOR.len() as i32)
    }

    fn avisar(&mut self, texto: Option<Frase<96>>) {
        let antes = self.do_aviso();
        self.aviso = texto;
        self.compor(antes.juntar(self.do_aviso()));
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
                if let Some(i) = self.sob(x, y) {
                    self.enviar(self.janelas[i].map_or(0, |j| j.processo), e);
                }
            }
            evento::JANELA => self.abriu(e),
            evento::ATUALIZOU => {
                if let Some(i) = self.achar(e[1] as u64) {
                    let area = self.janelas[i].map_or(Ret::default(), |j| j.area());
                    self.compor(area);
                }
            }
            evento::TERMINOU => self.terminou(e[1] as u64, e[2] == 1),
            evento::HORA => {
                self.hora = (e[1], e[2]);
                self.compor(Ret(self.l - 76, self.a - BARRA, 76, BARRA));
            }
            evento::PEDIDO => {
                self.pedido = Some(Pedido { processo: e[1] as u64, tipo: e[2], tamanho: e[3] });
                self.arrasto = None;
                self.compor(self.tudo());
            }
            _ => {}
        }
    }

    fn frente(&self) -> Option<Aberta> {
        self.janelas[self.quantas.checked_sub(1)?]
    }

    fn achar(&self, processo: u64) -> Option<usize> {
        self.janelas.iter().position(|j| j.is_some_and(|j| j.processo == processo))
    }

    fn sob(&self, x: i32, y: i32) -> Option<usize> {
        self.janelas.iter().rposition(|j| j.is_some_and(|j| j.area().contem(x, y)))
    }

    fn enviar(&self, processo: u64, e: [u32; 4]) {
        self.chamar(ENVIAR, processo, e.as_ptr() as u64);
    }

    fn abriu(&mut self, e: [u32; 4]) {
        let (processo, programa) = (e[1] as u64, e[2] as usize);
        let endereco = chamar(ANEXAR, self.handle, processo, 0);
        if endereco == NEGADO || programa >= PROGRAMAS || self.quantas == PROGRAMAS {
            return;
        }
        let (l, a) = ((e[3] >> 16) as i32, (e[3] & 0xFFFF) as i32);
        let desvio = (self.quantas as i32 - 1) * 26;
        let livre = self.a - BARRA - a - TITULO;
        self.janelas[self.quantas] = Some(Aberta {
            processo,
            programa,
            x: ((self.l - l) / 2 + desvio).max(0),
            y: (livre / 2 + desvio).clamp(0, livre.max(0)),
            l,
            a,
            pontos: endereco as *const u32,
            fechando: false,
        });
        self.quantas += 1;
        self.compor(self.tudo());
    }

    fn terminou(&mut self, processo: u64, caiu: bool) {
        if let Some(i) = self.achar(processo) {
            let nome = self.janelas[i].map_or("", |j| programa::NOMES[j.programa]);
            if caiu {
                self.aviso = Some(Frase::de(format_args!("{nome} caiu. Só ele: o resto nem percebeu.")));
            }
            self.janelas[i..].rotate_left(1);
            self.janelas[PROGRAMAS - 1] = None;
            self.quantas -= 1;
            self.arrasto = None;
        }
        if self.pedido.as_ref().is_some_and(|p| p.processo == processo) {
            self.pedido = None;
        }
        // Devolve a imagem, que ficou com a área de trabalho.
        self.chamar(ENCERRAR, processo, 0);
        self.compor(self.tudo());
    }

    fn trazer(&mut self, i: usize) {
        self.janelas[i..self.quantas].rotate_left(1);
        self.compor(self.tudo());
    }

    fn fechar(&mut self, i: usize) {
        let Some(j) = self.janelas[i].as_mut() else { return };
        if core::mem::replace(&mut j.fechando, true) {
            // Segundo pedido: o programa não quis ou não conseguiu sair sozinho.
            chamar(ENCERRAR, self.handle, j.processo, 0);
        } else {
            let processo = j.processo;
            self.enviar(processo, [evento::FECHAR, 0, 0, 0]);
        }
    }

    fn ponteiro(&mut self, x: i32, y: i32, apertado: bool) {
        let antes = self.do_mouse();
        self.mouse = (x, y);
        let clicou = apertado && !self.apertado;
        self.apertado = apertado;
        let mut mudou = antes.juntar(self.do_mouse());
        if !apertado {
            self.arrasto = None;
        }
        if let (Some((dx, dy)), Some(i)) = (self.arrasto, self.quantas.checked_sub(1)) {
            let (l, base) = (self.l, self.a - BARRA - TITULO);
            if let Some(j) = self.janelas[i].as_mut() {
                mudou = mudou.juntar(j.area());
                (j.x, j.y) = ((x - dx).clamp(80 - j.l, l - 80), (y - dy).clamp(0, base));
                mudou = mudou.juntar(j.area());
            }
        }
        self.compor(mudou);
        if clicou {
            self.clique(x, y);
        }
    }

    fn clique(&mut self, x: i32, y: i32) {
        if let Some(p) = &self.pedido {
            let [_, nao, sim] = self.do_dialogo();
            if nao.contem(x, y) || sim.contem(x, y) {
                self.chamar(LIBERAR, p.processo, sim.contem(x, y) as u64);
                self.pedido = None;
                self.compor(self.tudo());
            }
            return;
        }
        if self.aviso.is_some() && self.do_aviso().contem(x, y) {
            return self.avisar(None);
        }
        if self.da_barra().contem(x, y) {
            if self.botao_desligar().contem(x, y) {
                self.desligando = true;
                self.aviso = Some(Frase::de(format_args!("Guardando tudo e apagando a luz...")));
                for i in 0..self.quantas {
                    self.fechar(i);
                }
                self.compor(self.tudo());
            } else if let Some(n) = (0..PROGRAMAS).find(|n| self.botao_do_programa(*n).contem(x, y)) {
                match self.janelas.iter().position(|j| j.is_some_and(|j| j.programa == n)) {
                    Some(i) => self.trazer(i),
                    None => self.chamar(INICIAR, n as u64, 0),
                }
            }
            return;
        }
        let Some(i) = self.sob(x, y) else { return };
        if i + 1 != self.quantas {
            self.trazer(i);
        }
        let Some(j) = self.frente() else { return };
        if j.xis().contem(x, y) {
            self.fechar(self.quantas - 1);
        } else if y < j.y + TITULO {
            self.arrasto = Some((x - j.x, y - j.y));
        } else {
            let (x, y) = ((x - j.x - 1).clamp(0, j.l - 1), (y - j.y - TITULO).clamp(0, j.a - 1));
            self.enviar(j.processo, [evento::CLIQUE, x as u32, y as u32, 0]);
        }
    }

    /// Redesenha uma área, de baixo para cima, e a mostra.
    fn compor(&mut self, area: Ret) {
        let area = area.cruzar(self.tudo());
        let Ret(x, y, l, a) = area;
        if l == 0 {
            return;
        }
        // O quadro empresta a imagem; o resto da mesa continua legível.
        let tela = core::mem::take(&mut self.tela);
        let mut q = Quadro::novo(tela, self.l, self.a);
        q.recortar(area);
        for linha in y..y + a {
            let inicio = (linha * self.l + x) as usize;
            q.faixa(x, linha, l).1.copy_from_slice(&self.fundo[inicio..inicio + l as usize]);
        }
        for (i, j) in self.janelas.iter().flatten().enumerate() {
            pintar_janela(&mut q, j, i + 1 == self.quantas);
        }
        self.pintar_barra(&mut q);
        if let Some(texto) = &self.aviso {
            let r = self.do_aviso();
            q.ret(r, REALCE);
            q.contorno(r, ROSA);
            q.centro(&COMUM, r, texto.texto(), TEXTO);
        }
        self.pintar_pedido(&mut q);
        let (mx, my) = self.mouse;
        for (dy, linha) in CURSOR.iter().enumerate() {
            for (dx, c) in linha.iter().enumerate().filter(|(_, c)| **c != b' ') {
                q.ret(Ret(mx + dx as i32, my + dy as i32, 1, 1), if *c == b'X' { 0x1A0614 } else { 0xFFB3E1 });
            }
        }
        // SAFETY: é a mesma região recebida em `efi_main`, e `q` não é mais usado.
        self.tela = unsafe { slice::from_raw_parts_mut(TELA as *mut u32, (self.l * self.a) as usize) };
        self.chamar(MOSTRAR, (x as u64) << 32 | y as u64, (l as u64) << 32 | a as u64);
    }

    fn pintar_barra(&self, q: &mut Quadro) {
        let r = self.da_barra();
        if q.recorte().cruzar(r).2 == 0 {
            return;
        }
        q.ret(r, FUNDO);
        q.traco(Ret(0, r.1, self.l, 2));
        q.texto(&GRANDE, 20, r.1 + 8, "Panthera", ROSA);
        for (i, nome) in programa::NOMES.iter().enumerate() {
            let b = self.botao_do_programa(i);
            let aberto = self.janelas.iter().flatten().any(|j| j.programa == i);
            q.botao(b, nome, aberto);
        }
        q.botao(self.botao_desligar(), "Desligar", false);
        let hora = Frase::<8>::de(format_args!("{:02}:{:02}", self.hora.0, self.hora.1));
        q.texto(&COMUM, self.l - 62, r.1 + 14, hora.texto(), TEXTO);
    }

    fn pintar_pedido(&self, q: &mut Quadro) {
        let Some(p) = &self.pedido else { return };
        q.veu(self.tudo(), 0, 150);
        let [r, nao, sim] = self.do_dialogo();
        let nome = self.achar(p.processo).and_then(|i| self.janelas[i]).map_or("?", |j| programa::NOMES[j.programa]);
        let tipo = if p.tipo as u64 == PDF { "PDF" } else { "CSV" };
        q.ret(r, PAINEL);
        q.contorno(r, LINHA);
        q.traco(Ret(r.0, r.1, r.2, 3));
        let titulo = Frase::<64>::de(format_args!("{nome} quer mandar um {tipo} para fora"));
        q.texto(&GRANDE, r.0 + 24, r.1 + 20, titulo.texto(), TEXTO);
        let detalhe = Frase::<96>::de(format_args!(
            "São {} KB, sem nome, data nem autor escondidos no arquivo.", p.tamanho.div_ceil(1024)
        ));
        q.texto(&COMUM, r.0 + 24, r.1 + 72, detalhe.texto(), SUAVE);
        q.texto(&COMUM, r.0 + 24, r.1 + 100, "Fora daqui ele não fica cifrado. Nada sai sem o seu clique.", SUAVE);
        q.botao(nao, "Não deixar", false);
        q.botao(sim, "Deixar sair", true);
    }
}

fn pintar_janela(q: &mut Quadro, j: &Aberta, na_frente: bool) {
    let r = j.area();
    if q.recorte().cruzar(r).2 == 0 {
        return;
    }
    q.ret(Ret(r.0, r.1, r.2, TITULO), if na_frente { REALCE } else { PAINEL });
    q.contorno(r, if na_frente { ROSA } else { LINHA });
    if na_frente {
        q.traco(Ret(r.0, r.1, r.2, 2));
    }
    let cor = if na_frente { TEXTO } else { SUAVE };
    q.texto(&COMUM, r.0 + 14, r.1 + 6, programa::NOMES[j.programa], cor);
    q.centro(&COMUM, j.xis(), "×", cor);
    for linha in 0..j.a {
        let (x, pontos) = q.faixa(r.0 + 1, r.1 + TITULO + linha, j.l);
        let inicio = (linha * j.l + x - r.0 - 1) as usize;
        for (i, p) in pontos.iter_mut().enumerate() {
            // SAFETY: a janela tem `l * a` pontos mapeados para leitura até a mesa os devolver.
            // O programa pode mudá-los a qualquer momento, por isso a leitura é volátil.
            *p = unsafe { j.pontos.add(inicio + i).read_volatile() };
        }
    }
}
