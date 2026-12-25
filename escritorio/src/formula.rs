//! Contas e fórmulas: `+ - * / ^ %`, parênteses, comparações, células e funções.
use crate::numero::{Erro, Numero};

/// Uma célula: coluna e linha, contadas do zero.
pub type Celula = (usize, usize);

/// Por que o cálculo parou.
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub enum Parada {
    /// Não tem resultado.
    Erro(Erro),
    /// Depende de uma célula ainda não calculada.
    Espera,
}

impl From<Erro> for Parada {
    fn from(e: Erro) -> Self {
        Self::Erro(e)
    }
}

type Conta = Result<Numero, Parada>;

/// Limita a recursão: a pilha do programa é pequena, e a fórmula pode vir de qualquer lugar.
const FUNDO_DO_POCO: usize = 24;

/// Calcula uma expressão. `valor` devolve `None` para célula sem número.
pub fn calcular(texto: &str, valor: &mut dyn FnMut(Celula) -> Result<Option<Numero>, Parada>) -> Conta {
    let mut l = Leitor { resto: texto, valor, nivel: 0 };
    let n = l.comparacao()?;
    l.espacos();
    if l.resto.is_empty() { Ok(n) } else { Err(Erro::Formula.into()) }
}

/// Lê o nome de uma célula, como `B12`, e devolve também o que sobrou.
pub fn ler_celula(texto: &str) -> Option<(Celula, &str)> {
    let coluna = texto.bytes().next().filter(u8::is_ascii_alphabetic)?.to_ascii_uppercase() - b'A';
    let resto = &texto[1..];
    let fim = resto.bytes().position(|b| !b.is_ascii_digit()).unwrap_or(resto.len());
    let linha: usize = resto[..fim].parse().ok()?;
    Some(((coluna as usize, linha.checked_sub(1)?), &resto[fim..]))
}

struct Leitor<'a, 'b> {
    resto: &'a str,
    valor: &'b mut dyn FnMut(Celula) -> Result<Option<Numero>, Parada>,
    nivel: usize,
}

#[derive(Default)]
struct Resumo {
    soma: Numero,
    quantos: i64,
    menor: Option<Numero>,
    maior: Option<Numero>,
}

impl Resumo {
    fn juntar(&mut self, n: Numero) -> Result<(), Erro> {
        self.soma = self.soma.mais(n)?;
        self.quantos += 1;
        self.menor = Some(self.menor.map_or(n, |m| m.min(n)));
        self.maior = Some(self.maior.map_or(n, |m| m.max(n)));
        Ok(())
    }
}

impl Leitor<'_, '_> {
    fn espacos(&mut self) {
        self.resto = self.resto.trim_start();
    }

    fn pegar(&mut self, simbolo: &str) -> bool {
        self.espacos();
        match self.resto.strip_prefix(simbolo) {
            Some(resto) => {
                self.resto = resto;
                true
            }
            None => false,
        }
    }

    fn exigir(&mut self, simbolo: &str) -> Result<(), Parada> {
        if self.pegar(simbolo) { Ok(()) } else { Err(Erro::Formula.into()) }
    }

    fn comparacao(&mut self) -> Conta {
        let a = self.soma()?;
        for (simbolo, vale) in [
            ("<=", [true, true, false]),
            (">=", [false, true, true]),
            ("<>", [true, false, true]),
            ("<", [true, false, false]),
            (">", [false, false, true]),
            ("=", [false, true, false]),
        ] {
            if self.pegar(simbolo) {
                let ordem = a.cmp(&self.soma()?) as i8 + 1;
                return Ok(Numero::inteiro(vale[ordem as usize] as i64)?);
            }
        }
        Ok(a)
    }

    fn soma(&mut self) -> Conta {
        let mut a = self.produto()?;
        loop {
            if self.pegar("+") {
                a = a.mais(self.produto()?)?;
            } else if self.pegar("-") {
                a = a.menos(self.produto()?)?;
            } else {
                return Ok(a);
            }
        }
    }

    fn produto(&mut self) -> Conta {
        let mut a = self.sinal()?;
        loop {
            if self.pegar("*") || self.pegar("×") {
                a = a.vezes(self.sinal()?)?;
            } else if self.pegar("/") || self.pegar("÷") {
                a = a.dividido(self.sinal()?)?;
            } else {
                return Ok(a);
            }
        }
    }

    fn sinal(&mut self) -> Conta {
        let mut negativo = false;
        while self.pegar("-") {
            negativo = !negativo;
        }
        let base = self.atomo()?;
        let n = if self.pegar("^") {
            let menos = self.pegar("-");
            let e = self.atomo()?;
            base.elevado(if menos { e.oposto() } else { e })?
        } else {
            base
        };
        Ok(if negativo { n.oposto() } else { n })
    }

