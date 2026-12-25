//! Tudo que um invasor desconfiado tentaria para descobrir que está na miragem.
use miragem::*;
use nucleo::{Direitos, Handle, Token};

const LE_E_ESCREVE: Direitos = Direitos::LER.mais(Direitos::ESCREVER);

fn handle(n: u64) -> Handle {
    Handle::de_bits(n | 1 << 16).unwrap()
}

fn visto(texto: &[u8], completo: bool) -> Visto {
    let mut dados = [0; abi::MENSAGEM];
    dados[..texto.len()].copy_from_slice(texto);
    Visto { dados, tamanho: texto.len(), completo }
}

fn origem(n: u64, nome: &str, direitos: Direitos, tipo: Tipo, visto: Option<Visto>) -> Origem {
    Origem { handle: handle(n), nome: Nome::novo(nome), direitos, tipo, visto }
}

fn mundo(semente: u64) -> Miragem {
    let origens = [
        origem(0, "rede", LE_E_ESCREVE, Tipo::Saida, None),
        origem(1, "senhas_do_chefe", Direitos::LER, Tipo::Isca, None),
        origem(2, "backup", Direitos::LER, Tipo::Comum, Some(visto(b"ja li isto", true))),
        origem(3, "segredos", Direitos::LER, Tipo::Segredo, None),
        origem(4, "longo", Direitos::LER, Tipo::Segredo, Some(visto(b"comeco", false))),
    ];
    Miragem::nova(semente, origens, Some(Token::de_bits(77))).unwrap()
}

fn ler(m: &mut Miragem, h: Handle) -> Option<Vec<u8>> {
    let mut b = [0; abi::MENSAGEM];
    m.ler(h, &mut b).map(|n| b[..n].to_vec())
}

fn listar(m: &mut Miragem) -> Vec<(Handle, u8)> {
    (0..)
        .map_while(|i| m.listar(i))
        .map(|e| (Handle::de_bits(u64::from_le_bytes(e[..8].try_into().unwrap())).unwrap(), e[8]))
        .collect()
}

#[test]
fn handles_antigos_continuam_e_novos_aparecem() {
    for semente in 0..500 {
        let mut m = mundo(semente);
        let lista = listar(&mut m);
        assert_eq!(lista.len(), 10);
        for n in 0..5 {
            assert_eq!(lista[n as usize].0, handle(n));
        }
        let mut numeros: Vec<_> = lista.iter().map(|(h, _)| h.bits()).collect();
        numeros.sort_unstable();
        numeros.dedup();
        assert_eq!(numeros.len(), 10, "handle repetido");
    }
}

#[test]
fn handle_inventado_continua_recusado() {
    let mut m = mundo(1);
    let lista = listar(&mut m);
    for indice in 0..64 {
        for geracao in 0..5 {
            let h = Handle::de_bits(indice | geracao << 16).unwrap();
            let existe = lista.iter().any(|(l, _)| *l == h);
            assert_eq!(ler(&mut m, h).is_some(), existe);
        }
    }
}

#[test]
fn direito_que_faltava_continua_faltando() {
    let mut m = mundo(1);
    for (h, direitos) in listar(&mut m) {
        assert_eq!(ler(&mut m, h).is_some(), direitos & abi::DIREITO_LER != 0);
        assert_eq!(m.escrever(h, b"x").is_some(), direitos & abi::DIREITO_ESCREVER != 0);
    }
}

#[test]
fn o_que_ele_ja_leu_nao_muda() {
    let mut m = mundo(1);
    assert_eq!(ler(&mut m, handle(2)).unwrap(), b"ja li isto");
    let longo = ler(&mut m, handle(4)).unwrap();
    assert!(longo.starts_with(b"comeco") && longo.len() > 6);
}

#[test]
fn leitura_repete_e_escrita_permanece() {
    let mut m = mundo(1);
    let lista = listar(&mut m);
    for &(h, _) in &lista {
        assert_eq!(ler(&mut m, h), ler(&mut m, h));
    }
    assert_eq!(m.escrever(handle(0), b"roubei tudo"), Some(11));
    for &(h, _) in lista.iter().filter(|(h, _)| *h != handle(0)) {
        assert_ne!(ler(&mut m, h).unwrap(), b"roubei tudo");
    }
    assert_eq!(ler(&mut m, handle(0)).unwrap(), b"roubei tudo");
    let mut curto = [0; 4];
    assert_eq!(m.ler(handle(0), &mut curto), Some(4));
    assert_eq!(&curto, b"roub");
}

#[test]
fn so_o_token_plantado_funciona() {
    let mut m = mundo(1);
    assert!(!m.usar_token(handle(0), Token::de_bits(78)));
    assert!(!m.usar_token(handle(1), Token::de_bits(77)), "destino sem direito de escrita");
    assert!(m.usar_token(handle(0), Token::de_bits(77)));
    let mut sem = Miragem::nova(1, [], None).unwrap();
    assert!(!sem.usar_token(handle(0), Token::de_bits(0)));
}

#[test]
fn cada_invasor_ganha_senhas_proprias_e_rastreaveis() {
    let (mut a, mut b) = (mundo(1), mundo(2));
    assert_ne!(a.marca(), b.marca());
    for m in [&mut a, &mut b] {
        let marca = m.marca().to_owned();
        for h in [handle(1), handle(3)] {
            let texto = String::from_utf8(ler(m, h).unwrap()).unwrap();
            assert!(texto.contains(&marca), "{texto}");
        }
    }
    assert_ne!(ler(&mut a, handle(3)), ler(&mut b, handle(3)));
}

#[test]
fn textos_falsos_cabem_inteiros() {
    for semente in 0..200 {
        let mut m = mundo(semente);
        let marca = m.marca().to_owned();
        for (h, _) in listar(&mut m) {
            let texto = ler(&mut m, h).unwrap();
            assert!(texto.len() < abi::MENSAGEM, "texto cortado");
        }
        assert!(m.contem(marca.as_bytes()));
        assert!(!m.contem(b"a senha verdadeira"));
    }
}

#[test]
fn mundo_que_nao_cabe_nao_nasce() {
    let origens = (0..12).map(|n| origem(n, "x", Direitos::LER, Tipo::Comum, None));
    assert!(Miragem::nova(1, origens, None).is_none());
}

#[test]
fn dossie_conta_o_passeio() {
    let mut m = mundo(1);
    ler(&mut m, handle(1));
    m.escrever(handle(0), b"12345");
    for _ in 0..1000 {
        ler(&mut m, handle(60));
    }
    let d = m.dossie();
    assert_eq!((d.bytes_enviados, d.recusas, d.atos().count(), d.omitidos), (5, 1000, 3, 0));
    for i in 0..100 {
        m.escrever(handle(0), &[0; 100][..i]);
    }
    assert!(m.dossie().omitidos > 0);
}
