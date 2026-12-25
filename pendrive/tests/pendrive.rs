//! O pendrive nas mãos de quem o achou na rua, e o que não pode estragar nele.
use std::collections::HashMap;

use gaveta::{Disco, Falha, SETOR};
use nucleo::Entropia;
use pendrive::fat::{Medidas, Novo, EXPORTADOS, ULTIMO};
use pendrive::frase::{Digitada, Frase, LETRAS};
use pendrive::tranca::{self, Estado};
use pendrive::{e_nosso, escrever_tabela, DADOS, GAVETAS};

#[derive(Clone, Default)]
struct Memoria {
    setores: HashMap<u32, [u8; SETOR]>,
    energia: Option<usize>,
}

impl Disco for Memoria {
    fn ler(&mut self, s: u32, d: &mut [u8; SETOR]) -> Result<(), Falha> {
        *d = self.setores.get(&s).copied().unwrap_or([0; SETOR]);
        Ok(())
    }
    fn gravar(&mut self, s: u32, d: &[u8; SETOR]) -> Result<(), Falha> {
        if let Some(e) = self.energia.as_mut() {
            *e = e.checked_sub(1).ok_or(Falha::Disco)?;
        }
        self.setores.insert(s, *d);
        Ok(())
    }
    fn confirmar(&mut self) -> Result<(), Falha> {
        Ok(())
    }
}

struct Sorte(u128);
impl Entropia for Sorte {
    fn sortear(&mut self) -> Option<u128> {
        self.0 = self.0.wrapping_mul(0xDA94_2042_E4DD_58B5_2D99_57F4_5C95_7F2D).wrapping_add(1);
        Some(self.0 ^ self.0 >> 64)
    }
}

fn digitar(t: &str) -> Option<Frase> {
    let mut d = Digitada::default();
    t.chars().for_each(|c| d.por(c));
    d.pronta()
}

fn fechada(m: &mut Memoria) -> tranca::Tranca {
    match tranca::olhar(m).unwrap() {
        Estado::Fechado(t) => t,
        _ => panic!("não está fechado"),
    }
}

#[test]
fn a_frase_digitada_abre_e_outra_nao() {
    let (mut m, frase) = (Memoria::default(), Frase::sortear(&mut Sorte(5)).unwrap());
    assert!(matches!(tranca::olhar(&mut m), Ok(Estado::Novo)));
    let chave = tranca::criar(&mut m, &frase, 2, &mut Sorte(9)).unwrap();
    let t = fechada(&mut m);
    assert_eq!(t.leiaute(), 2);
    let escrita: Vec<&str> = frase.palavras().collect();
    assert_eq!(escrita.len(), 4);
    assert!(t.abrir(&digitar(&escrita.join(" ").to_uppercase()).unwrap()) == Some(chave));
    assert!(t.abrir(&Frase::sortear(&mut Sorte(6)).unwrap()).is_none());
    // Nem a chave nem a frase estão no disco.
    for s in m.setores.values() {
        assert!(!s.windows(8).any(|j| chave.windows(8).any(|c| c == j)));
        assert!(!s.windows(6).any(|j| escrita.iter().any(|p| p.as_bytes() == j)));
    }
}

#[test]
fn frases_nao_se_repetem_e_usam_todas_as_silabas() {
    let (mut sorte, mut vistas, mut silabas) = (Sorte(1), std::collections::HashSet::new(), std::collections::HashSet::new());
    for _ in 0..2000 {
        let f: String = Frase::sortear(&mut sorte).unwrap().palavras().collect();
        assert_eq!(f.len(), LETRAS);
        (0..LETRAS).step_by(2).for_each(|i| { silabas.insert(f[i..i + 2].to_string()); });
        assert!(vistas.insert(f));
    }
    assert_eq!(silabas.len(), 64);
}

#[test]
fn mexer_na_tranca_nao_abre_nem_recria() {
    let (mut m, frase) = (Memoria::default(), Frase::sortear(&mut Sorte(5)).unwrap());
    let chave = tranca::criar(&mut m, &frase, 0, &mut Sorte(9)).unwrap();
    let (a, b) = (8, 16);
    // Uma cópia estragada: a outra abre.
    for i in [0, 17, 21, 30, 60, 85, 100] {
        let mut x = m.clone();
        x.setores.get_mut(&a).unwrap()[i] ^= 1;
        assert!(fechada(&mut x).abrir(&frase) == Some(chave), "byte {i}");
        x.setores.get_mut(&b).unwrap()[i] ^= 1;
        match tranca::olhar(&mut x).unwrap() {
            Estado::Fechado(t) => assert!(t.abrir(&frase).is_none(), "byte {i}"),
            Estado::Estragado => assert_eq!(i, 0),
            Estado::Novo => panic!("recriaria por cima dos dados"),
        }
    }
    // Tranca apagada, mas há gavetas.
    let mut x = Memoria::default();
    x.gravar(GAVETAS, &[7; SETOR]).unwrap();
    assert!(matches!(tranca::olhar(&mut x), Ok(Estado::Estragado)));
    // Menos voltas do que o mínimo facilitaria adivinhar; voltas demais travariam o sistema.
    for voltas in [1u32, 199_999, u32::MAX] {
        let mut x = m.clone();
        for c in [a, b] {
            x.setores.get_mut(&c).unwrap()[20..24].copy_from_slice(&voltas.to_le_bytes());
        }
        assert!(fechada(&mut x).abrir(&frase).is_none());
    }
}

