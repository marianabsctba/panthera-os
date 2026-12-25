//! Planilha pequena, que cabe em uma gaveta do disco.
use core::fmt::{self, Write};

use crate::formula::{calcular, ler_celula, Celula, Parada};
use crate::numero::{Erro, Numero};
use crate::saida::{Frase, Saida};

/// Quantidade de colunas.
pub const COLUNAS: usize = 10;
/// Quantidade de linhas.
pub const LINHAS: usize = 60;
/// Maior conteúdo de uma célula, em bytes.
pub const LARGURA: usize = 64;

/// Resultado de uma célula.
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub enum Valor {
    /// Nada escrito.
    Vazio,
    /// Texto comum.
    Texto,
    /// Número, digitado ou calculado.
    Numero(Numero),
    /// Fórmula sem resultado.
    Erro(Erro),
    /// Ainda não calculado.
    Pendente,
}

/// Conteúdo e resultado de todas as células.
pub struct Planilha {
    celulas: [[Frase<LARGURA>; COLUNAS]; LINHAS],
    valores: [[Valor; COLUNAS]; LINHAS],
}

impl Planilha {
    /// Planilha em branco.
    pub const fn nova() -> Self {
        Self {
            celulas: [[Frase::nova(); COLUNAS]; LINHAS],
            valores: [[Valor::Vazio; COLUNAS]; LINHAS],
        }
    }

    /// Apaga tudo.
    pub fn limpar(&mut self) {
        for linha in 0..LINHAS {
            for coluna in 0..COLUNAS {
                self.celulas[linha][coluna].limpar();
                self.valores[linha][coluna] = Valor::Vazio;
            }
        }
    }

    /// O que foi digitado.
    pub fn conteudo(&self, (coluna, linha): Celula) -> &str {
        self.celulas[linha][coluna].texto()
    }

    /// O resultado.
    pub fn valor(&self, (coluna, linha): Celula) -> Valor {
        self.valores[linha][coluna]
    }

    /// Escreve em uma célula e recalcula.
    pub fn escrever(&mut self, celula: Celula, texto: &str) {
        self.por(celula, texto);
        self.recalcular();
    }

    fn por(&mut self, (coluna, linha): Celula, texto: &str) {
        let c = &mut self.celulas[linha][coluna];
        c.limpar();
        for letra in texto.chars().filter(|l| !l.is_control()) {
            if !c.letra(letra) {
                break;
            }
        }
    }

    /// Calcula tudo, em rodadas. O que sobrar sem resultado depende de si mesmo.
    fn recalcular(&mut self) {
        for linha in 0..LINHAS {
            for coluna in 0..COLUNAS {
                let t = self.celulas[linha][coluna].texto();
                self.valores[linha][coluna] = match Numero::ler(t) {
                    _ if t.trim().is_empty() => Valor::Vazio,
                    _ if t.starts_with('=') => Valor::Pendente,
                    Some(n) => Valor::Numero(n),
                    None => Valor::Texto,
                };
            }
        }
        let mut avancou = true;
        while avancou {
            avancou = false;
            for linha in 0..LINHAS {
                for coluna in 0..COLUNAS {
                    if self.valores[linha][coluna] == Valor::Pendente {
                        let v = self.resolver((coluna, linha));
                        avancou |= v != Valor::Pendente;
                        self.valores[linha][coluna] = v;
                    }
                }
            }
        }
        for v in self.valores.iter_mut().flatten() {
            if *v == Valor::Pendente {
                *v = Valor::Erro(Erro::Ciclo);
            }
        }
    }

    fn resolver(&self, celula: Celula) -> Valor {
        let mut buscar = |(coluna, linha): Celula| {
            match self.valores.get(linha).and_then(|l| l.get(coluna)) {
                None => Err(Erro::Formula.into()),
                Some(Valor::Vazio | Valor::Texto) => Ok(None),
                Some(Valor::Numero(n)) => Ok(Some(*n)),
                Some(Valor::Erro(e)) => Err((*e).into()),
                Some(Valor::Pendente) => Err(Parada::Espera),
            }
        };
        match calcular(&self.conteudo(celula)[1..], &mut buscar) {
            Ok(n) => Valor::Numero(n),
            Err(Parada::Erro(e)) => Valor::Erro(e),
            Err(Parada::Espera) => Valor::Pendente,
        }
    }

    /// Grava como texto simples. Só entra o que foi digitado.
    pub fn guardar(&self, saida: &mut Saida) -> fmt::Result {
        for linha in 0..LINHAS {
            for coluna in 0..COLUNAS {
                let t = self.conteudo((coluna, linha));
                if !t.is_empty() {
                    writeln!(saida, "{}{} {t}", letra(coluna), linha + 1)?;
                }
            }
        }
        Ok(())
    }

    /// Carrega o que [`Planilha::guardar`] gravou, ignorando linhas sem sentido.
    pub fn carregar(&mut self, texto: &str) {
        self.limpar();
        for linha in texto.lines() {
            if let Some((celula, resto)) = ler_celula(linha) {
                if celula.0 < COLUNAS && celula.1 < LINHAS {
                    self.por(celula, resto.strip_prefix(' ').unwrap_or(resto));
                }
            }
        }
        self.recalcular();
    }

    /// Exporta os resultados em CSV, com `;`, como o Excel brasileiro espera.
    pub fn csv(&self, saida: &mut Saida) -> fmt::Result {
        let usada = |l: &usize| self.celulas[*l].iter().any(|c| !c.texto().is_empty());
        // Marca de UTF-8: sem ela, o Excel troca os acentos.
        saida.write_str("\u{FEFF}")?;
        for linha in 0..(0..LINHAS).rev().find(usada).map_or(0, |l| l + 1) {
            for coluna in 0..COLUNAS {
                if coluna > 0 {
                    saida.write_char(';')?;
                }
                match self.valor((coluna, linha)) {
                    Valor::Vazio | Valor::Pendente => {}
                    Valor::Numero(n) => {
                        // Sem o ponto de milhar, que alguns programas leem como decimal.
                        let texto = Frase::<48>::de(format_args!("{n}"));
                        for c in texto.texto().chars().filter(|c| *c != '.') {
                            saida.write_char(c)?;
                        }
                    }
                    Valor::Erro(e) => citar(saida, e.texto())?,
                    Valor::Texto => citar(saida, self.conteudo((coluna, linha)))?,
                }
            }
            saida.write_str("\r\n")?;
        }
        Ok(())
    }
}

/// Entre aspas e, se o Excel fosse executar o texto como fórmula, com apóstrofo na frente.
fn citar(saida: &mut Saida, texto: &str) -> fmt::Result {
    saida.write_char('"')?;
    if texto.trim_start().starts_with(['=', '+', '-', '@']) {
        saida.write_char('\'')?;
    }
    for c in texto.chars() {
        if c == '"' {
            saida.write_char('"')?;
        }
        saida.write_char(c)?;
    }
    saida.write_char('"')
}

/// Letra de uma coluna.
pub fn letra(coluna: usize) -> char {
    (b'A' + coluna as u8) as char
}
