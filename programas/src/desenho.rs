//! Desenho em preto e rosa metálico. Nada é pintado fora do recorte.
use core::ops::Range;

/// Letras disponíveis, na ordem das fontes.
const LETRAS: &str = include_str!("../arte/letras.txt");
const QUANTAS: usize = 164;

pub const FUNDO: u32 = 0x120A11;
pub const PAINEL: u32 = 0x1B1019;
pub const ELEVADO: u32 = 0x281824;
pub const REALCE: u32 = 0x431836;
pub const BORDA: u32 = 0x3A2233;
pub const TEXTO: u32 = 0xF6EEF3;
pub const SUAVE: u32 = 0xB79CAC;
pub const ROSA: u32 = 0xFF4DB8;
pub const ALERTA: u32 = 0xFFD36E;
pub const CERTO: u32 = 0x7FE0B0;
const METAL: [(usize, u32); 5] =
    [(0, 0x7D1257), (350, 0xD6339A), (720, 0xFFC4E8), (880, 0xFF6CC6), (1000, 0xC2237F)];

/// Fonte com letras em células quadradas.
pub struct Fonte {
    dados: &'static [u8],
    /// Altura de uma linha, igual ao lado da célula.
    pub altura: i32,
}

/// Fonte comum.
pub static COMUM: Fonte = Fonte { dados: include_bytes!("../arte/comum.bin"), altura: 26 };
/// Fonte comum em negrito.
pub static FORTE: Fonte = Fonte { dados: include_bytes!("../arte/forte.bin"), altura: 26 };
/// Fonte de legendas.
pub static PEQUENA: Fonte = Fonte { dados: include_bytes!("../arte/pequena.bin"), altura: 22 };
/// Fonte de títulos.
pub static GRANDE: Fonte = Fonte { dados: include_bytes!("../arte/grande.bin"), altura: 40 };
/// Fonte de largura fixa.
pub static MONO: Fonte = Fonte { dados: include_bytes!("../arte/mono.bin"), altura: 24 };

/// Espaço antes da letra dentro da célula.
const MARGEM: i32 = 4;

fn indice(c: char) -> usize {
    match c {
        ' '..='~' => c as usize - 32,
        _ => LETRAS.chars().skip(95).position(|l| l == c).map_or('?' as usize - 32, |i| i + 95),
    }
}

impl Fonte {
    /// Largura de uma letra.
    pub fn letra(&self, c: char) -> i32 {
        self.dados[indice(c)] as i32
    }

    /// Largura de um texto.
    pub fn medir(&self, texto: &str) -> i32 {
        texto.chars().map(|c| self.letra(c)).sum()
    }

    /// O começo do texto que cabe na largura.
    pub fn cortar<'a>(&self, texto: &'a str, largura: i32) -> &'a str {
        let mut l = 0;
        let fim = texto.char_indices().find(|(_, c)| {
            l += self.letra(*c);
            l > largura
        });
        &texto[..fim.map_or(texto.len(), |(i, _)| i)]
    }
}

/// Retângulo: x, y, largura e altura.
#[derive(Clone, Copy, PartialEq, Eq, Default)]
pub struct Ret(pub i32, pub i32, pub i32, pub i32);

impl Ret {
    /// Diz se o ponto está dentro.
    pub fn contem(self, x: i32, y: i32) -> bool {
        x >= self.0 && y >= self.1 && x < self.0 + self.2 && y < self.1 + self.3
    }

    /// Diz se o outro está inteiro dentro.
    pub fn cobre(self, o: Ret) -> bool {
        self.cruzar(o) == o
    }

    /// Diz se não há nada aqui.
    pub fn vazio(self) -> bool {
        self.2 <= 0 || self.3 <= 0
    }

    /// Parte comum; vazia se não houver.
    pub fn cruzar(self, o: Ret) -> Ret {
        let (x, y) = (self.0.max(o.0), self.1.max(o.1));
        let (l, a) = ((self.0 + self.2).min(o.0 + o.2) - x, (self.1 + self.3).min(o.1 + o.3) - y);
        if l <= 0 || a <= 0 { Ret::default() } else { Ret(x, y, l, a) }
    }

