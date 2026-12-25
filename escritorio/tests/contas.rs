//! Contas, fórmulas e planilha.
use escritorio::formula::calcular;
use escritorio::numero::{Erro, Numero};
use escritorio::planilha::*;
use escritorio::saida::Saida;

fn conta(t: &str) -> String {
    match calcular(t, &mut |_| Ok(None)) {
        Ok(n) => n.to_string(),
        Err(e) => format!("{e:?}"),
    }
}

#[test]
fn contas_exatas_em_formato_brasileiro() {
    for (entrada, saida) in [
        ("0,1+0,2", "0,3"),
        ("1.234,5*2", "2.469"),
        ("2+3*4", "14"),
        ("(2+3)*4", "20"),
        ("-2^2", "-4"),
        ("2^-1", "0,5"),
        ("10/4", "2,5"),
        ("1/3", "0,33333333"),
        ("2/3", "0,66666667"),
        ("-2/3", "-0,66666667"),
        ("200*10%", "20"),
        ("7 × 6 ÷ 2", "21"),
        ("1000000*1000000", "1.000.000.000.000"),
        ("0,00000001*0,1", "0"),
        ("1-1,5", "-0,5"),
        ("3>2", "1"),
        ("3<=2", "0"),
    ] {
        assert_eq!(conta(entrada), saida, "{entrada}");
    }
    assert_eq!(conta("1/0"), "Erro(DivisaoPorZero)");
    assert_eq!(conta("10^30"), "Erro(Grande)");
    for ruim in ["", "2+", "2 2", "1.5", "1,", ")", "SOMA(", "(1", "FOO(1)", "é1"] {
        assert_eq!(conta(ruim), "Erro(Formula)", "{ruim}");
    }
    assert_eq!(conta(&"(".repeat(5000)), "Erro(Formula)");
}

#[test]
fn numero_ida_e_volta() {
    let mut n = 1u64;
    for _ in 0..50_000 {
        n = n.wrapping_mul(6_364_136_223_846_793_005).wrapping_add(1);
        let t = format!("{},{:08}", n >> 20, n % 100_000_000);
        if let Some(a) = Numero::ler(&t) {
            assert_eq!(Numero::ler(&a.to_string()), Some(a), "{t}");
        }
    }
}

fn mostrar(p: &Planilha, c: (usize, usize)) -> String {
    match p.valor(c) {
        Valor::Numero(n) => n.to_string(),
        outro => format!("{outro:?}"),
    }
}

#[test]
fn planilha_calcula_em_qualquer_ordem() {
    let mut p = Planilha::nova();
    p.escrever((2, 0), "=soma(A1:B2)");
    p.escrever((3, 0), "=C1*2");
    p.escrever((0, 0), "10");
    p.escrever((1, 0), "=A1+5");
    p.escrever((0, 1), "pavê");
    p.escrever((1, 1), "2,5");
    assert_eq!(mostrar(&p, (2, 0)), "27,5");
    assert_eq!(mostrar(&p, (3, 0)), "55");
    p.escrever((4, 0), "=SE(C1>20;MÉDIA(A1:B1);0)");
    assert_eq!(mostrar(&p, (4, 0)), "12,5");
    p.escrever((5, 0), "=CONTAR(A1:B2)+MÁXIMO(A1;99)+mínimo(A1:B2)");
    assert_eq!(mostrar(&p, (5, 0)), "104,5");
    assert_eq!(p.valor((0, 1)), Valor::Texto);
}

#[test]
fn ciclos_e_erros_nao_travam() {
    let mut p = Planilha::nova();
    p.escrever((0, 0), "=B1");
    p.escrever((1, 0), "=A1+1");
    p.escrever((2, 0), "=C1");
    p.escrever((3, 0), "=1/0");
    p.escrever((4, 0), "=D1+1");
    p.escrever((5, 0), "=Z99");
    assert_eq!(p.valor((0, 0)), Valor::Erro(Erro::Ciclo));
    assert_eq!(p.valor((2, 0)), Valor::Erro(Erro::Ciclo));
    assert_eq!(p.valor((4, 0)), Valor::Erro(Erro::DivisaoPorZero));
    assert_eq!(p.valor((5, 0)), Valor::Erro(Erro::Formula));
    // A pior ordem: cada célula depende da seguinte.
    for l in 0..LINHAS - 1 {
        p.escrever((6, l), &format!("=G{}+1", l + 2));
    }
    p.escrever((6, LINHAS - 1), "1");
    assert_eq!(mostrar(&p, (6, 0)), LINHAS.to_string());
}

#[test]
fn planilha_guarda_e_carrega() {
    let (mut p, mut q) = (Planilha::nova(), Planilha::nova());
    p.escrever((0, 0), "olá; mundo");
    p.escrever((9, LINHAS - 1), "=A1");
    let mut b = [0; 1000];
    let mut s = Saida::nova(&mut b);
    p.guardar(&mut s).unwrap();
    let n = s.len();
    q.escrever((3, 3), "some");
    q.carregar(std::str::from_utf8(&b[..n]).unwrap());
    assert_eq!(q.conteudo((0, 0)), "olá; mundo");
    assert_eq!(q.conteudo((9, LINHAS - 1)), "=A1");
    assert_eq!(q.valor((3, 3)), Valor::Vazio);
    q.carregar("Z1 fora\nA0 zero\nA9999 longe\nlixo\n\nB2 vale");
    assert_eq!(q.conteudo((1, 1)), "vale");
}

#[test]
fn csv_nao_leva_formula_nem_executa_no_excel() {
    let mut p = Planilha::nova();
    p.escrever((0, 0), "@SUM(1)");
    p.escrever((1, 0), "=1000*1,5");
    p.escrever((2, 0), "diz \"oi\"; tchau");
    p.escrever((0, 1), "+cmd|calc");
    let mut b = [0; 1000];
    let mut s = Saida::nova(&mut b);
    p.csv(&mut s).unwrap();
    let n = s.len();
    assert_eq!(
        std::str::from_utf8(&b[..n]).unwrap(),
        "\u{FEFF}\"'@SUM(1)\";1500;\"diz \"\"oi\"\"; tchau\";;;;;;;\r\n\"'+cmd|calc\";;;;;;;;;\r\n"
    );
}
