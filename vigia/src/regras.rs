//! Regras de exame que chegam depois, em um pacote assinado.
//!
//! Um pacote só acrescenta regras. Nem assinado ele desliga as que já vêm no sistema, e nada
//! nele é executado.
use crate::assinatura::{conferir, ALTURA, ASSINATURA, PUBLICA};

const MARCA: &[u8; 16] = b"PANTHERA REGRAS1";
const INICIO: usize = MARCA.len() + 4;
/// Maior pacote: cabe em uma gaveta.
pub const MAIOR_PACOTE: usize = 16_000;
/// Máximo de regras em um pacote.
pub const REGRAS: usize = 64;
/// Máximo de trechos, somando todas as regras.
pub const TRECHOS: usize = 128;

/// Textos comuns em arquivos honestos. Regra que acusar algum deles é recusada.
const HONESTOS: [&str; 6] = [
    "!this program cannot be run in dos mode. kernel32.dll getprocaddress loadlibrarya user32.dll messageboxw exitprocess .text .rdata .reloc microsoft corporation",
    "%pdf-1.7 1 0 obj <</type /catalog /pages 2 0 r /openaction [3 0 r /fit]>> endobj stream endstream /producer (microsoft word) startxref %%eof",
    "pk [content_types].xml _rels/.rels word/document.xml xl/workbook.xml ppt/presentation.xml docprops/app.xml http://schemas.openxmlformats.org/",
    "<!doctype html><html lang=\"pt-br\"><head><meta charset=\"utf-8\"><title></title><script src=\"https://www.google.com/\"></script><style></style></head><body>",
    "bom dia, segue em anexo o relatório da reunião. qualquer dúvida estou à disposição. obrigada. please find attached the invoice for your account. password senha pix boleto",
    "import os import sys def main(): print( return true function() { console.log( const var let #include <stdio.h> int main(void) powershell write-host get-childitem param( cmd.exe /c echo off",
];

/// Uma regra: se todos os trechos aparecerem, o arquivo ganha o peso.
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub struct Regra<'a> {
    /// De 1 a 10. Com 10, basta ela para o arquivo ser perigoso.
    pub peso: u32,
    /// Técnica do MITRE ATT&CK.
    pub tecnica: &'a str,
    /// Explicação para mostrar.
    pub texto: &'a str,
    trechos: &'a str,
}

impl<'a> Regra<'a> {
    fn ler(linha: &'a str) -> Option<Self> {
        let (cabeca, resto) = linha.strip_prefix("regra ")?.split_once('|')?;
        let (peso, tecnica) = cabeca.trim().split_once(' ')?;
        let (texto, trechos) = resto.split_once('|')?;
        Some(Self { peso: peso.parse().ok()?, tecnica, texto: texto.trim(), trechos })
    }

    /// Trechos procurados, em minúsculas.
    pub fn trechos(&self) -> impl Iterator<Item = &'a str> {
        self.trechos.split('|').map(str::trim)
    }

    fn valida(&self) -> bool {
        let tecnica = self.tecnica.strip_prefix('T').is_some_and(|t| t.bytes().all(|b| b.is_ascii_digit() || b == b'.'));
        let texto = (4..=80).contains(&self.texto.len()) && !self.texto.contains(|c: char| c.is_control());
        let trecho = |t: &str| (4..=64).contains(&t.len()) && !t.chars().any(|c| c.is_control() || c.is_uppercase());
        (1..=10).contains(&self.peso) && tecnica && self.tecnica.len() <= 9 && texto && self.trechos().all(trecho)
    }
}

/// Conjunto de regras já conferido.
#[derive(Clone, Copy, Default, Debug)]
pub struct Regras<'a> {
    /// Número crescente. O sistema recusa um menor ou igual ao que já tem.
    pub versao: u32,
    /// Data em que foram escritas.
    pub data: &'a str,
    corpo: &'a str,
}