    /// Menor retângulo que cobre os dois.
    pub fn juntar(self, o: Ret) -> Ret {
        if self.vazio() {
            return o;
        }
        if o.vazio() {
            return self;
        }
        let (x, y) = (self.0.min(o.0), self.1.min(o.1));
        Ret(x, y, (self.0 + self.2).max(o.0 + o.2) - x, (self.1 + self.3).max(o.1 + o.3) - y)
    }

    /// Cresce para todos os lados, ou encolhe se for negativo.
    pub fn crescer(self, n: i32) -> Ret {
        Ret(self.0 - n, self.1 - n, self.2 + 2 * n, self.3 + 2 * n)
    }

    fn linhas(self) -> Range<i32> {
        self.1..self.1 + self.3
    }
}

/// Mistura duas cores; `alfa` vai de 0 a 255.
pub fn misturar(fundo: u32, cor: u32, alfa: u32) -> u32 {
    let a = alfa + (alfa >> 7);
    let dois = |d: u32| {
        let (f, c) = (fundo >> d & 0xFF_00FF, cor >> d & 0xFF_00FF);
        (f * (256 - a) + c * a) >> 8 & 0xFF_00FF
    };
    dois(0) | (dois(8) & 0xFF) << 8
}

/// Cor do reflexo metálico em uma posição.
pub fn metal(posicao: i32) -> u32 {
    let p = posicao.rem_euclid(2000) as usize;
    let p = if p <= 1000 { p } else { 2000 - p };
    for par in METAL.windows(2) {
        let ((p0, c0), (p1, c1)) = (par[0], par[1]);
        if p <= p1 {
            return misturar(c0, c1, ((p - p0) * 255 / (p1 - p0)) as u32);
        }
    }
    METAL[4].1
}

/// Quanto de um ponto do canto está dentro da curva, de 0 a 255. As distâncias são contadas a
/// partir do centro da curva.
fn canto(dx: i32, dy: i32, raio: i32) -> u32 {
    let (x, y) = (dx * 16 + 8, dy * 16 + 8);
    ((raio * 16 + 8 - (x * x + y * y).isqrt()) * 16).clamp(0, 255) as u32
}

/// Imagem onde se desenha.
pub struct Quadro<'a> {
    pontos: &'a mut [u32],
    /// Distância entre duas linhas.
    passo: i32,
    inteiro: Ret,
    recorte: Ret,
    mouse: (i32, i32),
    botoes: [Ret; 48],
    quantos: usize,
}

impl<'a> Quadro<'a> {
    /// `passo` é a distância entre duas linhas em `pontos`.
    pub fn novo(pontos: &'a mut [u32], passo: i32, largura: i32, altura: i32) -> Self {
        assert!(largura <= passo && altura > 0 && pontos.len() >= (passo * (altura - 1) + largura) as usize);
        let inteiro = Ret(0, 0, largura, altura);
        Self { pontos, passo, inteiro, recorte: inteiro, mouse: (-1, -1), botoes: [Ret::default(); 48], quantos: 0 }
    }

    pub(crate) fn com_mouse(mut self, mouse: (i32, i32)) -> Self {
        self.mouse = mouse;
        self
    }

    pub(crate) fn botoes(&self) -> ([Ret; 48], usize) {
        (self.botoes, self.quantos)
    }

    /// Limita o desenho a uma área, sempre dentro da imagem.
    pub fn recortar(&mut self, r: Ret) {
        self.recorte = r.cruzar(self.inteiro);
    }

    /// Volta a desenhar na imagem toda.
    pub fn sem_recorte(&mut self) {
        self.recorte = self.inteiro;
    }

    /// Área em que se pode desenhar.
    pub fn recorte(&self) -> Ret {
        self.recorte
    }

    /// Um trecho de linha já recortado, com a posição horizontal do primeiro ponto.
    pub fn faixa(&mut self, x: i32, y: i32, largura: i32) -> (i32, &mut [u32]) {
        let r = Ret(x, y, largura, 1).cruzar(self.recorte);
        let inicio = (r.1 * self.passo + r.0) as usize;
        (r.0, &mut self.pontos[inicio..inicio + r.2 as usize])
    }

    /// Aplica a função a cada ponto da área: posição e cor atual.
    pub fn cada(&mut self, r: Ret, mut f: impl FnMut(i32, i32, u32) -> u32) {
        for y in r.cruzar(self.recorte).linhas() {
            let (x0, pontos) = self.faixa(r.0, y, r.2);
            pontos.iter_mut().zip(x0..).for_each(|(p, x)| *p = f(x, y, *p));
        }
    }

