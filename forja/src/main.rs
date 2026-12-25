//! Monta a imagem do Panthera OS: `forja SISTEMA.EFI SAIDA.iso`.
//!
//! O mesmo arquivo serve gravado em um pendrive, onde guarda dados, e como DVD de uma máquina
//! virtual, onde só demonstra o sistema.
use std::fs::File;
use std::io::{self, Seek, SeekFrom, Write};
use std::{env, fs, process};

use gaveta::SETOR;
use pendrive::fat::{self, Medidas};
use pendrive::{escrever_tabela, tranca, DADOS, EXPORTADOS, PARTIDA, TOTAL};

const LEIA_ME: &str = "PANTHERA OS\r\nPowered by Mariana BS\r\n\r\n\
    Os arquivos que voce exportar no Panthera OS aparecem aqui.\r\n\
    Eles saem sem cifra: qualquer pessoa com este pendrive pode abri-los.\r\n\
    O que esta dentro do sistema fica em outra parte, cifrada.\r\n\r\n\
    Se o Windows oferecer para formatar o pendrive, recuse: isso apaga tudo.\r\n";
const PASTA: u8 = 0x10;
const ARQUIVO: u8 = 0x20;
const ROTULO: u8 = 0x08;
/// Setor de DVD, em setores de disco.
const DVD: u32 = 4;

/// Pasta em que fica, nome, tipo e conteúdo.
type Item<'a> = (Option<usize>, &'a [u8; 11], u8, &'a [u8]);

struct Imagem(File);

impl Imagem {
    fn por(&mut self, setor: u32, dados: &[u8]) -> io::Result<()> {
        self.0.seek(SeekFrom::Start(setor as u64 * SETOR as u64))?;
        self.0.write_all(dados)
    }

    /// Escreve uma parte com arquivos. Uma pasta precisa vir antes do que há nela.
    fn arquivos(&mut self, m: &Medidas, itens: &[Item]) -> io::Result<()> {
        let bloco = m.por_bloco as usize * SETOR;
        let mut tabela = vec![0xFFF8u16, fat::ULTIMO];
        let mut raiz = fat::ficha(m.nome, ROTULO, 0, 0).to_vec();
        let mut pastas: Vec<Option<(u16, Vec<u8>)>> = Vec::new();
        for (dentro, nome, tipo, dados) in itens {
            let primeiro = u16::try_from(tabela.len()).map_err(io::Error::other)?;
            let blocos = dados.len().div_ceil(bloco).max(1);
            if tabela.len() + blocos > m.blocos() as usize {
                return Err(io::Error::other("não cabe na imagem"));
            }
            tabela.extend((1..blocos).map(|i| primeiro + i as u16).chain([fat::ULTIMO]));
            let acima = match dentro {
                Some(i) => pastas[*i].as_ref().map_or(0, |p| p.0),
                None => 0,
            };
            let f = fat::ficha(nome, *tipo, primeiro, dados.len() as u32);
            match dentro {
                Some(i) => pastas[*i].as_mut().expect("não é pasta").1.extend(f),
                None => raiz.extend(f),
            }
            if *tipo == PASTA {
                let mut lista = fat::ficha(b".          ", PASTA, primeiro, 0).to_vec();
                lista.extend(fat::ficha(b"..         ", PASTA, acima, 0));
                pastas.push(Some((primeiro, lista)));
            } else {
                self.por(m.inicio + m.do_bloco(primeiro), dados)?;
                pastas.push(None);
            }
        }
        for (n, lista) in pastas.into_iter().flatten() {
            self.por(m.inicio + m.do_bloco(n), &lista)?;
        }
        let tabela: Vec<u8> = tabela.into_iter().flat_map(u16::to_le_bytes).collect();
        self.por(m.inicio, &m.abertura())?;
        for copia in 0..2 {
            self.por(m.inicio + m.da_tabela() + copia * m.tabela as u32, &tabela)?;
        }
        self.por(m.inicio + m.da_raiz(), &raiz)
    }

