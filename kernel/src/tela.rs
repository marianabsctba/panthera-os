//! Desenho da tela de boot, em preto e rosa metálico. Sem `unsafe` e sem ponto flutuante.

const PANTERA: &[u8] = include_bytes!("../arte/pantera.pal");
const PANTERA_LADO: usize = 480;
const LETREIRO: Mascara = Mascara { pixels: include_bytes!("../arte/letreiro.alfa"), largura: 712 };
const ASSINATURA: Mascara = Mascara { pixels: include_bytes!("../arte/assinatura.alfa"), largura: 432 };
const FONTE: Mascara = Mascara { pixels: include_bytes!("../arte/fonte.alfa"), largura: 768 };
const CELULA: usize = 32;
const LETRAS: &str = " !\"#$%&'()*+,-./0123456789:;<=>?@ABCDEFGHIJKLMNOPQRSTUVWXYZ[\\]^_`abcdefghijklmnopqrstuvwxyz{|}~áàâãéêíóôõúçÁÀÂÃÉÊÍÓÔÕÚÇ";

const TEXTO: u32 = 0xF6EEF3;
const SUAVE: u32 = 0xC9A9BD;
const ROSA: u32 = 0xFF1FA8;
const VIOLETA: u32 = 0x9646FF;
const ALERTA: u32 = 0xFFD36E;

const VAO: usize = 24;
const LARGURA_CENA: usize = PANTERA_LADO + VAO + LETREIRO.largura;
const ALTURA_CENA: usize = 560;

/// Cores com posição de 0 a 1000.
type Gradiente = [(usize, u32)];
const FUNDO: &Gradiente = &[(0, 0x1A0614), (450, 0x0A0509), (1000, 0x120617)];
const METAL: &Gradiente =
    &[(0, 0x7D1257), (350, 0xD6339A), (720, 0xFFC4E8), (880, 0xFF6CC6), (1000, 0xC2237F)];

struct Mascara {
    pixels: &'static [u8],
    largura: usize,
}

impl Mascara {
    fn altura(&self) -> usize {
        self.pixels.len() / self.largura
    }
}

/// Mistura duas cores; `alfa` vai de 0 a 255.
fn misturar(fundo: u32, cor: u32, alfa: usize) -> u32 {
    let canal = |d: u32| {
        let (a, b) = ((fundo >> d & 0xFF) as usize, (cor >> d & 0xFF) as usize);
        (((a * (255 - alfa) + b * alfa + 127) / 255) as u32) << d
    };
    canal(16) | canal(8) | canal(0)
}

fn cor_em(g: &Gradiente, pos: usize) -> u32 {
    for par in g.windows(2) {
        let ((p0, c0), (p1, c1)) = (par[0], par[1]);
        if pos <= p1 {
            return misturar(c0, c1, pos.saturating_sub(p0) * 255 / (p1 - p0));
        }
    }
    g[g.len() - 1].1
}

/// Reflexo do metal: vai e volta pelo gradiente, deslocado por `fase`.
fn metal(x: usize, y: usize, fase: usize) -> u32 {
    let p = (x * 2 + y * 5 + fase) % 2000;
    cor_em(METAL, if p <= 1000 { p } else { 2000 - p })
}

/// Intensidade de um brilho redondo, de 0 a `max`.
fn brilho(x: usize, y: usize, centro: (usize, usize), raio: usize, max: usize) -> usize {
    let d = x.abs_diff(centro.0).pow(2) + y.abs_diff(centro.1).pow(2);
    let r = raio * raio;
    if d >= r {
        return 0;
    }
    let queda = (r - d) * 1000 / r;
    max * queda * queda / 1_000_000
}

pub struct Tela<'a> {
    quadro: &'a mut [u32],
    largura: usize,
    altura: usize,
    x0: usize,
    y0: usize,
}

impl<'a> Tela<'a> {
    pub fn nova(quadro: &'a mut [u32], largura: usize, altura: usize) -> Self {
        Self {
            quadro,
            largura,
            altura,
            x0: largura.saturating_sub(LARGURA_CENA) / 2,
            y0: altura.saturating_sub(ALTURA_CENA) / 2,
        }
    }

    /// Desenha o que não muda: fundo, pantera e frase.
    pub fn cena(&mut self, frase: &str) {
        self.limpar();
        let (paleta, indices) = PANTERA.split_at(768);
        for (i, &n) in indices.iter().enumerate() {
            let cor = &paleta[n as usize * 3..][..3];
            let (x, y) = (self.x0 + i % PANTERA_LADO, self.y0 + 30 + i / PANTERA_LADO);
            self.clarear(x, y, cor);
        }
        self.texto(self.coluna(), self.y0 + 122, frase, TEXTO);
    }

