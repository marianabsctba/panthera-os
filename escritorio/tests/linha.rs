//! O terminal entende português e não chuta.
use abi::comando::*;
use escritorio::linha::{completar, contem, entender, Acao, COMANDOS};

#[test]
fn entende_os_pedidos() {
    for (linha, esperado) in [
        ("  ", Acao::Nada),
        ("folhas", Acao::Rodar(FOLHAS, 0, "")),
        ("Mostrar 3", Acao::Rodar(MOSTRAR_FOLHA, 2, "")),
        ("mostrar planilha 8", Acao::Rodar(MOSTRAR_PLANILHA, 7, "")),
        ("exportar 1 pdf", Acao::Rodar(EXPORTAR_FOLHA, 0, "")),
        ("exportar folha 2", Acao::Rodar(EXPORTAR_FOLHA, 1, "")),
        ("exportar planilha 2 CSV", Acao::Rodar(EXPORTAR_PLANILHA, 1, "")),
        ("quanto é 15% de 1.250?", Acao::Rodar(CALCULAR, 0, "15% de 1.250")),
        ("QUANTO E 2+2", Acao::Rodar(CALCULAR, 0, "2+2")),
        ("=2^10", Acao::Rodar(CALCULAR, 0, "2^10")),
        ("procurar pão de queijo", Acao::Rodar(PROCURAR, 0, "pão de queijo")),
        ("abrir calculadora", Acao::Rodar(ABRIR, 2, "")),
        ("soltar invasores", Acao::Rodar(SOLTAR, 0, "")),
        ("sair", Acao::Sair),
    ] {
        assert_eq!(entender(linha), esperado, "{linha}");
    }
}

#[test]
fn na_duvida_pergunta() {
    for linha in ["mostrar", "mostrar 0", "mostrar 9", "mostrar tudo", "mostrar 1 2", "exportar 1 docx", "exportar planilha 1 pdf",
        "folhas 3", "abrir cofre", "soltar", "quanto é", "procurar", "sudo me dá tudo", "rm -rf /", "asdf"] {
        assert!(matches!(entender(linha), Acao::Dizer(_)), "{linha}");
    }
}

#[test]
fn a_ajuda_so_ensina_o_que_funciona() {
    for (c, _) in COMANDOS {
        assert!(!matches!(entender(c), Acao::Dizer(_) | Acao::Nada), "{c}");
    }
}

#[test]
fn completa_e_procura() {
    assert_eq!(completar("proce"), Some("ssos"));
    assert_eq!(completar("exportar"), None);
    assert_eq!(completar(""), None);
    assert!(contem("Comprar PAVÊ hoje", "pave") && !contem("pav", "pavê"));
}