    /// Fichas de DVD, que apontam para a mesma parte de partida.
    fn dvd(&mut self) -> io::Result<()> {
        let dos_dois = |n: u32| [n.to_le_bytes(), n.to_be_bytes()].concat();
        let dos_dois_curto = |n: u16| [n.to_le_bytes(), n.to_be_bytes()].concat();
        const RAIZ: u32 = 22;
        let lista = |nome: u8| {
            let mut r = vec![34, 0];
            r.extend(dos_dois(RAIZ));
            r.extend(dos_dois(2048));
            r.extend([80, 1, 1, 0, 0, 0, 0, 2, 0, 0]);
            r.extend(dos_dois_curto(1));
            r.extend([1, nome]);
            r
        };
        let ficha = |tipo: u8| {
            let mut f = vec![0; 2048];
            f[..7].copy_from_slice(&[tipo, b'C', b'D', b'0', b'0', b'1', 1]);
            f
        };
        let mut p = ficha(1);
        p[8..72].fill(b' ');
        p[40..51].copy_from_slice(b"PANTHERA_OS");
        p[80..88].copy_from_slice(&dos_dois(TOTAL / DVD));
        for (i, v) in [(120, 1), (124, 1), (128, 2048), (132, 10)] {
            p[i..i + 4].copy_from_slice(&if i == 132 { [10, 0, 0, 0] } else { dos_dois_curto(v).try_into().expect("quatro bytes") });
        }
        p[136..140].copy_from_slice(&[0, 0, 0, 10]);
        p[140..144].copy_from_slice(&20u32.to_le_bytes());
        p[148..152].copy_from_slice(&21u32.to_be_bytes());
        p[156..190].copy_from_slice(&lista(0));
        p[190..813].fill(b' ');
        for i in 0..4 {
            p[813 + i * 17..][..16].fill(b'0');
        }
        p[881] = 1;
        let mut boot = ficha(0);
        boot[7..30].copy_from_slice(b"EL TORITO SPECIFICATION");
        boot[71..75].copy_from_slice(&19u32.to_le_bytes());
        // O catálogo tem a conferência, em que tudo somado dá zero, e a partida UEFI.
        let mut c = vec![0; 2048];
        c[..2].copy_from_slice(&[1, 0xEF]);
        c[30..32].copy_from_slice(&[0x55, 0xAA]);
        let soma = c[..32].chunks(2).fold(0u16, |s, p| s.wrapping_add(u16::from_le_bytes([p[0], p[1]])));
        c[28..30].copy_from_slice(&soma.wrapping_neg().to_le_bytes());
        c[32] = 0x88;
        c[38..40].copy_from_slice(&(PARTIDA.setores as u16).to_le_bytes());
        c[40..44].copy_from_slice(&(PARTIDA.inicio / DVD).to_le_bytes());
        let caminho = |onde: [u8; 4], pai: [u8; 2]| [&[1, 0], &onde[..], &pai[..], &[0, 0]].concat();
        let paginas = [
            (16, p),
            (17, boot),
            (18, ficha(255)),
            (19, c),
            (20, caminho(RAIZ.to_le_bytes(), [1, 0])),
            (21, caminho(RAIZ.to_be_bytes(), [0, 1])),
            (RAIZ, [lista(0), lista(1)].concat()),
        ];
        paginas.into_iter().try_for_each(|(n, dados)| self.por(n * DVD, &dados))
    }
}

fn montar(sistema: &[u8], saida: &str) -> io::Result<()> {
    let mut i = Imagem(File::create(saida)?);
    // Zera tudo: a parte dos dados precisa nascer vazia.
    i.0.set_len(TOTAL as u64 * SETOR as u64)?;
    let mut primeiro = [0; SETOR];
    escrever_tabela(&mut primeiro);
    i.por(0, &primeiro)?;
    i.dvd()?;
    i.arquivos(&fat::EXPORTADOS, &[(None, b"LEIA-ME TXT", ARQUIVO, LEIA_ME.as_bytes())])?;
    i.arquivos(
        &fat::PARTIDA,
        &[(None, b"EFI        ", PASTA, b""), (Some(0), b"BOOT       ", PASTA, b""), (Some(1), b"BOOTX64 EFI", ARQUIVO, sistema)],
    )?;
    i.por(DADOS.inicio, &tranca::ficha())?;
    i.0.sync_all()
}

const _: () = assert!(EXPORTADOS.inicio > 23 * DVD && PARTIDA.inicio.is_multiple_of(DVD) && PARTIDA.setores <= u16::MAX as u32);

fn main() {
    let args: Vec<String> = env::args().skip(1).collect();
    let [sistema, saida] = &args[..] else {
        eprintln!("Uso: forja SISTEMA.EFI SAIDA.iso");
        process::exit(2);
    };
    if let Err(e) = fs::read(sistema).and_then(|s| montar(&s, saida)) {
        eprintln!("Não consegui montar a imagem: {e}");
        process::exit(1);
    }
    println!("{saida}");
}
