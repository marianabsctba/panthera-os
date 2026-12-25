//! Cada teste é um ataque que precisa fracassar.
use nucleo::*;

type M = Monitor<8, 16, 64, 8>;

const APP: Processo = Processo(1);
const INVASOR: Processo = Processo(2);
const SEGREDOS: Objeto = Objeto(1);
const REDE: Objeto = Objeto(2);
const BANCO: Objeto = Objeto(3);
const ISCA: Objeto = Objeto(4);
const CONFIG: Objeto = Objeto(5);
const SIGILO: u64 = 1;
const DA_REDE: u64 = 1;
const TUDO: Direitos = Direitos::LER.mais(Direitos::ESCREVER).mais(Direitos::DELEGAR);

/// Gerador previsível, só para testes.
struct Falsa(u64);
impl Falsa {
    fn proximo(&mut self) -> u64 {
        self.0 = self.0.wrapping_add(0x9E37_79B9_7F4A_7C15);
        let mut z = self.0;
        z = (z ^ (z >> 30)).wrapping_mul(0xBF58_476D_1CE4_E5B9);
        z = (z ^ (z >> 27)).wrapping_mul(0x94D0_49BB_1331_11EB);
        z ^ (z >> 31)
    }
}
impl Entropia for Falsa {
    fn sortear(&mut self) -> Option<u128> {
        Some((self.proximo() as u128) << 64 | self.proximo() as u128)
    }
}
struct Quebrada(Option<u128>);
impl Entropia for Quebrada {
    fn sortear(&mut self) -> Option<u128> {
        self.0
    }
}

fn sistema() -> M {
    let mut m = M::novo();
    m.criar_processo(APP).unwrap();
    m.criar_processo(INVASOR).unwrap();
    m.criar_objeto(SEGREDOS, Rotulo::novo(SIGILO, 0), false).unwrap();
    m.criar_objeto(REDE, Rotulo::novo(0, DA_REDE), false).unwrap();
    m.criar_objeto(BANCO, Rotulo::novo(0, DA_REDE), false).unwrap();
    m.criar_objeto(ISCA, Rotulo::LIMPO, true).unwrap();
    m.criar_objeto(CONFIG, Rotulo::LIMPO, false).unwrap();
    m
}

#[test]
fn handle_roubado_nao_serve_a_outro_processo() {
    let mut m = sistema();
    let h = m.conceder(APP, SEGREDOS, TUDO).unwrap();
    assert_eq!(m.ler(INVASOR, h), Err(Erro::HandleInvalido));
    assert_eq!(m.revogar(INVASOR, h), Err(Erro::HandleInvalido));
    assert!(m.ler(APP, h).is_ok());
}

#[test]
fn handle_adulterado_nao_serve() {
    let mut m = sistema();
    let h = m.conceder(APP, SEGREDOS, TUDO).unwrap();
    assert_eq!(Handle::de_bits(h.bits()), Some(h));
    assert_eq!(Handle::de_bits(h.bits() | 1 << 48), None);
    for outro in [h.bits() ^ 1, h.bits() ^ 1 << 16, 0, u64::MAX >> 16] {
        let falso = Handle::de_bits(outro).unwrap();
        assert_eq!(m.ler(APP, falso), Err(Erro::HandleInvalido));
    }
}

#[test]
fn delegacao_nao_amplia_direitos() {
    let mut m = sistema();
    let h = m.conceder(APP, CONFIG, Direitos::LER.mais(Direitos::DELEGAR)).unwrap();
    assert_eq!(m.delegar(APP, h, INVASOR, Direitos::ESCREVER), Err(Erro::SemDireito));
    let Acesso::Real(filho) = m.delegar(APP, h, INVASOR, Direitos::LER).unwrap() else { panic!() };
    assert_eq!(m.escrever(INVASOR, filho), Err(Erro::SemDireito));
    assert_eq!(m.delegar(INVASOR, filho, APP, Direitos::LER), Err(Erro::SemDireito));
}

#[test]
fn revogacao_alcanca_netos_e_handle_antigo_nao_ressuscita() {
    let mut m = sistema();
    let neto = Processo(3);
    m.criar_processo(neto).unwrap();
    let h = m.conceder(APP, CONFIG, TUDO).unwrap();
    let Acesso::Real(f) = m.delegar(APP, h, INVASOR, TUDO).unwrap() else { panic!() };
    let Acesso::Real(n) = m.delegar(INVASOR, f, neto, TUDO).unwrap() else { panic!() };
    m.revogar(APP, h).unwrap();
    assert_eq!(m.ler(INVASOR, f), Err(Erro::HandleInvalido));
    assert_eq!(m.ler(neto, n), Err(Erro::HandleInvalido));
    m.conceder(APP, CONFIG, TUDO).unwrap();
    assert_eq!(m.ler(APP, h), Err(Erro::HandleInvalido));
}

