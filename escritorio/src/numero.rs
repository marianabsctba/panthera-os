//! Números decimais exatos, no formato brasileiro. Aqui, 0,1 + 0,2 é 0,3.
use core::fmt;

const CASAS: usize = 8;
const UM: i128 = 100_000_000;
/// Acima disto, a multiplicação interna poderia estourar.
const LIMITE: i128 = 1_000_000_000_000_000 * UM;

/// Número com oito casas decimais, até um quatrilhão.
#[derive(Clone, Copy, PartialEq, Eq, PartialOrd, Ord, Debug, Default)]
pub struct Numero(i128);

/// Por que uma conta não tem resultado.
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub enum Erro {
    /// Divisão por zero.
    DivisaoPorZero,
    /// Resultado grande demais.
    Grande,
    /// A fórmula não faz sentido.
    Formula,
    /// Uma célula depende dela mesma.
    Ciclo,
}

impl Erro {
    /// Texto curto, que cabe em uma célula.
    pub fn texto(self) -> &'static str {
        match self {
            Self::DivisaoPorZero => "÷0? não dá",
            Self::Grande => "grande demais",
            Self::Formula => "fórmula?",
            Self::Ciclo => "em círculo",
        }
    }
}

impl Numero {
    /// Zero.
    pub const ZERO: Self = Self(0);

    /// Converte um inteiro.
    pub fn inteiro(n: i64) -> Result<Self, Erro> {
        Self::conferir(n as i128 * UM)
    }

    fn conferir(n: i128) -> Result<Self, Erro> {
        if n.abs() <= LIMITE { Ok(Self(n)) } else { Err(Erro::Grande) }
    }

    /// Lê `1234,56` ou `1.234,56`. Recusa ponto fora do lugar, que poderia ser um decimal.
    pub fn ler(texto: &str) -> Option<Self> {
        let texto = texto.trim();
        let (negativo, texto) = match texto.strip_prefix('-') {
            Some(resto) => (true, resto),
            None => (false, texto),
        };
        let (inteira, decimal) = texto.split_once(',').unwrap_or((texto, ""));
        if inteira.is_empty() || decimal.len() > CASAS || texto.ends_with(',') {
            return None;
        }
        let mut n: i128 = 0;
        for (i, grupo) in inteira.split('.').enumerate() {
            let com_pontos = grupo.len() != inteira.len();
            let tamanho_certo = !com_pontos || grupo.len() == 3 || i == 0 && (1..=3).contains(&grupo.len());
            if grupo.is_empty() || !tamanho_certo {
                return None;
            }
            for b in grupo.bytes() {
                n = n * 10 + digito(b)?;
                if n > LIMITE {
                    return None;
                }
            }
        }
        n *= UM;
        let mut peso = UM;
        for b in decimal.bytes() {
            peso /= 10;
            n += digito(b)? * peso;
        }
        Self::conferir(if negativo { -n } else { n }).ok()
    }

    /// Soma.
    pub fn mais(self, outro: Self) -> Result<Self, Erro> {
        Self::conferir(self.0 + outro.0)
    }

    /// Subtração.
    pub fn menos(self, outro: Self) -> Result<Self, Erro> {
        Self::conferir(self.0 - outro.0)
    }

    /// Multiplicação, arredondada na oitava casa.
    pub fn vezes(self, outro: Self) -> Result<Self, Erro> {
        // O produto da parte inteira precisa caber antes de arredondar.
        let produto = self.0.checked_mul(outro.0).ok_or(Erro::Grande)?;
        Self::conferir(dividir(produto, UM))
    }

    /// Divisão, arredondada na oitava casa.
    pub fn dividido(self, outro: Self) -> Result<Self, Erro> {
        if outro.0 == 0 {
            return Err(Erro::DivisaoPorZero);
        }
        Self::conferir(dividir(self.0 * UM, outro.0))
    }

    /// Potência com expoente inteiro.
    pub fn elevado(self, expoente: Self) -> Result<Self, Erro> {
        if expoente.0 % UM != 0 || expoente.0.abs() > 1000 * UM {
            return Err(Erro::Formula);
        }
        let mut r = Self(UM);
        for _ in 0..(expoente.0 / UM).abs() {
            r = r.vezes(self)?;
        }
        if expoente.0 < 0 { Self(UM).dividido(r) } else { Ok(r) }
    }

    /// Troca o sinal.
    pub fn oposto(self) -> Self {
        Self(-self.0)
    }
}

fn digito(b: u8) -> Option<i128> {
    b.is_ascii_digit().then(|| (b - b'0') as i128)
}

/// Divide arredondando a metade para longe do zero, como se aprende na escola.
fn dividir(a: i128, b: i128) -> i128 {
    let (q, r) = (a / b, a % b);
    if r.abs() >= b.abs() - r.abs() {
        q + if (a < 0) == (b < 0) { 1 } else { -1 }
    } else {
        q
    }
}

impl fmt::Display for Numero {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        let n = self.0.unsigned_abs();
        let (inteira, mut decimal) = (n / UM as u128, n % UM as u128);
        if self.0 < 0 {
            f.write_str("-")?;
        }
        let mut grupo = 1;
        while inteira / grupo >= 1000 {
            grupo *= 1000;
        }
        write!(f, "{}", inteira / grupo)?;
        while grupo > 1 {
            grupo /= 1000;
            write!(f, ".{:03}", inteira / grupo % 1000)?;
        }
        if decimal == 0 {
            return Ok(());
        }
        let mut casas = CASAS;
        while decimal.is_multiple_of(10) {
            decimal /= 10;
            casas -= 1;
        }
        write!(f, ",{decimal:0casas$}")
    }
}
