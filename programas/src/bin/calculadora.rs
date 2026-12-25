//! Calculadora exata: aqui, 0,1 + 0,2 é 0,3.
#![no_std]
#![no_main]

use escritorio::formula::{calcular, Parada};
use escritorio::saida::Frase;
use programas::desenho::*;
use programas::janela::*;
use programas::*;

const L: i32 = 348;
const A: i32 = 470;
const TECLAS: [[&str; 4]; 5] = [
    ["C", "(", ")", "÷"],
    ["7", "8", "9", "×"],
    ["4", "5", "6", "-"],
    ["1", "2", "3", "+"],
    ["0", ",", "%", "="],
];

fn lugar(linha: usize, coluna: usize) -> Ret {
    Ret(12 + coluna as i32 * 82, 134 + linha as i32 * 66, 76, 58)
}

#[no_mangle]
extern "sysv64" fn efi_main(janela: u64) -> ! {
    let mut janela = Janela::abrir(janela, L, A);
    let mut conta = Frase::<40>::nova();
    let mut anterior = Frase::<48>::de(format_args!("0,1 + 0,2 = 0,3 (pode conferir)"));
    // Depois do resultado, um número começa outra conta.
    let mut terminou = false;
    loop {
        janela.pintar(|q| {
            q.ret(Ret(0, 0, L, A), FUNDO);
            q.ret(Ret(12, 12, L - 24, 108), PAINEL);
            q.contorno(Ret(12, 12, L - 24, 108), LINHA);
            q.recortar(Ret(18, 12, L - 36, 108));
            q.texto(&COMUM, L - 24 - COMUM.medir(anterior.texto()), 24, anterior.texto(), SUAVE);
            let texto = if conta.texto().is_empty() { "0" } else { conta.texto() };
            let fonte = if GRANDE.medir(texto) < L - 48 { &GRANDE } else { &COMUM };
            q.texto(fonte, L - 24 - fonte.medir(texto), 70, texto, TEXTO);
            q.recortar(Ret(0, 0, L, A));
            for (l, linha) in TECLAS.iter().enumerate() {
                for (c, nome) in linha.iter().enumerate() {
                    q.botao(lugar(l, c), nome, c == 3);
                }
            }
        });
        let tecla = match esperar(None) {
            Evento::Fechar => sair(saida::CERTO),
            Evento::Clique(x, y) => {
                let achada = (0..5).flat_map(|l| (0..4).map(move |c| (l, c))).find(|(l, c)| lugar(*l, *c).contem(x, y));
                achada.and_then(|(l, c)| TECLAS[l][c].chars().next())
            }
            Evento::Tecla { codigo: tecla::ENTER, .. } => Some('='),
            Evento::Tecla { codigo: tecla::ESC | tecla::DELETE, .. } => Some('C'),
            Evento::Tecla { codigo: tecla::APAGAR, .. } => {
                conta.apagar();
                None
            }
            Evento::Tecla { codigo, ctrl: false, .. } => char::from_u32(codigo).map(|c| match c {
                '*' | 'x' | 'X' => '×',
                '/' => '÷',
                '.' => ',',
                outra => outra,
            }),
            _ => None,
        };
        match tecla {
            Some('C' | 'c') => conta.limpar(),
            Some('=') if !conta.texto().is_empty() => match calcular(conta.texto(), &mut |_| Ok(None)) {
                Ok(n) => {
                    anterior = Frase::de(format_args!("{} =", conta.texto()));
                    // Sem o ponto de milhar, o resultado ocupa menos e pode ser continuado.
                    let texto = Frase::<48>::de(format_args!("{n}"));
                    conta.limpar();
                    texto.texto().chars().filter(|c| *c != '.').all(|c| conta.letra(c));
                    terminou = true;
                }
                Err(e) => {
                    let motivo = match e {
                        Parada::Erro(e) => e.texto(),
                        Parada::Espera => "?",
                    };
                    anterior = Frase::de(format_args!("Assim não dá: {motivo}"));
                }
            },
            Some(c) if c.is_ascii_digit() || "+-×÷()%,^".contains(c) => {
                if terminou && (c.is_ascii_digit() || c == '(') {
                    conta.limpar();
                }
                terminou = false;
                conta.letra(c);
            }
            _ => {}
        }
    }
}