    fn atomo(&mut self) -> Conta {
        let mut n = self.valor_simples()?;
        while self.pegar("%") {
            n = n.dividido(Numero::inteiro(100)?)?;
        }
        Ok(n)
    }

    fn valor_simples(&mut self) -> Conta {
        self.espacos();
        if self.pegar("(") {
            let n = self.mais_fundo(Self::comparacao)?;
            self.exigir(")")?;
            return Ok(n);
        }
        let numero = |c: char| c.is_ascii_digit() || c == '.' || c == ',';
        if self.resto.starts_with(|c: char| c.is_ascii_digit()) {
            let fim = self.resto.find(|c| !numero(c)).unwrap_or(self.resto.len());
            let (n, resto) = self.resto.split_at(fim);
            self.resto = resto;
            return Numero::ler(n).ok_or(Erro::Formula.into());
        }
        let fim = self.resto.find(|c: char| !c.is_alphabetic()).unwrap_or(self.resto.len());
        if self.resto[fim..].starts_with('(') {
            let (nome, resto) = self.resto.split_at(fim);
            self.resto = &resto[1..];
            let n = self.mais_fundo(|l| l.funcao(nome))?;
            self.exigir(")")?;
            return Ok(n);
        }
        let (celula, resto) = ler_celula(self.resto).ok_or(Erro::Formula)?;
        self.resto = resto;
        Ok((self.valor)(celula)?.unwrap_or(Numero::ZERO))
    }

    fn mais_fundo(&mut self, f: impl FnOnce(&mut Self) -> Conta) -> Conta {
        if self.nivel == FUNDO_DO_POCO {
            return Err(Erro::Formula.into());
        }
        self.nivel += 1;
        let r = f(self);
        self.nivel -= 1;
        r
    }

    fn funcao(&mut self, nome: &str) -> Conta {
        let e = |opcoes: &[&str]| opcoes.iter().any(|o| igual(o, nome));
        if e(&["SE"]) {
            let teste = self.comparacao()?;
            self.exigir(";")?;
            let sim = self.comparacao()?;
            self.exigir(";")?;
            let nao = self.comparacao()?;
            return Ok(if teste != Numero::ZERO { sim } else { nao });
        }
        let r = self.resumo()?;
        if e(&["SOMA"]) {
            Ok(r.soma)
        } else if e(&["MÉDIA", "MEDIA"]) {
            Ok(r.soma.dividido(Numero::inteiro(r.quantos)?)?)
        } else if e(&["MÍNIMO", "MINIMO"]) {
            Ok(r.menor.unwrap_or_default())
        } else if e(&["MÁXIMO", "MAXIMO"]) {
            Ok(r.maior.unwrap_or_default())
        } else if e(&["CONTAR"]) {
            Ok(Numero::inteiro(r.quantos)?)
        } else {
            Err(Erro::Formula.into())
        }
    }

    /// Lista separada por `;`, com intervalos como `A1:B9`. Células sem número não contam.
    fn resumo(&mut self) -> Result<Resumo, Parada> {
        let mut r = Resumo::default();
        loop {
            self.espacos();
            let intervalo = ler_celula(self.resto).and_then(|(de, resto)| {
                let (ate, resto) = ler_celula(resto.trim_start().strip_prefix(':')?.trim_start())?;
                Some((de, ate, resto))
            });
            let sozinha = ler_celula(self.resto).filter(|(_, r)| r.trim_start().starts_with([';', ')']));
            if let Some((de, ate, resto)) = intervalo.or(sozinha.map(|(c, resto)| (c, c, resto))) {
                self.resto = resto;
                // Um intervalo gigante não pode prender o programa.
                if ate.0.max(de.0) > 25 || ate.1.max(de.1) > 999 {
                    return Err(Erro::Formula.into());
                }
                for linha in de.1.min(ate.1)..=de.1.max(ate.1) {
                    for coluna in de.0.min(ate.0)..=de.0.max(ate.0) {
                        if let Some(n) = (self.valor)((coluna, linha))? {
                            r.juntar(n)?;
                        }
                    }
                }
            } else {
                let n = self.comparacao()?;
                r.juntar(n)?;
            }
            if !self.pegar(";") {
                return Ok(r);
            }
        }
    }
}

fn igual(a: &str, b: &str) -> bool {
    a.chars().flat_map(char::to_lowercase).eq(b.chars().flat_map(char::to_lowercase))
}