    /// Mostra o ataque dos dois lados: o que o invasor pensa e o que aconteceu.
    pub fn dois_lados<'b>(&mut self, linhas: impl Iterator<Item = (&'b str, &'b str)>, rodape: &str) {
        self.limpar();
        self.marca(0);
        let (esquerda, direita) = (self.x0, self.x0 + LARGURA_CENA / 2 + VAO);
        self.texto(esquerda, self.y0 + 50, "Miragem ao vivo", TEXTO);
        self.texto(esquerda, self.y0 + 150, "O QUE O INVASOR PENSA", ALERTA);
        self.texto(direita, self.y0 + 150, "O QUE ACONTECEU", ROSA);
        for x in 0..LARGURA_CENA {
            self.pintar(esquerda + x, self.y0 + 186, metal(x, 0, 0), 255);
        }
        let mut y = self.y0 + 200;
        for (pensou, aconteceu) in linhas {
            self.texto(esquerda, y, pensou, SUAVE);
            self.texto(direita, y, aconteceu, TEXTO);
            y += 36;
        }
        self.texto(esquerda, self.y0 + ALTURA_CENA - 62, rodape, ROSA);
    }

    fn limpar(&mut self) {
        for y in 0..self.altura {
            for x in 0..self.largura {
                self.quadro[y * self.largura + x] = self.fundo(x, y);
            }
        }
    }

    /// Desenha o que brilha: faixa do topo, letreiro, traço e assinatura.
    pub fn marca(&mut self, fase: usize) {
        for x in 0..self.largura {
            for y in 0..5 {
                self.pintar(x, y, metal(x, y, fase), 255);
            }
        }
        let c = self.coluna();
        self.mascara(&LETREIRO, c, self.y0 + 28, fase);
        for x in 0..LETREIRO.largura {
            for y in 0..3 {
                self.pintar(c + x, self.y0 + 112 + y, metal(x, y, fase), 255);
            }
        }
        let x = c + LETREIRO.largura - ASSINATURA.largura;
        self.mascara(&ASSINATURA, x, self.y0 + ALTURA_CENA - 90, fase);
    }

    /// Escreve uma linha do relatório de boot.
    pub fn linha(&mut self, n: usize, texto: &str, passou: bool) {
        let y = self.y0 + 190 + n * 40;
        let (selo, cor) = if passou { ("OK", ROSA) } else { ("FALHOU", ALERTA) };
        self.texto(self.coluna(), y, selo, cor);
        self.texto(self.coluna() + 112, y, texto, if passou { SUAVE } else { ALERTA });
    }

    fn coluna(&self) -> usize {
        self.x0 + PANTERA_LADO + VAO
    }

    fn pintar(&mut self, x: usize, y: usize, cor: u32, alfa: usize) {
        if x < self.largura && y < self.altura {
            let p = &mut self.quadro[y * self.largura + x];
            *p = misturar(*p, cor, alfa);
        }
    }

    /// Fica com o mais claro de cada canal: o preto da arte some no fundo.
    fn clarear(&mut self, x: usize, y: usize, cor: &[u8]) {
        if x < self.largura && y < self.altura {
            let p = &mut self.quadro[y * self.largura + x];
            let canal = |d: u32, c: u8| (*p >> d & 0xFF).max(c as u32) << d;
            *p = canal(16, cor[0]) | canal(8, cor[1]) | canal(0, cor[2]);
        }
    }

    fn fundo(&self, x: usize, y: usize) -> u32 {
        let (l, a) = (self.largura, self.altura);
        let base = cor_em(FUNDO, y * 900 / a + x * 100 / l);
        let c = misturar(base, ROSA, brilho(x, y, (l * 88 / 100, a * 14 / 100), l * 42 / 100, 60));
        misturar(c, VIOLETA, brilho(x, y, (l * 12 / 100, a * 88 / 100), l * 48 / 100, 48))
    }

    /// Mistura com o fundo original, e não com o quadro anterior, para manter a borda suave.
    fn mascara(&mut self, m: &Mascara, x0: usize, y0: usize, fase: usize) {
        for y in 0..m.altura() {
            for x in 0..m.largura {
                let alfa = m.pixels[y * m.largura + x] as usize;
                if alfa > 0 {
                    let (px, py) = (x0 + x, y0 + y);
                    let cor = misturar(self.fundo(px, py), metal(x, y, fase), alfa);
                    self.pintar(px, py, cor, 255);
                }
            }
        }
    }

    fn texto(&mut self, mut x0: usize, y0: usize, texto: &str, cor: u32) {
        for letra in texto.chars() {
            let n = LETRAS.chars().position(|c| c == letra).unwrap_or(0);
            if n == 0 {
                x0 += 6;
                continue;
            }
            let (cx, cy) = (n % 24 * CELULA, n / 24 * CELULA);
            let alfa = |x: usize, y: usize| FONTE.pixels[(cy + y) * FONTE.largura + cx + x] as usize;
            let tem_tinta = |x: &usize| (0..CELULA).any(|y| alfa(*x, y) > 40);
            let inicio = (0..CELULA).find(tem_tinta).unwrap_or(0);
            let fim = (0..CELULA).rev().find(tem_tinta).unwrap_or(0);
            for y in 0..CELULA {
                for x in inicio..=fim {
                    self.pintar(x0 + x - inicio, y0 + y, cor, alfa(x, y));
                }
            }
            x0 += fim - inicio + 3;
        }
    }
}
