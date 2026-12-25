//! Desenho em preto e rosa metálico. Nada é pintado fora do recorte.

/// Letras disponíveis, na ordem das fontes.
const LETRAS: &str = include_str!("../arte/letras.txt");
const QUANTAS: usize = 154;

pub const FUNDO: u32 = 0x100910;
pub const PAINEL: u32 = 0x1A0E17;
pub const REALCE: u32 = 0x3A1530;
pub const LINHA: u32 = 0x4A2540;
pub const TEXTO: u32 = 0xF6EEF3;
pub const SUAVE: u32 = 0xB595A8;
pub const ROSA: u32 = 0xFF1FA8;
pub const ALERTA: u32 = 0xFFD36E;
const METAL: [(usize, u32); 5] =
    [(0, 0x7D1257), (350, 0xD6339A), (720, 0xFFC4E8), (880, 0xFF6CC6), (1000, 0xC2237F)];

/// Fonte com letras em células quadradas.
pub struct Fonte {
    dados: &'static [u8],
    /// Altura de uma linha, igual ao lado da célula.
    pub altura: i32,
}

/// Fonte comum.
pub static COMUM: Fonte = Fonte { dados: include_bytes!("../arte/fonte16.bin"), altura: 24 };
/// Fonte de títulos.
pub static GRANDE: Fonte = Fonte { dados: include_bytes!("../arte/fonte24.bin"), altura: 36 };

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
}

/// Retângulo: x, y, largura e altura.
#[derive(Clone, Copy, PartialEq, Eq, Default)]
pub struct Ret(pub i32, pub i32, pub i32, pub i32);

impl Ret {
    /// Diz se o ponto está dentro.
    pub fn contem(self, x: i32, y: i32) -> bool {
        x >= self.0 && y >= self.1 && x < self.0 + self.2 && y < self.1 + self.3
    }

    /// Parte comum; vazia se não houver.
    pub fn cruzar(self, o: Ret) -> Ret {
        let (x, y) = (self.0.max(o.0), self.1.max(o.1));
        let (l, a) = ((self.0 + self.2).min(o.0 + o.2) - x, (self.1 + self.3).min(o.1 + o.3) - y);
        if l <= 0 || a <= 0 { Ret::default() } else { Ret(x, y, l, a) }
    }

    /// Menor retângulo que cobre os dois.
    pub fn juntar(self, o: Ret) -> Ret {
        if self.2 == 0 {
            return o;
        }
        let (x, y) = (self.0.min(o.0), self.1.min(o.1));
        Ret(x, y, (self.0 + self.2).max(o.0 + o.2) - x, (self.1 + self.3).max(o.1 + o.3) - y)
    }
}

/// Mistura duas cores; `alfa` vai de 0 a 255.
pub fn misturar(fundo: u32, cor: u32, alfa: u32) -> u32 {
    let canal = |d: u32| (((fundo >> d & 0xFF) * (255 - alfa) + (cor >> d & 0xFF) * alfa + 127) / 255) << d;
    canal(16) | canal(8) | canal(0)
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

/// Imagem onde se desenha.
pub struct Quadro<'a> {
    pontos: &'a mut [u32],
    largura: i32,
    recorte: Ret,
}

impl<'a> Quadro<'a> {
    /// `pontos` precisa ter `largura * altura` posições.
    pub fn novo(pontos: &'a mut [u32], largura: i32, altura: i32) -> Self {
        assert!(pontos.len() == (largura * altura) as usize);
        Self { pontos, largura, recorte: Ret(0, 0, largura, altura) }
    }

    /// Limita o desenho a uma área, sempre dentro da imagem.
    pub fn recortar(&mut self, r: Ret) {
        let altura = self.pontos.len() as i32 / self.largura;
        self.recorte = r.cruzar(Ret(0, 0, self.largura, altura));
    }

    /// Área em que se pode desenhar.
    pub fn recorte(&self) -> Ret {
        self.recorte
    }

    /// Um trecho de linha já recortado, com a posição horizontal do primeiro ponto.
    pub fn faixa(&mut self, x: i32, y: i32, largura: i32) -> (i32, &mut [u32]) {
        let r = Ret(x, y, largura, 1).cruzar(self.recorte);
        let inicio = (r.1 * self.largura + r.0) as usize;
        (r.0, &mut self.pontos[inicio..inicio + r.2 as usize])
    }

    /// Preenche um retângulo.
    pub fn ret(&mut self, Ret(x, y, l, a): Ret, cor: u32) {
        for y in y..y + a {
            self.faixa(x, y, l).1.fill(cor);
        }
    }

    /// Escurece ou colore uma área, deixando ver o que está embaixo.
    pub fn veu(&mut self, Ret(x, y, l, a): Ret, cor: u32, alfa: u32) {
        for y in y..y + a {
            self.faixa(x, y, l).1.iter_mut().for_each(|p| *p = misturar(*p, cor, alfa));
        }
    }

    /// Traço com reflexo metálico.
    pub fn traco(&mut self, Ret(x, y, l, a): Ret) {
        for y in y..y + a {
            let (x0, pontos) = self.faixa(x, y, l);
            for (i, p) in pontos.iter_mut().enumerate() {
                *p = metal((x0 + i as i32) * 2);
            }
        }
    }

    /// Contorno de um ponto.
    pub fn contorno(&mut self, Ret(x, y, l, a): Ret, cor: u32) {
        for r in [Ret(x, y, l, 1), Ret(x, y + a - 1, l, 1), Ret(x, y, 1, a), Ret(x + l - 1, y, 1, a)] {
            self.ret(r, cor);
        }
    }

    /// Escreve e devolve onde o texto terminou.
    pub fn texto(&mut self, fonte: &Fonte, mut x: i32, y: i32, texto: &str, cor: u32) -> i32 {
        for c in texto.chars() {
            self.letra(fonte, x, y, c, cor);
            x += fonte.letra(c);
        }
        x
    }

    /// Escreve centralizado em uma área.
    pub fn centro(&mut self, fonte: &Fonte, r: Ret, texto: &str, cor: u32) {
        let (x, y) = (r.0 + (r.2 - fonte.medir(texto)) / 2, r.1 + (r.3 - fonte.altura) / 2);
        self.texto(fonte, x, y, texto, cor);
    }

    fn letra(&mut self, fonte: &Fonte, x: i32, y: i32, c: char, cor: u32) {
        let lado = fonte.altura;
        let desenho = &fonte.dados[QUANTAS + indice(c) * (lado * lado) as usize..];
        for linha in 0..lado {
            let (x0, pontos) = self.faixa(x - MARGEM, y + linha, lado);
            let inicio = (linha * lado + x0 - (x - MARGEM)) as usize;
            if pontos.is_empty() {
                continue;
            }
            for (p, alfa) in pontos.iter_mut().zip(&desenho[inicio..]) {
                if *alfa != 0 {
                    *p = misturar(*p, cor, *alfa as u32);
                }
            }
        }
    }

    /// Botão. `forte` destaca a ação principal ou a opção ativa.
    pub fn botao(&mut self, r: Ret, texto: &str, forte: bool) {
        self.ret(r, if forte { REALCE } else { PAINEL });
        self.contorno(r, if forte { ROSA } else { LINHA });
        self.centro(&COMUM, r, texto, TEXTO);
    }
}
