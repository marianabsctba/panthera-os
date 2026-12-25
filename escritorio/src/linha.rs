//! Entende o que a pessoa escreveu no terminal.
use abi::{comando, programa};

/// O que fazer com uma linha.
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub enum Acao<'a> {
    /// Linha vazia.
    Nada,
    /// Rodar um comando de [`abi::comando`] com um número e o texto que sobrou.
    Rodar(u32, usize, &'a str),
    /// Só responder.
    Dizer(&'static str),
    /// Mostrar a lista de comandos.
    Ajuda,
    /// Limpar a tela.
    Limpar,
    /// Fechar o terminal.
    Sair,
}

/// Comandos para a ajuda e para completar com Tab.
pub const COMANDOS: [(&str, &str); 17] = [
    ("folhas", "lista os seus textos"),
    ("planilhas", "lista as suas planilhas"),
    ("mostrar 1", "mostra a folha 1; vale também: mostrar planilha 1"),
    ("procurar pavê", "acha uma palavra nas folhas"),
    ("exportar 1 pdf", "pede para a folha 1 sair em PDF"),
    ("exportar planilha 1", "pede para a planilha 1 sair em CSV"),
    ("quanto é 15% de 1.250", "faz a conta, sem errar centavo"),
    ("abrir texto", "abre um programa"),
    ("alertas", "o que o Vigia percebeu"),
    ("laudos", "arquivos do Windows que o Vigia examinou"),
    ("regras", "versão das regras do Vigia"),
    ("examinar", "abre a pasta onde você solta arquivos suspeitos"),
    ("processos", "quem está rodando e o que cada um alcança"),
    ("soltar invasores", "ataca este sistema de verdade, na sua frente"),
    ("limpar", "limpa a tela"),
    ("ajuda", "esta lista"),
    ("sair", "fecha o terminal"),
];

const PIADAS: [(&str, &str); 14] = [
    ("sudo", "Aqui não tem root. Nem pra você, nem pra ninguém."),
    ("su", "Aqui não tem root. Nem pra você, nem pra ninguém."),
    ("rm", "Nenhum comando daqui sabe apagar. Durma em paz."),
    ("format", "Formatar? A gente mal se conhece."),
    ("ls", "Isso é idioma de pinguim. Aqui é \"folhas\"."),
    ("dir", "Isso é idioma de janela. Aqui é \"folhas\"."),
    ("cat", "Gato aqui só do tamanho de pantera. Use \"mostrar 1\"."),
    ("cd", "Não há pastas para se perder. Use \"folhas\"."),
    ("vim", "Abra o Texto. Dele dá para sair."),
    ("exit", "Quase. É \"sair\"."),
    ("help", "Quase. É \"ajuda\"."),
    ("chmod", "Permissão aqui nasce com o pedido e morre com ele."),
    ("oi", "Oi! Escreva \"ajuda\" e eu mostro o que sei fazer."),
    ("miau", "RAWR."),
];

/// Compara sem ligar para maiúsculas e acentos.
fn igual(a: &str, b: &str) -> bool {
    a.chars().map(simples).eq(b.chars().map(simples))
}

fn simples(c: char) -> char {
    match c.to_lowercase().next().unwrap_or(c) {
        'á' | 'à' | 'â' | 'ã' => 'a',
        'é' | 'ê' => 'e',
        'í' => 'i',
        'ó' | 'ô' | 'õ' => 'o',
        'ú' | 'ü' => 'u',
        'ç' => 'c',
        c => c,
    }
}

fn palavra(texto: &str) -> (&str, &str) {
    let texto = texto.trim();
    texto.split_once(char::is_whitespace).map_or((texto, ""), |(p, r)| (p, r.trim()))
}

/// Tira uma palavra do começo, se for ela.
fn sem<'a>(texto: &'a str, inicio: &str) -> Option<&'a str> {
    let (p, resto) = palavra(texto);
    igual(p, inicio).then_some(resto)
}

const QUAL: &str = "Qual delas? Use o número que aparece em \"folhas\" ou \"planilhas\", de 1 a 8.";

/// Número de 1 a 8, devolvido a partir do zero, e o que sobrou.
fn numero(texto: &str) -> Option<(usize, &str)> {
    let (p, resto) = palavra(texto);
    p.parse().ok().filter(|n| (1..=abi::GAVETAS_POR_PROGRAMA).contains(n)).map(|n| (n - 1, resto))
}