#[test]
fn so_reconhece_o_nosso_pendrive() {
    let mut m = Memoria::default();
    assert_eq!(e_nosso(&mut m), Ok(false));
    let mut s = [0; SETOR];
    escrever_tabela(&mut s);
    m.gravar(0, &s).unwrap();
    assert_eq!(e_nosso(&mut m), Ok(false));
    m.gravar(DADOS.inicio, &tranca::ficha()).unwrap();
    assert_eq!(e_nosso(&mut m), Ok(true));
    // Alguém refez as partes do pendrive: as posições antigas não valem mais.
    s[454] ^= 1;
    m.gravar(0, &s).unwrap();
    assert_eq!(e_nosso(&mut m), Ok(false));
}

const M: Medidas = EXPORTADOS;

fn formatado() -> Memoria {
    let mut m = Memoria::default();
    m.gravar(0, &M.abertura()).unwrap();
    let mut s = [0; SETOR];
    s[..4].copy_from_slice(&[0xF8, 0xFF, 0xFF, 0xFF]);
    for copia in 0..2 {
        m.gravar(M.da_tabela() + copia * M.tabela as u32, &s).unwrap();
    }
    m
}

fn exportar(m: &mut Memoria, dados: &[u8]) -> Result<[u8; 11], Falha> {
    let mut n = Novo::criar(m, b"TEXTO", b"PDF", dados.len())?;
    dados.chunks(700).for_each(|d| n.por(d));
    n.terminar()
}

/// Lê a pasta por um caminho próprio, sem usar o código que escreve.
fn pasta(m: &mut Memoria) -> Vec<(String, Vec<u8>)> {
    let setor = |m: &mut Memoria, n: u32| {
        let mut s = [0; SETOR];
        m.ler(n, &mut s).unwrap();
        s
    };
    let tabela: Vec<u8> = (1..129).flat_map(|n| setor(m, n)).collect();
    assert_eq!(tabela, (129..257).flat_map(|n| setor(m, n)).collect::<Vec<u8>>(), "cópias diferentes");
    let raiz: Vec<u8> = (257..289).flat_map(|n| setor(m, n)).collect();
    let mut usados = std::collections::HashSet::new();
    raiz.chunks(32)
        .take_while(|f| f[0] != 0)
        .filter(|f| f[0] != 0xE5)
        .map(|f| {
            let (mut b, tamanho) = (u16::from_le_bytes([f[26], f[27]]), u32::from_le_bytes([f[28], f[29], f[30], f[31]]) as usize);
            let mut v = Vec::new();
            while b != ULTIMO {
                assert!(usados.insert(b), "bloco em dois arquivos");
                (0..8).for_each(|i| v.extend(setor(m, 289 + (b as u32 - 2) * 8 + i)));
                b = u16::from_le_bytes([tabela[b as usize * 2], tabela[b as usize * 2 + 1]]);
            }
            assert_eq!(v.len(), tamanho.div_ceil(4096) * 4096);
            v.truncate(tamanho);
            (String::from_utf8(f[..11].to_vec()).unwrap(), v)
        })
        .collect()
}

#[test]
fn arquivos_exportados_ficam_inteiros_e_nao_se_substituem() {
    let mut m = formatado();
    let arquivos: Vec<Vec<u8>> = [1usize, 4096, 4097, 3_000_000].iter().map(|n| (0..*n).map(|i| (i * 7 + n) as u8).collect()).collect();
    for (i, a) in arquivos.iter().enumerate() {
        assert_eq!(&exportar(&mut m, a).unwrap(), format!("TEXTO{}  PDF", i + 1).as_bytes());
    }
    let lidos = pasta(&mut m);
    assert!(lidos.iter().map(|(_, d)| d).eq(&arquivos));
    // Apagado pelo Windows: o lugar serve de novo, mas o número continua.
    let mut raiz = m.setores[&257];
    raiz[32] = 0xE5;
    m.gravar(257, &raiz).unwrap();
    assert_eq!(&exportar(&mut m, b"oi").unwrap(), b"TEXTO5  PDF");
    assert_eq!(pasta(&mut m).len(), 4);
}

#[test]
fn faltar_luz_nao_estraga_os_arquivos_antigos() {
    let mut antes = formatado();
    exportar(&mut antes, &[1; 9000]).unwrap();
    for energia in 0..10 {
        let mut m = Memoria { energia: Some(energia), ..antes.clone() };
        let certo = exportar(&mut m, &[2; 9000]).is_ok();
        m.energia = None;
        let mut f = Vec::new();
        // Só o antigo, ou os dois. As duas cópias da tabela podem divergir no instante da queda.
        if m.setores[&1] == m.setores[&129] {
            f = pasta(&mut m);
            assert_eq!(f[0].1, [1; 9000]);
        }
        assert!(!certo || f.len() == 2);
    }
}

#[test]
fn parte_formatada_de_outro_jeito_ou_cheia_e_recusada() {
    let mut m = formatado();
    let mut s = M.abertura();
    s[13] = 4;
    m.gravar(0, &s).unwrap();
    assert_eq!(exportar(&mut m, b"oi"), Err(Falha::Adulterado));
    let mut m = formatado();
    for n in 1..257 {
        m.gravar(n, &[0xFF; SETOR]).unwrap();
    }
    assert_eq!(exportar(&mut m, b"oi"), Err(Falha::Invalido));
    let mut m = formatado();
    (257..289).for_each(|n| m.gravar(n, &[b'A'; SETOR]).unwrap());
    assert_eq!(exportar(&mut m, b"oi"), Err(Falha::Invalido));
}