    /// Preenche um retângulo.
    pub fn ret(&mut self, r: Ret, cor: u32) {
        for y in r.cruzar(self.recorte).linhas() {
            self.faixa(r.0, y, r.2).1.fill(cor);
        }
    }

    /// Escurece ou colore uma área, deixando ver o que está embaixo.
    pub fn veu(&mut self, r: Ret, cor: u32, alfa: u32) {
        self.cada(r, |_, _, p| misturar(p, cor, alfa));
    }

    /// Traço com reflexo metálico.
    pub fn traco(&mut self, r: Ret) {
        self.cada(r, |x, _, _| metal(x * 2));
    }

    /// Preenche com cantos arredondados. A cor pode mudar com a posição.
    pub fn cantos(&mut self, r: Ret, raio: i32, alfa: u32, cor: impl Fn(i32, i32) -> u32) {
        let Ret(x, y, l, a) = r;
        for linha in r.cruzar(self.recorte).linhas() {
            let dy = (y + raio - 1 - linha).max(linha - (y + a - raio)).max(-1);
            let (x0, pontos) = self.faixa(x, linha, l);
            for (p, px) in pontos.iter_mut().zip(x0..) {
                let dx = (x + raio - 1 - px).max(px - (x + l - raio)).max(-1);
                let dentro = if dx < 0 || dy < 0 { 255 } else { canto(dx, dy, raio) };
                *p = match dentro * alfa / 255 {
                    255 => cor(px, linha),
                    0 => *p,
                    n => misturar(*p, cor(px, linha), n),
                };
            }
        }
    }

    /// Retângulo arredondado de uma cor só.
    pub fn cartao(&mut self, r: Ret, raio: i32, cor: u32) {
        let Ret(x, y, l, a) = r;
        self.ret(Ret(x, y + raio, l, a - 2 * raio), cor);
        for topo in [y, y + a - raio] {
            self.cada(Ret(x, topo, l, raio), |px, py, p| {
                let dx = (x + raio - 1 - px).max(px - (x + l - raio));
                let dy = if topo == y { y + raio - 1 - py } else { py - topo };
                if dx < 0 { cor } else { misturar(p, cor, canto(dx, dy, raio)) }
            });
        }
    }

    /// Contorno arredondado de um ponto.
    pub fn contorno(&mut self, r: Ret, raio: i32, cor: impl Fn(i32) -> u32) {
        let Ret(x, y, l, a) = r;
        for lado in [Ret(x + raio, y, l - 2 * raio, 1), Ret(x + raio, y + a - 1, l - 2 * raio, 1),
            Ret(x, y + raio, 1, a - 2 * raio), Ret(x + l - 1, y + raio, 1, a - 2 * raio)] {
            self.cada(lado, |px, _, _| cor(px));
        }
        for (cx, cy) in [(x, y), (x + l - raio, y), (x, y + a - raio), (x + l - raio, y + a - raio)] {
            self.cada(Ret(cx, cy, raio, raio), |px, py, p| {
                let dx = if cx == x { x + raio - 1 - px } else { px - cx };
                let dy = if cy == y { y + raio - 1 - py } else { py - cy };
                misturar(p, cor(px), canto(dx, dy, raio) - canto(dx, dy, raio - 1))
            });
        }
    }

    /// Sombra suave em volta de um retângulo.
    pub fn sombra(&mut self, r: Ret, alcance: i32, forca: u32) {
        let Ret(x, y, l, a) = r;
        let fora = r.crescer(alcance);
        let (dentro_x, dentro_y) = (x + alcance..x + l - alcance, y + alcance..y + a - alcance);
        self.cada(fora, |px, py, p| {
            let dx = (dentro_x.start - px).max(px - dentro_x.end + 1).max(0);
            let dy = (dentro_y.start - py).max(py - dentro_y.end + 1).max(0);
            let falta = 2 * alcance - (dx * dx + dy * dy).isqrt();
            if falta <= 0 {
                return p;
            }
            let n = (falta * 256 / (2 * alcance)) as u32;
            misturar(p, 0, forca * n / 256 * n / 256)
        });
    }

