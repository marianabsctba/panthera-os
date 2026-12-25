//! Fixa o endereço de cada programa, para o kernel não precisar relocar nada.
fn main() {
    println!("cargo:rerun-if-changed=build.rs");
    // Endereços distintos: o que é válido em um programa não existe no outro.
    for (nome, base) in [("app", "0x640000400000"), ("invasor", "0x640000800000")] {
        for arg in [&format!("/base:{base}"), "/dynamicbase:no", "/fixed"] {
            println!("cargo:rustc-link-arg-bin={nome}={arg}");
        }
    }
}
