//! Fixa o endereço de cada programa, para o kernel não precisar relocar nada.
fn main() {
    println!("cargo:rerun-if-changed=build.rs");
    // Endereços distintos: o que é válido em um programa não existe no outro.
    for (nome, base) in [
        ("app", "0x640000400000"),
        ("invasor", "0x640000800000"),
        ("mesa", "0x640001000000"),
        ("texto", "0x640003000000"),
        ("planilha", "0x640004000000"),
        ("calculadora", "0x640005000000"),
        ("terminal", "0x640006000000"),
        ("vigia", "0x640007000000"),
        ("comando", "0x640008000000"),
        ("cela", "0x640009000000"),
    ] {
        for arg in [&format!("/base:{base}"), "/dynamicbase:no", "/fixed"] {
            println!("cargo:rustc-link-arg-bin={nome}={arg}");
        }
    }
}