    /// Imagem quadrada com transparência, em ARGB.
    pub fn imagem(&mut self, x: i32, y: i32, lado: i32, dados: &[u8]) {
        let dados = dados.as_chunks::<4>().0;
        self.cada(Ret(x, y, lado, lado), |px, py, p| {
            let cor = u32::from_le_bytes(dados[((py - y) * lado + px - x) as usize]);
            misturar(p, cor & 0xFF_FFFF, cor >> 24)
        });
    }

    /// Escreve e devolve onde o texto terminou.
    pub fn texto(&mut self, fonte: &Fonte, mut x: i32, y: i32, texto: &str, cor: u32) -> i32 {
        for c in texto.chars() {
            self.letra(fonte, x, y, c, cor);
            x += fonte.letra(c);
        }
        x
    }

    /// Escreve o que couber na largura, com reticências se faltar.
    pub fn caber(&mut self, fonte: &Fonte, x: i32, y: i32, largura: i32, texto: &str, cor: u32) {
        if fonte.medir(texto) <= largura {
            self.texto(fonte, x, y, texto, cor);
        } else {
            let fim = self.texto(fonte, x, y, fonte.cortar(texto, largura - fonte.letra('…')), cor);
            self.texto(fonte, fim, y, "…", cor);
        }
    }

    /// Escreve centralizado em uma área.
    pub fn centro(&mut self, fonte: &Fonte, r: Ret, texto: &str, cor: u32) {
        let (x, y) = (r.0 + (r.2 - fonte.medir(texto)) / 2, r.1 + (r.3 - fonte.altura) / 2);
        self.texto(fonte, x, y, texto, cor);
    }

    fn letra(&mut self, fonte: &Fonte, x: i32, y: i32, c: char, cor: u32) {
        let lado = fonte.altura;
        let r = Ret(x - MARGEM, y, lado, lado);
        if c == ' ' || r.cruzar(self.recorte).vazio() {
            return;
        }
        let desenho = &fonte.dados[QUANTAS + indice(c) * (lado * lado) as usize..];
        for linha in r.cruzar(self.recorte).linhas() {
            let (x0, pontos) = self.faixa(r.0, linha, lado);
            let inicio = ((linha - y) * lado + x0 - r.0) as usize;
            for (p, alfa) in pontos.iter_mut().zip(&desenho[inicio..]) {
                if *alfa != 0 {
                    *p = misturar(*p, cor, *alfa as u32);
                }
            }
        }
    }

    /// Registra uma área que reage ao mouse e diz se ele está sobre ela.
    pub fn reage(&mut self, r: Ret) -> bool {
        if let Some(vaga) = self.botoes.get_mut(self.quantos) {
            *vaga = r;
            self.quantos += 1;
        }
        r.contem(self.mouse.0, self.mouse.1)
    }

    /// Botão. `forte` destaca a ação principal ou a opção ativa.
    pub fn botao(&mut self, r: Ret, texto: &str, forte: bool) {
        let sobre = self.reage(r);
        if forte {
            let (y, a) = (r.1, r.3);
            let claro = if sobre { 40 } else { 0 };
            self.cantos(r, 9, 255, |_, py| misturar(misturar(0xF05AB4, 0xB41E78, ((py - y) * 255 / a) as u32), 0xFFFFFF, claro));
            self.cantos(Ret(r.0 + 8, y, r.2 - 16, 1), 1, 130, |_, _| 0xFFFFFF);
            self.centro(&FORTE, r, texto, 0xFFFFFF);
        } else {
            self.cartao(r, 9, if sobre { REALCE } else { ELEVADO });
            self.contorno(r, 9, |_| if sobre { ROSA } else { 0x4A2C42 });
            self.centro(&COMUM, r, texto, TEXTO);
        }
    }

    /// Barra de rolagem no lado direito de uma área. Só aparece se houver o que rolar.
    pub fn rolagem(&mut self, r: Ret, visto: i32, total: i32, posicao: i32) {
        if total > visto && total > 0 {
            let altura = (r.3 * visto / total).max(36);
            let y = r.1 + (r.3 - altura) * posicao.clamp(0, total - visto) / (total - visto);
            self.cantos(Ret(r.0 + r.2 - 9, y, 6, altura), 3, 255, |_, _| 0x6B3A5B);
        }
    }
}