#[test]
fn quem_leu_segredo_nao_fala_com_a_rede() {
    let mut m = sistema();
    let s = m.conceder(APP, SEGREDOS, TUDO).unwrap();
    let r = m.conceder(APP, REDE, TUDO).unwrap();
    assert!(m.escrever(APP, r).is_ok());
    m.ler(APP, s).unwrap();
    assert_eq!(m.escrever(APP, r), Err(Erro::FluxoProibido));
}

#[test]
fn segredo_nao_sai_por_cumplice() {
    let mut m = sistema();
    let s = m.conceder(APP, SEGREDOS, TUDO).unwrap();
    let c = m.conceder(APP, CONFIG, TUDO).unwrap();
    m.ler(APP, s).unwrap();
    assert_eq!(m.escrever(APP, c), Err(Erro::FluxoProibido));
    assert_eq!(m.delegar(APP, c, INVASOR, Direitos::LER), Err(Erro::FluxoProibido));
}

#[test]
fn dado_da_rede_nao_altera_configuracao_confiavel() {
    let mut m = sistema();
    let r = m.conceder(APP, REDE, TUDO).unwrap();
    let c = m.conceder(APP, CONFIG, TUDO).unwrap();
    m.ler(APP, r).unwrap();
    assert_eq!(m.escrever(APP, c), Err(Erro::FluxoProibido));
}

#[test]
fn token_entrega_so_ao_destino_e_uma_vez() {
    let mut m = sistema();
    let b = m.conceder(APP, BANCO, TUDO).unwrap();
    let r = m.conceder(APP, REDE, TUDO).unwrap();
    let t = m.tokenizar(b"senha", APP, BANCO, 1, 100, &mut Falsa(1)).unwrap();
    let nunca = |_: &[u8]| panic!("o segredo vazou");
    assert_eq!(m.usar_token(APP, r, t, 0, nunca), Err(Erro::TokenInvalido));
    let mut recebido = Vec::new();
    m.usar_token(APP, b, t, 0, |s| recebido.extend_from_slice(s)).unwrap();
    assert_eq!(recebido, b"senha");
    assert_eq!(m.usar_token(APP, b, t, 0, nunca), Err(Erro::TokenInvalido));
}

#[test]
fn token_roubado_ou_vencido_nao_serve() {
    let mut m = sistema();
    let b = m.conceder(APP, BANCO, TUDO).unwrap();
    let bi = m.conceder(INVASOR, BANCO, TUDO).unwrap();
    let t = m.tokenizar(b"senha", APP, BANCO, 5, 100, &mut Falsa(1)).unwrap();
    let nunca = |_: &[u8]| panic!("o segredo vazou");
    assert_eq!(m.usar_token(INVASOR, bi, t, 0, nunca), Err(Erro::TokenInvalido));
    assert_eq!(m.usar_token(APP, b, t, 100, nunca), Err(Erro::TokenInvalido));
}

#[test]
fn entropia_ruim_falha_fechada() {
    let mut m = sistema();
    for bits in [None, Some(0)] {
        let r = m.tokenizar(b"x", APP, BANCO, 1, 9, &mut Quebrada(bits));
        assert!(matches!(r, Err(Erro::SemEntropia)));
    }
    let mut repetida = Quebrada(Some(7));
    assert!(m.tokenizar(b"x", APP, BANCO, 1, 9, &mut repetida).is_ok());
    let r = m.tokenizar(b"y", APP, BANCO, 1, 9, &mut repetida);
    assert!(matches!(r, Err(Erro::SemEntropia)));
}

#[test]
fn tocar_na_isca_tira_todo_poder_real() {
    let mut m = sistema();
    let s = m.conceder(INVASOR, SEGREDOS, TUDO).unwrap();
    let c = m.conceder(INVASOR, CONFIG, TUDO).unwrap();
    let b = m.conceder(INVASOR, BANCO, TUDO).unwrap();
    let i = m.conceder(INVASOR, ISCA, TUDO).unwrap();
    let Acesso::Real(repassada) = m.delegar(INVASOR, c, APP, Direitos::LER).unwrap() else { panic!() };
    let t = m.tokenizar(b"senha", INVASOR, BANCO, 9, 100, &mut Falsa(1)).unwrap();

    assert_eq!(m.ler(INVASOR, i), Ok(Acesso::Falso));
    assert!(m.na_miragem(INVASOR));
    assert_eq!(m.ler(INVASOR, s), Ok(Acesso::Falso));
    assert_eq!(m.escrever(INVASOR, b), Ok(Acesso::Falso));
    let nunca = |_: &[u8]| panic!("o segredo vazou");
    assert_eq!(m.usar_token(INVASOR, b, t, 0, nunca), Ok(Acesso::Falso));
    assert_eq!(m.ler(APP, repassada), Err(Erro::HandleInvalido));
    assert!(m.conceder(INVASOR, SEGREDOS, TUDO).is_err());
    assert!(m.eventos().any(|e| e == Evento::Miragem(INVASOR, Motivo::ObjetoIsca(ISCA))));
}

