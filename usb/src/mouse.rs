//! Mouse: a ficha do aparelho diz em que bits de cada relato estão os botões e os eixos.

/// Um trecho do relato, em bits.
#[derive(Clone, Copy, PartialEq, Eq, Debug, Default)]
struct Campo {
    inicio: u32,
    bits: u32,
    /// Maior valor, para posições absolutas.
    maximo: i32,
    relativo: bool,
}

/// Onde está cada coisa no relato de um mouse.
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub struct Mapa {
    numero: u8,
    x: Campo,
    y: Campo,
    roda: Option<Campo>,
    botao: Campo,
}

/// Um movimento já entendido.
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub struct Movimento {
    /// Quanto andou, ou onde está, de 0 a 65535, se `absoluto`.
    pub x: i32,
    /// Idem.
    pub y: i32,
    /// Se `x` e `y` são uma posição, como em máquinas virtuais.
    pub absoluto: bool,
    /// Passos da roda, positivos para cima.
    pub roda: i32,
    /// Botão principal apertado.
    pub apertado: bool,
}

fn com_sinal(dados: &[u8]) -> i32 {
    let mut b = [if dados.last().is_some_and(|b| b & 0x80 != 0) { 0xFF } else { 0 }; 4];
    b[..dados.len()].copy_from_slice(dados);
    i32::from_le_bytes(b)
}

fn sem_sinal(dados: &[u8]) -> u32 {
    let mut b = [0; 4];
    b[..dados.len()].copy_from_slice(dados);
    u32::from_le_bytes(b)
}

impl Mapa {
    /// Entende a ficha de relatos. `None` se o aparelho não for um mouse.
    pub fn ler(ficha: &[u8]) -> Option<Self> {
        const AREA: u32 = 1 << 16;
        const X: u32 = AREA | 0x30;
        const Y: u32 = AREA | 0x31;
        const RODA: u32 = AREA | 0x38;
        const BOTAO: u32 = 9 << 16 | 1;

        let (mut pagina, mut maximo, mut bits, mut quantos, mut numero) = (0u32, 0, 0u32, 0u32, 0u8);
        let (mut usos, mut n) = ([0u32; 16], 0);
        let mut faixa = (0u32, None::<u32>);
        let mut posicao = 0u32;
        let (mut x, mut y, mut roda, mut botao) = (None, None, None, None);
        let mut resto = ficha;
        while let [cabeca, depois @ ..] = resto {
            let tamanho = [0, 1, 2, 4][(cabeca & 3) as usize];
            // Item longo: não é usado por mouse nenhum.
            if *cabeca == 0xFE || depois.len() < tamanho {
                break;
            }
            let (dados, seguinte) = depois.split_at(tamanho);
            resto = seguinte;
            let valor = sem_sinal(dados);
            let uso = |v: u32| if tamanho == 4 { v } else { pagina << 16 | v };
            match cabeca & 0xFC {
                0x04 => pagina = valor & 0xFFFF,
                0x24 => maximo = com_sinal(dados),
                0x74 => bits = valor,
                0x94 => quantos = valor,
                0x84 => {
                    // Outro tipo de relato começa. Se este já serviu, basta.
                    if x.is_some() && y.is_some() {
                        break;
                    }
                    (numero, posicao) = (valor as u8, 8);
                    (x, y, roda, botao) = (None, None, None, None);
                }
                0x08 if n < usos.len() => {
                    usos[n] = uso(valor);
                    n += 1;
                }
                0x18 => faixa.0 = uso(valor),
                0x28 => faixa.1 = Some(uso(valor)),
                0x80 => {
                    if bits > 32 || quantos > 1024 {
                        return None;
                    }
                    for i in 0..quantos {
                        let uso = match faixa.1 {
                            Some(fim) => faixa.0.saturating_add(i).min(fim),
                            None => usos[..n].get(i as usize).or(usos[..n].last()).copied().unwrap_or(0),
                        };
                        let campo = Campo { inicio: posicao, bits, maximo, relativo: valor & 4 != 0 };
                        posicao = posicao.checked_add(bits)?;
                        let vaga = match uso {
                            // Constante é só enchimento.
                            _ if valor & 1 != 0 || bits == 0 => continue,
                            X => &mut x,
                            Y => &mut y,
                            RODA => &mut roda,
                            BOTAO => &mut botao,
                            _ => continue,
                        };
                        vaga.get_or_insert(campo);
                    }
                }
                _ => {}
            }
            // Os usos valem só até o próximo item principal.
            if matches!(cabeca & 0xFC, 0x80 | 0x90 | 0xA0 | 0xB0 | 0xC0) {
                (n, faixa) = (0, (0, None));
            }
        }
        let (x, y): (Campo, Campo) = (x?, y?);
        let certo = x.relativo == y.relativo && (x.relativo || x.maximo > 0 && y.maximo > 0);
        certo.then_some(Self { numero, x, y, roda, botao: botao? })
    }

    /// Lê um relato. `None` se for de outro tipo ou curto demais.
    pub fn relato(&self, dados: &[u8]) -> Option<Movimento> {
        if self.numero != 0 && dados.first() != Some(&self.numero) {
            return None;
        }
        let valor = |c: Campo, sinal: bool| -> Option<i32> {
            let mut v = 0u32;
            for i in 0..c.bits {
                let b = c.inicio + i;
                v |= (*dados.get(b as usize / 8)? as u32 >> (b % 8) & 1) << i;
            }
            let livre = 32 - c.bits;
            Some(if sinal { (v << livre) as i32 >> livre } else { v as i32 })
        };
        let eixo = |c: Campo| {
            let v = valor(c, c.relativo)?;
            Some(if c.relativo { v } else { (v.clamp(0, c.maximo) as i64 * 65535 / c.maximo as i64) as i32 })
        };
        Some(Movimento {
            x: eixo(self.x)?,
            y: eixo(self.y)?,
            absoluto: !self.x.relativo,
            roda: self.roda.and_then(|c| valor(c, true)).unwrap_or(0),
            apertado: valor(self.botao, false)? != 0,
        })
    }
}
