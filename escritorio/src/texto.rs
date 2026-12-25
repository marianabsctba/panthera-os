//! Texto editável, com cursor, seleção, desfazer e quebra de linha pela largura.
use core::ops::Range;

/// Maior documento, em bytes: o que cabe em uma gaveta do disco.
pub const CAPACIDADE: usize = 16_372;
/// Quantos passos dá para desfazer.
const PASSOS: usize = 64;
const SOBRAS: usize = 4096;

/// Marca de título no começo da linha.
pub const TITULO: &str = "# ";

/// Uma troca: em `inicio`, `novo` bytes entraram no lugar de um trecho guardado em `sobras`.
#[derive(Clone, Copy)]
struct Troca {
    inicio: usize,
    novo: usize,
    antigo: usize,
}

/// Documento aberto.
pub struct Texto {
    bytes: [u8; CAPACIDADE],
    tamanho: usize,
    cursor: usize,
    ancora: usize,
    trocas: [Troca; PASSOS],
    quantas: usize,
    sobras: [u8; SOBRAS],
    usadas: usize,
}

impl Texto {
    /// Documento vazio.
    pub const fn novo() -> Self {
        Self {
            bytes: [0; CAPACIDADE],
            tamanho: 0,
            cursor: 0,
            ancora: 0,
            trocas: [Troca { inicio: 0, novo: 0, antigo: 0 }; PASSOS],
            quantas: 0,
            sobras: [0; SOBRAS],
            usadas: 0,
        }
    }

    /// Troca o documento inteiro, sem deixar nada do anterior na memória.
    pub fn abrir(&mut self, texto: &str) {
        self.bytes.fill(0);
        self.sobras.fill(0);
        let texto = &texto[..texto.floor_char_boundary(CAPACIDADE)];
        self.bytes[..texto.len()].copy_from_slice(texto.as_bytes());
        self.tamanho = texto.len();
        (self.cursor, self.ancora, self.quantas, self.usadas) = (0, 0, 0, 0);
    }

    /// Conteúdo.
    pub fn texto(&self) -> &str {
        // As operações só trocam trechos inteiros de texto válido.
        core::str::from_utf8(&self.bytes[..self.tamanho]).unwrap_or("")
    }

    /// Posição do cursor, em bytes.
    pub fn cursor(&self) -> usize {
        self.cursor
    }

    /// Trecho selecionado.
    pub fn selecao(&self) -> Range<usize> {
        self.cursor.min(self.ancora)..self.cursor.max(self.ancora)
    }

    /// Leva o cursor a uma posição, estendendo a seleção ou não.
    pub fn ir(&mut self, posicao: usize, selecionar: bool) {
        self.cursor = self.texto().floor_char_boundary(posicao);
        if !selecionar {
            self.ancora = self.cursor;
        }
    }

    /// Posição da letra anterior.
    pub fn antes(&self, p: usize) -> usize {
        self.texto()[..p].char_indices().next_back().map_or(0, |(i, _)| i)
    }

    /// Posição da próxima letra.
    pub fn depois(&self, p: usize) -> usize {
        p + self.texto()[p..].chars().next().map_or(0, char::len_utf8)
    }

    /// Começo do parágrafo que contém `p`.
    pub fn paragrafo(&self, p: usize) -> usize {
        self.texto()[..p].rfind('\n').map_or(0, |i| i + 1)
    }

    /// Seleciona tudo.
    pub fn tudo(&mut self) {
        (self.ancora, self.cursor) = (0, self.tamanho);
    }

    /// Escreve no lugar da seleção; `false` se não couber.
    pub fn escrever(&mut self, novo: &str) -> bool {
        let trecho = self.selecao();
        self.trocar(trecho, novo)
    }

    /// Apaga a seleção ou, sem seleção, a letra anterior ou a seguinte.
    pub fn apagar(&mut self, para_tras: bool) {
        let mut trecho = self.selecao();
        if trecho.is_empty() {
            if para_tras {
                trecho.start = self.antes(trecho.start);
            } else {
                trecho.end = self.depois(trecho.end);
            }
        }
        self.trocar(trecho, "");
    }

    /// Liga ou desliga o título no parágrafo do cursor.
    pub fn alternar_titulo(&mut self) {
        let p = self.paragrafo(self.cursor);
        let cursor = self.cursor;
        if self.texto()[p..].starts_with(TITULO) {
            self.trocar(p..p + TITULO.len(), "");
            self.ir(cursor.saturating_sub(TITULO.len()).max(p), false);
        } else if self.trocar(p..p, TITULO) {
            self.ir(cursor + TITULO.len(), false);
        }
    }

