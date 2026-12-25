//! Ataques executados pelo próprio kernel a cada boot, contra o núcleo real.
use nucleo::{Acesso, Direitos, Erro, Monitor, Objeto, Processo, Rotulo};

use crate::cpu::EntropiaCpu;

const APP: Processo = Processo(1);
const INVASOR: Processo = Processo(2);
const SEGREDO: Objeto = Objeto(1);
const REDE: Objeto = Objeto(2);
const ISCA: Objeto = Objeto(3);

type Resultado = Result<bool, Erro>;

/// Executa cada ataque em um sistema novo e devolve o que mostrar. Erro inesperado é falha.
pub fn executar() -> [(&'static str, bool); 5] {
    [
        (
            acesso_roubado(),
            "Acesso roubado: não serve nem de peso de papel",
            "Acesso roubado foi aceito",
        ),
        (
            vazamento(),
            "Segredo lido: não sai pela rede nem com atestado",
            "Segredo lido conseguiu sair pela rede",
        ),
        (
            token(),
            "Token: entregou em mãos, não deixou no vizinho",
            "Token não foi entregue como deveria",
        ),
        (
            token_roubado(),
            "Token roubado: vale menos que nota de 3 reais",
            "Token roubado não foi barrado como deveria",
        ),
        (
            miragem(),
            "Isca mordida: invasor na miragem, se achando",
            "Invasor tocou na isca e não caiu na miragem",
        ),
    ]
    .map(|(r, passou, falhou)| if r == Ok(true) { (passou, true) } else { (falhou, false) })
}

type Sistema = Monitor<4, 4, 8, 4>;

fn sistema() -> Result<Sistema, Erro> {
    let mut m = Sistema::novo();
    m.criar_processo(APP)?;
    m.criar_processo(INVASOR)?;
    m.criar_objeto(SEGREDO, Rotulo::novo(1, 0), false)?;
    m.criar_objeto(REDE, Rotulo::LIMPO, false)?;
    m.criar_objeto(ISCA, Rotulo::LIMPO, true)?;
    Ok(m)
}

fn acesso_roubado() -> Resultado {
    let mut m = sistema()?;
    let h = m.conceder(APP, SEGREDO, Direitos::LER)?;
    Ok(m.ler(INVASOR, h) == Err(Erro::HandleInvalido) && m.ler(APP, h) == Ok(Acesso::Real(SEGREDO)))
}

fn vazamento() -> Resultado {
    let mut m = sistema()?;
    let segredo = m.conceder(APP, SEGREDO, Direitos::LER)?;
    let rede = m.conceder(APP, REDE, Direitos::ESCREVER)?;
    let antes = m.escrever(APP, rede) == Ok(Acesso::Real(REDE));
    m.ler(APP, segredo)?;
    Ok(antes && m.escrever(APP, rede) == Err(Erro::FluxoProibido))
}

fn token() -> Resultado {
    let mut m = sistema()?;
    let rede = m.conceder(APP, REDE, Direitos::ESCREVER)?;
    let t = m.tokenizar(b"credencial", APP, REDE, 1, 10, &mut EntropiaCpu::nova())?;
    let mut entregue = false;
    m.usar_token(APP, rede, t, 0, |s| entregue = s == b"credencial")?;
    Ok(entregue && m.usar_token(APP, rede, t, 0, |_| ()) == Err(Erro::TokenInvalido))
}

fn token_roubado() -> Resultado {
    let mut m = sistema()?;
    let rede = m.conceder(INVASOR, REDE, Direitos::ESCREVER)?;
    let t = m.tokenizar(b"credencial", APP, REDE, 1, 10, &mut EntropiaCpu::nova())?;
    let mut vazou = false;
    let r = m.usar_token(INVASOR, rede, t, 0, |_| vazou = true);
    Ok(!vazou && r == Err(Erro::TokenInvalido))
}

fn miragem() -> Resultado {
    let mut m = sistema()?;
    let segredo = m.conceder(INVASOR, SEGREDO, Direitos::LER)?;
    let isca = m.conceder(INVASOR, ISCA, Direitos::LER)?;
    let mordeu = m.ler(INVASOR, isca) == Ok(Acesso::Falso);
    Ok(mordeu && m.na_miragem(INVASOR) && m.ler(INVASOR, segredo) == Ok(Acesso::Falso))
}