/// Entende uma linha.
pub fn entender(linha: &str) -> Acao<'_> {
    let linha = linha.trim();
    let (p, resto) = palavra(linha);
    if p.is_empty() {
        return Acao::Nada;
    }
    if let Some(conta) = linha.strip_prefix('=') {
        return Acao::Rodar(comando::CALCULAR, 0, conta.trim());
    }
    let e = |nome: &str| igual(p, nome);
    // Estes não aceitam nada depois: "folhas 3" merece um aviso, e não um chute.
    for (nome, id) in [
        ("folhas", comando::FOLHAS),
        ("planilhas", comando::PLANILHAS),
        ("alertas", comando::ALERTAS),
        ("laudos", comando::LAUDOS),
        ("processos", comando::PROCESSOS),
        ("examinar", comando::EXAMINAR),
        ("regras", comando::REGRAS),
    ] {
        if e(nome) {
            return if resto.is_empty() { Acao::Rodar(id, 0, "") } else { Acao::Dizer("Esse comando vai sozinho, sem nada depois.") };
        }
    }
    if e("ajuda") || p == "?" {
        Acao::Ajuda
    } else if e("limpar") {
        Acao::Limpar
    } else if e("sair") {
        Acao::Sair
    } else if e("mostrar") || e("exportar") {
        let (da_folha, da_planilha) = if e("mostrar") {
            (comando::MOSTRAR_FOLHA, comando::MOSTRAR_PLANILHA)
        } else {
            (comando::EXPORTAR_FOLHA, comando::EXPORTAR_PLANILHA)
        };
        let (id, tipo, resto) = match (sem(resto, "planilha"), sem(resto, "folha")) {
            (Some(r), _) => (da_planilha, "csv", r),
            (_, Some(r)) => (da_folha, "pdf", r),
            _ => (da_folha, "pdf", resto),
        };
        match numero(resto) {
            Some((n, "")) => Acao::Rodar(id, n, ""),
            Some((n, t)) if e("exportar") && igual(t, tipo) => Acao::Rodar(id, n, ""),
            Some(_) if e("exportar") => Acao::Dizer("Folha sai em PDF, e planilha sai em CSV."),
            _ => Acao::Dizer(QUAL),
        }
    } else if e("procurar") {
        if resto.chars().count() < 2 { Acao::Dizer("Procurar o quê? Exemplo: procurar pavê") } else { Acao::Rodar(comando::PROCURAR, 0, resto) }
    } else if e("calcular") || e("quanto") {
        let conta = sem(resto, "é").or_else(|| sem(resto, "da")).unwrap_or(resto).trim_end_matches(['?', ' ']);
        if conta.is_empty() { Acao::Dizer("Quanto é o quê? Exemplo: quanto é 15% de 1.250") } else { Acao::Rodar(comando::CALCULAR, 0, conta) }
    } else if e("abrir") {
        let n = programa::NOMES.iter().position(|n| igual(n, resto));
        n.map_or(Acao::Dizer("Sei abrir: texto, planilha, calculadora e vigia."), |n| Acao::Rodar(comando::ABRIR, n, ""))
    } else if e("soltar") {
        if igual(resto, "invasores") { Acao::Rodar(comando::SOLTAR, 0, "") } else { Acao::Dizer("É \"soltar invasores\". Os 22, sem coleira.") }
    } else {
        let piada = PIADAS.iter().find(|(nome, _)| e(nome));
        Acao::Dizer(piada.map_or("Não conheço esse comando. Escreva \"ajuda\".", |(_, resposta)| resposta))
    }
}

/// O que falta para completar o que foi escrito, se só um comando servir.
pub fn completar(escrito: &str) -> Option<&'static str> {
    let escrito = escrito.trim_start();
    let mut servem = COMANDOS.iter().filter(|(c, _)| !escrito.is_empty() && c.starts_with(escrito));
    match (servem.next(), servem.next()) {
        (Some((c, _)), None) => c.get(escrito.len()..),
        _ => None,
    }
}

/// Procura sem ligar para maiúsculas e acentos.
pub fn contem(texto: &str, busca: &str) -> bool {
    texto.char_indices().any(|(i, _)| {
        let mut aqui = texto[i..].chars().map(simples);
        busca.chars().map(simples).all(|c| aqui.next() == Some(c))
    })
}