    /// Volta uma alteração; `false` se não houver.
    pub fn desfazer(&mut self) -> bool {
        let Some(i) = self.quantas.checked_sub(1) else { return false };
        self.quantas = i;
        let t = self.trocas[i];
        self.usadas -= t.antigo;
        let mut antigo = [0; SOBRAS];
        antigo[..t.antigo].copy_from_slice(&self.sobras[self.usadas..][..t.antigo]);
        self.sobras[self.usadas..].fill(0);
        self.substituir(t.inicio..t.inicio + t.novo, &antigo[..t.antigo]);
        self.ir(t.inicio + t.antigo, false);
        true
    }

    fn trocar(&mut self, trecho: Range<usize>, novo: &str) -> bool {
        if self.tamanho - trecho.len() + novo.len() > CAPACIDADE {
            return false;
        }
        if !trecho.is_empty() || !novo.is_empty() {
            self.lembrar(&trecho, novo);
            self.substituir(trecho.clone(), novo.as_bytes());
        }
        self.ir(trecho.start + novo.len(), false);
        true
    }

    fn lembrar(&mut self, trecho: &Range<usize>, novo: &str) {
        // Letras seguidas viram um passo só, até a próxima palavra.
        if let Some(t) = self.quantas.checked_sub(1).map(|i| &mut self.trocas[i]) {
            let continua = trecho.is_empty() && t.novo > 0 && t.inicio + t.novo == trecho.start;
            if continua && novo.chars().all(|c| !c.is_whitespace()) {
                t.novo += novo.len();
                return;
            }
        }
        let antigo = trecho.len();
        if antigo > SOBRAS {
            // Grande demais para guardar: o histórico recomeça daqui.
            (self.quantas, self.usadas) = (0, 0);
            return;
        }
        while self.quantas == PASSOS || self.usadas + antigo > SOBRAS {
            let primeira = self.trocas[0].antigo;
            self.trocas.copy_within(1.., 0);
            self.sobras.copy_within(primeira.., 0);
            self.quantas -= 1;
            self.usadas -= primeira;
        }
        self.sobras[self.usadas..][..antigo].copy_from_slice(&self.bytes[trecho.clone()]);
        self.usadas += antigo;
        self.trocas[self.quantas] = Troca { inicio: trecho.start, novo: novo.len(), antigo };
        self.quantas += 1;
    }

    fn substituir(&mut self, trecho: Range<usize>, novo: &[u8]) {
        let (fim, antes) = (trecho.start + novo.len(), self.tamanho);
        self.bytes.copy_within(trecho.end..antes, fim);
        self.bytes[trecho.start..fim].copy_from_slice(novo);
        self.tamanho = antes - trecho.len() + novo.len();
        if self.tamanho < antes {
            self.bytes[self.tamanho..antes].fill(0);
        }
    }
}

/// Uma linha como aparece na tela ou no papel.
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub struct Linha {
    /// Primeiro byte.
    pub inicio: usize,
    /// Byte seguinte ao último, sem o fim de linha.
    pub fim: usize,
    /// Se faz parte de um título.
    pub titulo: bool,
}

/// Divide o texto em linhas de até `limite`, quebrando entre palavras quando dá.
/// `medir` devolve a largura de uma letra; o segundo argumento diz se é de título.
pub fn linhas<'a, M>(texto: &'a str, limite: usize, medir: M) -> impl Iterator<Item = Linha> + 'a
where
    M: Fn(char, bool) -> usize + 'a,
{
    let mut proxima = Some(0);
    let mut titulo = false;
    core::iter::from_fn(move || {
        let inicio = proxima?;
        if inicio == 0 || texto.as_bytes()[inicio - 1] == b'\n' {
            titulo = texto[inicio..].starts_with(TITULO);
        }
        let (mut largura, mut espaco) = (0, None);
        for (i, c) in texto[inicio..].char_indices() {
            let i = inicio + i;
            if c == '\n' {
                proxima = Some(i + 1);
                return Some(Linha { inicio, fim: i, titulo });
            }
            largura += medir(c, titulo);
            // O espaço do fim pode passar da margem; a primeira letra entra mesmo sem caber.
            if largura > limite && c != ' ' && i > inicio {
                let fim = espaco.unwrap_or(i);
                proxima = Some(fim);
                return Some(Linha { inicio, fim, titulo });
            }
            if c == ' ' {
                espaco = Some(i + 1);
            }
        }
        proxima = None;
        Some(Linha { inicio, fim: texto.len(), titulo })
    })
}
