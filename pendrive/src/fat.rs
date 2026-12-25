//! Pasta de arquivos que o Windows lê (FAT16). O sistema só acrescenta arquivos na raiz: não abre,
//! não altera e não apaga nenhum.
use gaveta::{Disco, Falha, SETOR};

/// Medidas de uma parte com arquivos.
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub struct Medidas {
    /// Onde começa no pendrive.
    pub inicio: u32,
    /// Tamanho total.
    pub setores: u32,
    /// Setores em cada bloco.
    pub por_bloco: u8,
    /// Setores de cada cópia da tabela.
    pub tabela: u16,
    /// Nome que aparece no Windows, com onze letras.
    pub nome: &'static [u8; 11],
}

/// A parte dos arquivos exportados.
pub const EXPORTADOS: Medidas =
    Medidas { inicio: crate::EXPORTADOS.inicio, setores: crate::EXPORTADOS.setores, por_bloco: 8, tabela: 128, nome: b"PANTHERA   " };
/// A parte de partida.
pub const PARTIDA: Medidas =
    Medidas { inicio: crate::PARTIDA.inicio, setores: crate::PARTIDA.setores, por_bloco: 4, tabela: 32, nome: b"PANTHERA OS" };

/// Lugares na pasta raiz.
pub const LUGARES: usize = 512;
/// Tamanho da ficha de um arquivo.
pub const FICHA: usize = 32;
const SETORES_DA_RAIZ: u32 = (LUGARES * FICHA / SETOR) as u32;
/// Bloco que fecha a corrente de um arquivo.
pub const ULTIMO: u16 = 0xFFFF;
/// 1º de janeiro de 1980: a data mais antiga que existe aqui, para não contar quando foi feito.
pub const SEM_DATA: u16 = 0x21;
const MAIOR_BLOCO: usize = 8 * SETOR;
/// Maior arquivo, em blocos.
const MAIOR: usize = 1024;

impl Medidas {
    /// Onde fica a tabela de blocos.
    pub fn da_tabela(&self) -> u32 {
        1
    }
    /// Onde fica a pasta raiz.
    pub fn da_raiz(&self) -> u32 {
        self.da_tabela() + 2 * self.tabela as u32
    }
    /// Onde fica um bloco. O primeiro é o 2.
    pub fn do_bloco(&self, n: u16) -> u32 {
        self.da_raiz() + SETORES_DA_RAIZ + (n as u32 - 2) * self.por_bloco as u32
    }
    /// Quantos números de bloco existem, contando os dois primeiros, que não são usados.
    pub fn blocos(&self) -> u16 {
        let cabem = (self.setores - self.da_raiz() - SETORES_DA_RAIZ) / self.por_bloco as u32 + 2;
        cabem.min(self.tabela as u32 * SETOR as u32 / 2) as u16
    }

    /// Primeiro setor da parte.
    pub fn abertura(&self) -> [u8; SETOR] {
        let mut s = [0; SETOR];
        s[..11].copy_from_slice(b"\xEB\x3C\x90PANTHERA");
        s[11..13].copy_from_slice(&512u16.to_le_bytes());
        s[13] = self.por_bloco;
        s[14] = 1;
        s[16] = 2;
        s[17..19].copy_from_slice(&(LUGARES as u16).to_le_bytes());
        s[21] = 0xF8;
        s[22..24].copy_from_slice(&self.tabela.to_le_bytes());
        s[24] = 63;
        s[26] = 255;
        s[28..32].copy_from_slice(&self.inicio.to_le_bytes());
        s[32..36].copy_from_slice(&self.setores.to_le_bytes());
        (s[36], s[38]) = (0x80, 0x29);
        s[39..43].copy_from_slice(b"PAN\0");
        s[43..54].copy_from_slice(self.nome);
        s[54..62].copy_from_slice(b"FAT16   ");
        s[62..64].copy_from_slice(&[0xEB, 0xFE]);
        s[510..].copy_from_slice(&[0x55, 0xAA]);
        s
    }
}

/// Ficha de um arquivo, com o nome em onze letras.
pub fn ficha(nome: &[u8; 11], tipo: u8, bloco: u16, tamanho: u32) -> [u8; FICHA] {
    let mut f = [0; FICHA];
    f[..11].copy_from_slice(nome);
    f[11] = tipo;
    // Mostra o nome em minúsculas.
    f[12] = if tipo == 0x20 { 0x18 } else { 0 };
    for i in [16, 18, 24] {
        f[i..i + 2].copy_from_slice(&SEM_DATA.to_le_bytes());
    }
    f[26..28].copy_from_slice(&bloco.to_le_bytes());
    f[28..].copy_from_slice(&tamanho.to_le_bytes());
    f
}

/// Um arquivo sendo escrito. Só passa a existir em [`Novo::terminar`].
pub struct Novo<'a, D> {
    disco: &'a mut D,
    corrente: [u16; MAIOR],
    blocos: usize,
    tamanho: usize,
    escrito: usize,
    pedaco: [u8; MAIOR_BLOCO],
    lugar: usize,
    nome: [u8; 11],
    falhou: Option<Falha>,
}

const M: Medidas = EXPORTADOS;
const BLOCO: usize = M.por_bloco as usize * SETOR;
const _: () = assert!(BLOCO == MAIOR_BLOCO);

