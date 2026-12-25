//! Montagem de texto em um espaço fixo.
use core::fmt;

/// Escreve em um trecho de memória emprestado. Se não couber, falha sem cortar no meio.
pub struct Saida<'a> {
    destino: &'a mut [u8],
    usados: usize,
}

impl<'a> Saida<'a> {
    /// Começa vazia.
    pub fn nova(destino: &'a mut [u8]) -> Self {
        Self { destino, usados: 0 }
    }

    /// Bytes já escritos.
    pub fn len(&self) -> usize {
        self.usados
    }

    /// Diz se nada foi escrito.
    pub fn is_empty(&self) -> bool {
        self.usados == 0
    }

    /// Acrescenta bytes.
    pub fn bytes(&mut self, dados: &[u8]) -> fmt::Result {
        let vaga = self.destino.get_mut(self.usados..self.usados + dados.len()).ok_or(fmt::Error)?;
        vaga.copy_from_slice(dados);
        self.usados += dados.len();
        Ok(())
    }

    /// Troca bytes já escritos.
    pub fn trocar(&mut self, inicio: usize, dados: &[u8]) {
        self.destino[..self.usados][inicio..inicio + dados.len()].copy_from_slice(dados);
    }
}

impl fmt::Write for Saida<'_> {
    fn write_str(&mut self, s: &str) -> fmt::Result {
        self.bytes(s.as_bytes())
    }
}

/// Texto curto com espaço próprio. O excesso é cortado entre letras.
#[derive(Clone, Copy)]
pub struct Frase<const N: usize> {
    bytes: [u8; N],
    tamanho: usize,
}

impl<const N: usize> Frase<N> {
    /// Começa vazia.
    pub const fn nova() -> Self {
        Self { bytes: [0; N], tamanho: 0 }
    }

    /// Monta com `format_args!`.
    pub fn de(texto: fmt::Arguments) -> Self {
        let mut f = Self::nova();
        // Só falha por falta de espaço, e então fica o que coube.
        let _ = fmt::write(&mut f, texto);
        f
    }

    /// Conteúdo.
    pub fn texto(&self) -> &str {
        core::str::from_utf8(&self.bytes[..self.tamanho]).unwrap_or("")
    }

    /// Acrescenta uma letra; `false` se não couber.
    pub fn letra(&mut self, c: char) -> bool {
        let fim = self.tamanho + c.len_utf8();
        let Some(vaga) = self.bytes.get_mut(self.tamanho..fim) else { return false };
        c.encode_utf8(vaga);
        self.tamanho = fim;
        true
    }

    /// Apaga a última letra.
    pub fn apagar(&mut self) {
        self.tamanho -= self.texto().chars().next_back().map_or(0, char::len_utf8);
    }

    /// Esvazia, sem deixar o conteúdo para trás.
    pub fn limpar(&mut self) {
        *self = Self::nova();
    }
}

impl<const N: usize> fmt::Write for Frase<N> {
    fn write_str(&mut self, s: &str) -> fmt::Result {
        if s.chars().all(|c| self.letra(c)) { Ok(()) } else { Err(fmt::Error) }
    }
}