impl<'a> Regras<'a> {
    /// Lê o texto das regras. O erro diz o que corrigir.
    pub fn ler(texto: &'a str) -> Result<Self, &'static str> {
        let mut linhas = texto.splitn(4, '\n');
        let mut campo = |nome: &str| linhas.next()?.trim().strip_prefix(nome);
        if campo("panthera-regras 1") != Some("") {
            return Err("não é um texto de regras do Panthera");
        }
        let versao = campo("versao ").and_then(|v| v.parse().ok()).filter(|v| *v > 0).ok_or("versão inválida")?;
        let data = campo("data ").filter(|d| d.len() == 10 && d.bytes().all(|b| b.is_ascii_digit() || b == b'-'));
        let r = Self { versao, data: data.ok_or("data inválida")?, corpo: linhas.next().unwrap_or("") };
        let (mut regras, mut trechos) = (0, 0);
        for linha in r.linhas() {
            let regra = Regra::ler(linha).filter(Regra::valida).ok_or("há uma regra mal escrita")?;
            regras += 1;
            trechos += regra.trechos().count();
            if HONESTOS.iter().any(|h| regra.trechos().all(|t| h.contains(t))) {
                return Err("há uma regra que acusa arquivos honestos");
            }
        }
        match (regras, trechos) {
            (1..=REGRAS, 1..=TRECHOS) => Ok(r),
            _ => Err("o pacote precisa ter de 1 a 64 regras e até 128 trechos"),
        }
    }

    fn linhas(self) -> impl Iterator<Item = &'a str> {
        self.corpo.lines().map(str::trim).filter(|l| !l.is_empty() && !l.starts_with('#'))
    }

    /// As regras, na ordem do pacote.
    pub fn iter(self) -> impl Iterator<Item = Regra<'a>> {
        self.linhas().filter_map(Regra::ler)
    }
}

/// Monta a parte do pacote que é assinada. `None` se não couber.
pub fn montar<'b>(texto: &str, destino: &'b mut [u8; MAIOR_PACOTE]) -> Option<&'b [u8]> {
    let fim = INICIO + texto.len();
    if fim + ASSINATURA > MAIOR_PACOTE {
        return None;
    }
    destino[..MARCA.len()].copy_from_slice(MARCA);
    destino[MARCA.len()..INICIO].copy_from_slice(&(texto.len() as u32).to_le_bytes());
    destino[INICIO..fim].copy_from_slice(texto.as_bytes());
    Some(&destino[..fim])
}

/// Lê de novo um pacote que [`abrir_pacote`] já aceitou. Sem pacote, não há regra nenhuma.
pub fn reler(pacote: &[u8]) -> (&str, Regras<'_>) {
    let fim = pacote.len().saturating_sub(ASSINATURA);
    let texto = pacote.get(INICIO..fim).and_then(|t| core::str::from_utf8(t).ok()).unwrap_or("");
    (texto, Regras::ler(texto).unwrap_or_default())
}

/// Confere a assinatura e só depois lê as regras.
pub fn abrir_pacote<'a>(pacote: &'a [u8], publica: &[u8; PUBLICA]) -> Result<Regras<'a>, &'static str> {
    let fim = pacote.len().checked_sub(ASSINATURA).filter(|f| *f >= INICIO && pacote.len() <= MAIOR_PACOTE);
    let (dados, assinatura) = pacote.split_at(fim.ok_or("não é um pacote de regras")?);
    let tamanho = (dados.len() - INICIO) as u32;
    if dados[..MARCA.len()] != *MARCA || dados[MARCA.len()..INICIO] != tamanho.to_le_bytes() {
        return Err("não é um pacote de regras");
    }
    if !conferir::<ALTURA>(publica, dados, assinatura) {
        return Err("a assinatura não é da dona do sistema");
    }
    Regras::ler(core::str::from_utf8(&dados[INICIO..]).map_err(|_| "o texto não é UTF-8")?)
}