/// Nome com número, como `TEXTO12 PDF`. `None` se não couber mais nenhum.
fn numerar(comeco: &[u8], extensao: &[u8; 3], n: u32) -> Option<[u8; 11]> {
    let mut nome = *b"           ";
    nome[..comeco.len()].copy_from_slice(comeco);
    nome[8..].copy_from_slice(extensao);
    let casas = n.checked_ilog10()? as usize + 1;
    let (mut resto, vagas) = (n, nome.get_mut(comeco.len()..8)?.get_mut(..casas)?);
    for v in vagas.iter_mut().rev() {
        *v = b'0' + (resto % 10) as u8;
        resto /= 10;
    }
    Some(nome)
}

fn numero(ficha: &[u8], comeco: &[u8], extensao: &[u8; 3]) -> Option<u32> {
    if ficha[8..11] != *extensao || !ficha.starts_with(comeco) {
        return None;
    }
    let algarismos = ficha[comeco.len()..8].iter().take_while(|b| b.is_ascii_digit());
    Some(algarismos.fold(0, |n: u32, b| n.saturating_mul(10).saturating_add((b - b'0') as u32)))
}

impl<'a, D: Disco> Novo<'a, D> {
    /// Reserva espaço para um arquivo. `disco` começa na parte dos exportados.
    pub fn criar(disco: &'a mut D, comeco: &[u8], extensao: &[u8; 3], tamanho: usize) -> Result<Self, Falha> {
        let mut s = [0; SETOR];
        disco.ler(0, &mut s)?;
        let certa = M.abertura();
        // Se alguém formatou esta parte de outro jeito, as posições não são as que conhecemos.
        if s[11..36] != certa[11..36] || s[510..] != certa[510..] {
            return Err(Falha::Adulterado);
        }
        let blocos = tamanho.div_ceil(BLOCO);
        if blocos == 0 || blocos > MAIOR {
            return Err(Falha::Invalido);
        }
        let (mut corrente, mut n) = ([0; MAIOR], 0);
        'tabela: for t in 0..M.tabela {
            disco.ler(M.da_tabela() + t as u32, &mut s)?;
            for (i, par) in s.as_chunks::<2>().0.iter().enumerate() {
                let bloco = t * 256 + i as u16;
                if bloco >= M.blocos() || n == blocos {
                    break 'tabela;
                }
                if bloco >= 2 && *par == [0, 0] {
                    corrente[n] = bloco;
                    n += 1;
                }
            }
        }
        if n < blocos {
            return Err(Falha::Invalido);
        }
        let (mut lugar, mut maior, mut acabou) = (None, 0, false);
        for r in 0..SETORES_DA_RAIZ {
            disco.ler(M.da_raiz() + r, &mut s)?;
            for (i, f) in s.as_chunks::<FICHA>().0.iter().enumerate() {
                acabou |= f[0] == 0;
                if acabou || f[0] == 0xE5 {
                    lugar = lugar.or(Some(r as usize * (SETOR / FICHA) + i));
                } else if let Some(n) = numero(f, comeco, extensao) {
                    maior = maior.max(n);
                }
            }
        }
        let nome = numerar(comeco, extensao, maior.saturating_add(1)).ok_or(Falha::Invalido)?;
        let lugar = lugar.ok_or(Falha::Invalido)?;
        Ok(Self { disco, corrente, blocos, tamanho, escrito: 0, pedaco: [0; MAIOR_BLOCO], lugar, nome, falhou: None })
    }

    /// Acrescenta dados. Uma falha é guardada e aparece no fim.
    pub fn por(&mut self, mut dados: &[u8]) {
        if self.escrito + dados.len() > self.tamanho {
            self.falhou = Some(Falha::Invalido);
        }
        while !dados.is_empty() && self.falhou.is_none() {
            let dentro = self.escrito % BLOCO;
            let n = dados.len().min(BLOCO - dentro);
            self.pedaco[dentro..dentro + n].copy_from_slice(&dados[..n]);
            self.escrito += n;
            dados = &dados[n..];
            if self.escrito.is_multiple_of(BLOCO) || self.escrito == self.tamanho {
                let bloco = self.corrente[(self.escrito - 1) / BLOCO];
                self.falhou = self.disco.gravar_varios(M.do_bloco(bloco), &self.pedaco).err();
                self.pedaco.fill(0);
            }
        }
    }

    /// Liga os blocos e cria a ficha do arquivo. Antes disso, nada aparece na pasta.
    pub fn terminar(self) -> Result<[u8; 11], Falha> {
        if let Some(f) = self.falhou {
            return Err(f);
        }
        if self.escrito != self.tamanho {
            return Err(Falha::Invalido);
        }
        let corrente = &self.corrente[..self.blocos];
        self.disco.confirmar()?;
        for t in 0..M.tabela {
            if !corrente.iter().any(|b| b / 256 == t) {
                continue;
            }
            let mut s = [0; SETOR];
            self.disco.ler(M.da_tabela() + t as u32, &mut s)?;
            for (i, b) in corrente.iter().enumerate().filter(|(_, b)| **b / 256 == t) {
                let proximo = corrente.get(i + 1).copied().unwrap_or(ULTIMO);
                s[*b as usize % 256 * 2..][..2].copy_from_slice(&proximo.to_le_bytes());
            }
            for copia in 0..2 {
                self.disco.gravar(M.da_tabela() + copia * M.tabela as u32 + t as u32, &s)?;
            }
        }
        self.disco.confirmar()?;
        let (setor, dentro) = (M.da_raiz() + (self.lugar * FICHA / SETOR) as u32, self.lugar * FICHA % SETOR);
        let mut s = [0; SETOR];
        self.disco.ler(setor, &mut s)?;
        s[dentro..dentro + FICHA].copy_from_slice(&ficha(&self.nome, 0x20, corrente[0], self.tamanho as u32));
        self.disco.gravar(setor, &s)?;
        self.disco.confirmar()?;
        Ok(self.nome)
    }
}
