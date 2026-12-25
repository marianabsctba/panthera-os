//! Um ladrão com o disco na mão, e uma tomada que falha na pior hora.
use std::{cell::RefCell, rc::Rc};

use gaveta::*;
use nucleo::Entropia;

#[derive(Clone)]
struct Memoria {
    setores: Rc<RefCell<Vec<[u8; SETOR]>>>,
    /// Quantas gravações ainda funcionam antes de "faltar luz".
    energia: Rc<RefCell<usize>>,
}

impl Memoria {
    fn nova() -> Self {
        // Como o disco real: zerado, menos a área das gravações, que nasce com ruído.
        let mut setores = vec![[0; SETOR]; SETORES as usize];
        setores[SETORES_DAS_GAVETAS as usize..].fill([0xA5; SETOR]);
        Self { setores: Rc::new(RefCell::new(setores)), energia: Rc::new(RefCell::new(usize::MAX)) }
    }
}

impl Disco for Memoria {
    fn ler(&mut self, s: u32, d: &mut [u8; SETOR]) -> Result<(), Falha> {
        *d = *self.setores.borrow().get(s as usize).ok_or(Falha::Disco)?;
        Ok(())
    }
    fn gravar(&mut self, s: u32, d: &[u8; SETOR]) -> Result<(), Falha> {
        let mut energia = self.energia.borrow_mut();
        *energia = energia.checked_sub(1).ok_or(Falha::Disco)?;
        *self.setores.borrow_mut().get_mut(s as usize).ok_or(Falha::Disco)? = *d;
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
struct Seca;
impl Entropia for Seca {
    fn sortear(&mut self) -> Option<u128> {
        None
    }
}

const CHAVE: [u8; 32] = [7; 32];

fn abrir(m: &Memoria) -> Result<Gavetas<Memoria>, Falha> {
    Gavetas::abrir(m.clone(), &CHAVE, &mut Sorte(3))
}

fn ler(g: &mut Gavetas<Memoria>, n: usize) -> Result<Vec<u8>, Falha> {
    let mut b = [0; CAPACIDADE];
    g.ler(n, &mut b).map(|t| b[..t].to_vec())
}

#[test]
fn guarda_depois_de_desligar() {
    let m = Memoria::nova();
    let mut g = abrir(&m).unwrap();
    assert_eq!(ler(&mut g, 5).unwrap(), b"");
    let cheio = vec![9; CAPACIDADE];
    for texto in [&b"um"[..], b"dois", &cheio, b"tres"] {
        g.gravar(5, texto, &mut Sorte(9)).unwrap();
        assert_eq!(ler(&mut abrir(&m).unwrap(), 5).unwrap(), texto);
    }
    assert_eq!(ler(&mut g, 6).unwrap(), b"");
    assert_eq!(g.gravar(5, &vec![0; CAPACIDADE + 1], &mut Sorte(1)), Err(Falha::Invalido));
    assert_eq!(ler(&mut g, GAVETAS), Err(Falha::Invalido));
}

#[test]
fn ladrao_nao_le_nem_descobre_o_tamanho() {
    let m = Memoria::nova();
    let mut g = abrir(&m).unwrap();
    let antes = m.setores.borrow().iter().filter(|s| s.iter().any(|b| *b != 0)).count();
    g.gravar(0, b"segredo do pave segredo do pave", &mut Sorte(5)).unwrap();
    let disco: Vec<u8> = m.setores.borrow().iter().flatten().copied().collect();
    assert!(!disco.windows(7).any(|j| j == b"segredo" || j == b"PANTHER"));
    let depois = m.setores.borrow().iter().filter(|s| s.iter().any(|b| *b != 0)).count();
    assert_eq!((antes, depois), (SETORES as usize, SETORES as usize));
    let outra = Gavetas::abrir(m, &[8; 32], &mut Sorte(3)).err();
    assert_eq!(outra, Some(Falha::ChaveErrada));
}

#[test]
fn qualquer_alteracao_e_percebida() {
    let m = Memoria::nova();
    abrir(&m).unwrap().gravar(0, b"original", &mut Sorte(5)).unwrap();
    // A gravação foi para a cópia 0 (setores 1 a 33); a cópia 1 guarda a versão anterior, vazia.
    for (setor, byte) in [(1, 0), (1, 30), (2, 0), (2, 15), (33, 511)] {
        m.setores.borrow_mut()[setor][byte] ^= 1;
        assert_eq!(ler(&mut abrir(&m).unwrap(), 0).unwrap(), b"");
        m.setores.borrow_mut()[setor][byte] ^= 1;
    }
    assert_eq!(ler(&mut abrir(&m).unwrap(), 0).unwrap(), b"original");
    for setor in 1..67 {
        m.setores.borrow_mut()[setor].fill(0);
    }
    let mut g = abrir(&m).unwrap();
    assert_eq!(ler(&mut g, 0), Err(Falha::Adulterado));
    assert_eq!(g.gravar(0, b"x", &mut Sorte(1)), Err(Falha::Adulterado));
}

#[test]
fn trocar_gavetas_de_lugar_nao_engana() {
    let m = Memoria::nova();
    let mut g = abrir(&m).unwrap();
    g.gravar(0, b"saldo: 10", &mut Sorte(5)).unwrap();
    g.gravar(1, b"saldo: 99", &mut Sorte(6)).unwrap();
    let mut s = m.setores.borrow_mut();
    for i in 0..66 {
        s.swap(1 + i, 67 + i);
    }
    drop(s);
    assert_eq!(ler(&mut g, 0), Err(Falha::Adulterado));
}

#[test]
fn faltar_luz_em_qualquer_momento_preserva_uma_versao_inteira() {
    for energia in 0..=33 {
        let m = Memoria::nova();
        let mut g = abrir(&m).unwrap();
        g.gravar(2, b"versao boa", &mut Sorte(5)).unwrap();
        *m.energia.borrow_mut() = energia;
        let gravou = g.gravar(2, b"versao nova", &mut Sorte(6)).is_ok();
        *m.energia.borrow_mut() = usize::MAX;
        let esperado: &[u8] = if gravou { b"versao nova" } else { b"versao boa" };
        assert_eq!(ler(&mut abrir(&m).unwrap(), 2).unwrap(), esperado, "energia {energia}");
    }
}

#[test]
fn restaurar_desfaz_a_ultima_troca_mesmo_se_faltar_luz() {
    let mut s = Sorte(9);
    for energia in 0.. {
        let m = Memoria::nova();
        let mut g = abrir(&m).unwrap();
        g.gravar(5, b"documento", &mut s).unwrap();
        g.gravar(5, b"sequestrado", &mut s).unwrap();
        *m.energia.borrow_mut() = energia;
        let terminou = g.restaurar(5, &mut s).is_ok();
        *m.energia.borrow_mut() = usize::MAX;
        let depois = ler(&mut abrir(&m).unwrap(), 5).unwrap();
        // Antes da primeira gravação, nada mudou. Dali em diante, só pode sobrar o documento.
        let esperado: &[u8] = if energia == 0 { b"sequestrado" } else { b"documento" };
        assert_eq!(depois, esperado, "energia {energia}");
        if terminou {
            assert!(energia > 1);
            return;
        }
    }
}

#[test]
fn faltar_luz_ao_preparar_recomeca() {
    let m = Memoria::nova();
    *m.energia.borrow_mut() = 100;
    assert_eq!(abrir(&m).err(), Some(Falha::Disco));
    *m.energia.borrow_mut() = usize::MAX;
    assert_eq!(ler(&mut abrir(&m).unwrap(), GAVETAS - 1).unwrap(), b"");
}

#[test]
fn sem_aleatoriedade_nao_cifra() {
    let m = Memoria::nova();
    assert_eq!(Gavetas::abrir(m.clone(), &CHAVE, &mut Seca).err(), Some(Falha::SemEntropia));
    let mut g = abrir(&m).unwrap();
    assert_eq!(g.gravar(0, b"x", &mut Seca), Err(Falha::SemEntropia));
}

// Gravações de voz.

use gaveta::som::*;

fn voz(n: usize, semente: u8) -> Vec<u8> {
    (0..n).map(|i| (i / 7) as u8 ^ semente).collect()
}

fn gravar_som(g: &mut Gavetas<Memoria>, n: usize, dados: &[u8], sorte: u128) {
    let mut s = g.novo_som(n, &mut Sorte(sorte)).unwrap();
    dados.chunks(BLOCO).for_each(|d| g.juntar_som(&mut s, d, &mut Sorte(sorte + 1)).unwrap());
}

fn ler_som(g: &mut Gavetas<Memoria>, n: usize) -> Result<Vec<u8>, Falha> {
    let Some(s) = g.abrir_som(n)? else { return Ok(vec![]) };
    let (mut tudo, mut b) = (vec![], [0; BLOCO]);
    for i in 0.. {
        let t = g.ler_som(&s, i, &mut b)?;
        if t == 0 {
            break;
        }
        tudo.extend(&b[..t]);
    }
    Ok(tudo)
}

#[test]
fn voz_volta_igual_e_nao_aparece_no_disco() {
    let m = Memoria::nova();
    let mut g = abrir(&m).unwrap();
    g.gravar(0, b"uma folha", &mut Sorte(1)).unwrap();
    let (a, b) = (voz(2 * BLOCO + 100, 1), voz(MAIOR_SOM, 9));
    gravar_som(&mut g, 0, &a, 50);
    gravar_som(&mut g, SONS - 1, &b, 60);
    drop(g);
    let mut g = abrir(&m).unwrap();
    assert_eq!(ler_som(&mut g, 0).unwrap(), a);
    assert_eq!(ler_som(&mut g, SONS - 1).unwrap(), b);
    assert_eq!(ler_som(&mut g, 1).unwrap(), b"");
    assert_eq!(ler(&mut g, 0).unwrap(), b"uma folha");
    let setores = m.setores.borrow();
    assert!(!setores.iter().any(|s| a.windows(16).step_by(97).any(|v| s.windows(16).any(|w| w == v))));
}

#[test]
fn voz_nao_e_regravada_nem_passa_do_limite() {
    let m = Memoria::nova();
    let mut g = abrir(&m).unwrap();
    gravar_som(&mut g, 2, &voz(BLOCO, 1), 50);
    assert_eq!(g.novo_som(2, &mut Sorte(1)).err(), Some(Falha::Invalido));
    assert_eq!(g.novo_som(SONS, &mut Sorte(1)).err(), Some(Falha::Invalido));
    assert_eq!(g.novo_som(3, &mut Seca).err(), Some(Falha::SemEntropia));
    let mut s = g.novo_som(3, &mut Sorte(1)).unwrap();
    assert_eq!(g.juntar_som(&mut s, &[], &mut Sorte(1)), Err(Falha::Invalido));
    assert_eq!(g.juntar_som(&mut s, &[1; BLOCO + 1], &mut Sorte(1)), Err(Falha::Invalido));
    // Depois de um bloco incompleto, repetir a posição reusaria o nonce.
    g.juntar_som(&mut s, &[1; 10], &mut Sorte(1)).unwrap();
    assert_eq!(g.juntar_som(&mut s, &[1; 10], &mut Sorte(1)), Err(Falha::Invalido));
}

#[test]
fn voz_mexida_ou_trocada_de_lugar_e_percebida() {
    let m = Memoria::nova();
    let mut g = abrir(&m).unwrap();
    gravar_som(&mut g, 0, &voz(3 * BLOCO, 1), 50);
    let inicio = SETORES as usize - SONS * MAIOR_SOM / BLOCO * 32;
    m.setores.borrow_mut()[inicio + 40][3] ^= 1;
    assert_eq!(ler_som(&mut g, 0), Err(Falha::Adulterado));
    m.setores.borrow_mut()[inicio + 40][3] ^= 1;
    assert!(ler_som(&mut g, 0).is_ok());
    // Trocar dois blocos de ordem mudaria o que foi dito.
    (0..32).for_each(|i| m.setores.borrow_mut().swap(inicio + i, inicio + 32 + i));
    assert_eq!(ler_som(&mut g, 0), Err(Falha::Adulterado));
}

#[test]
fn voz_apagada_nao_volta_nem_com_uma_copia_do_resto() {
    let m = Memoria::nova();
    let mut g = abrir(&m).unwrap();
    gravar_som(&mut g, 0, &voz(3 * BLOCO, 1), 50);
    g.apagar_som(0, &mut Sorte(9)).unwrap();
    assert_eq!(ler_som(&mut g, 0).unwrap(), b"");
    // Nem a cópia de segurança da gaveta guarda a chave.
    g.restaurar(GAVETA_DOS_SONS, &mut Sorte(10)).unwrap();
    assert_eq!(ler_som(&mut g, 0).unwrap(), b"");
    // Uma ficha estragada não prende o lugar para sempre.
    for copia in 0..2 {
        m.setores.borrow_mut()[1 + (GAVETA_DOS_SONS * 2 + copia) * 33][0] ^= 1;
    }
    assert_eq!(ler_som(&mut g, 0), Err(Falha::Adulterado));
    g.apagar_som(0, &mut Sorte(11)).unwrap();
    gravar_som(&mut g, 0, b"de novo", 70);
    assert_eq!(ler_som(&mut g, 0).unwrap(), b"de novo");
}

#[test]
fn faltar_luz_gravando_guarda_o_que_ja_foi_dito() {
    let dados = voz(3 * BLOCO, 1);
    for energia in (0..210).step_by(7) {
        let m = Memoria::nova();
        let mut g = abrir(&m).unwrap();
        *m.energia.borrow_mut() = energia;
        let mut s = g.novo_som(0, &mut Sorte(5)).unwrap();
        let feitos = dados.chunks(BLOCO).take_while(|d| g.juntar_som(&mut s, d, &mut Sorte(6)).is_ok()).count();
        *m.energia.borrow_mut() = usize::MAX;
        let lido = ler_som(&mut abrir(&m).unwrap(), 0).unwrap();
        assert!(lido.len() >= feitos * BLOCO && dados.starts_with(&lido), "{energia}");
    }
}