#[test]
fn processo_so_lista_o_que_e_seu() {
    let mut m = sistema();
    let h = m.conceder(APP, CONFIG, Direitos::LER).unwrap();
    let i = m.conceder(INVASOR, ISCA, Direitos::LER).unwrap();
    assert!(m.capacidades(APP).eq([(h, CONFIG, Direitos::LER)]));
    m.ler(INVASOR, i).unwrap();
    assert_eq!(m.capacidades(INVASOR).count(), 0);
}

#[test]
fn token_isca_denuncia_quem_usar() {
    let mut m = sistema();
    let b = m.conceder(INVASOR, BANCO, TUDO).unwrap();
    let t = m.plantar_token(&mut Falsa(3)).unwrap();
    let nunca = |_: &[u8]| panic!("o segredo vazou");
    assert_eq!(m.usar_token(INVASOR, b, t, 0, nunca), Ok(Acesso::Falso));
    assert!(m.na_miragem(INVASOR));
    assert!(!m.na_miragem(APP));
}

#[test]
fn bug_comum_nao_vira_miragem() {
    let mut m = sistema();
    let h = m.conceder(APP, CONFIG, Direitos::LER).unwrap();
    assert!(m.escrever(APP, h).is_err());
    assert!(!m.na_miragem(APP));
}

#[test]
fn processo_encerrado_nao_deixa_poder_para_o_proximo() {
    let mut m = sistema();
    let h = m.conceder(APP, SEGREDOS, TUDO).unwrap();
    m.encerrar_processo(APP);
    m.criar_processo(APP).unwrap();
    assert_eq!(m.ler(APP, h), Err(Erro::HandleInvalido));
}

/// Milhares de operações ao acaso, comparadas com um modelo que rastreia para
/// onde os segredos realmente foram: nenhum pode chegar à rede.
#[test]
fn operacoes_ao_acaso_nunca_vazam_segredo() {
    let mut leituras_do_segredo = 0u32;
    let mut escritas_na_rede = 0u32;
    for semente in 0..300 {
        let mut g = Falsa(semente);
        let mut m = sistema();
        let secreto = Objeto(6);
        m.criar_objeto(secreto, Rotulo::novo(SIGILO, DA_REDE), false).unwrap();
        let mut handles = Vec::new();
        for p in [APP, INVASOR] {
            for o in [SEGREDOS, REDE, CONFIG, secreto] {
                handles.push(m.conceder(p, o, TUDO).unwrap());
            }
        }
        let mut sabe = [false; 3];
        let mut contem = [false; 7];
        contem[SEGREDOS.0 as usize] = true;
        for _ in 0..200 {
            let p = if g.proximo().is_multiple_of(2) { APP } else { INVASOR };
            let h = handles[g.proximo() as usize % handles.len()];
            match g.proximo() % 3 {
                0 => {
                    if let Ok(Acesso::Real(o)) = m.ler(p, h) {
                        leituras_do_segredo += (o == SEGREDOS) as u32;
                        sabe[p.0 as usize] |= contem[o.0 as usize];
                    }
                }
                1 => {
                    if let Ok(Acesso::Real(o)) = m.escrever(p, h) {
                        escritas_na_rede += (o == REDE) as u32;
                        contem[o.0 as usize] |= sabe[p.0 as usize];
                    }
                }
                _ => {
                    let para = if g.proximo().is_multiple_of(2) { APP } else { INVASOR };
                    if let Ok(Acesso::Real(n)) = m.delegar(p, h, para, TUDO) {
                        sabe[para.0 as usize] |= sabe[p.0 as usize];
                        handles.push(n);
                    }
                }
            }
            assert!(!contem[REDE.0 as usize], "segredo na rede, semente {semente}");
            assert!(!contem[CONFIG.0 as usize], "segredo na config, semente {semente}");
        }
    }
    // Garante que o teste exercitou os dois lados.
    assert!(leituras_do_segredo > 100 && escritas_na_rede > 100);
}
