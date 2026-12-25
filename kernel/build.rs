//! Converte os programas em segmentos simples, para o kernel não interpretar executáveis.
use std::fmt::Write;
use std::{env, fs, path::PathBuf};

const PAGINA: u32 = 4096;

fn main() {
    let raiz = PathBuf::from(env::var("CARGO_MANIFEST_DIR").unwrap());
    let saida = PathBuf::from(env::var("OUT_DIR").unwrap());
    let binarios = raiz.join("../target/x86_64-unknown-uefi/release");
    println!("cargo:rerun-if-changed=build.rs");
    println!("cargo:rerun-if-env-changed=PANTHERA_FALHA");

    let mut codigo = String::new();
    for nome in ["app", "invasor", "mesa", "texto", "planilha", "calculadora", "terminal", "vigia", "comando", "cela"] {
        let caminho = binarios.join(nome).with_extension("efi");
        println!("cargo:rerun-if-changed={}", caminho.display());
        let pe = fs::read(&caminho).unwrap_or_else(|e| {
            panic!("{}: {e}. Compile antes os programas; o rodar.ps1 faz isso.", caminho.display())
        });
        let u16_em = |i: usize| u16::from_le_bytes(pe[i..i + 2].try_into().unwrap());
        let u32_em = |i: usize| u32::from_le_bytes(pe[i..i + 4].try_into().unwrap());
        let u64_em = |i: usize| u64::from_le_bytes(pe[i..i + 8].try_into().unwrap());

        let coff = u32_em(0x3C) as usize + 4;
        let opcional = coff + 20;
        assert_eq!((u16_em(coff), u16_em(opcional)), (0x8664, 0x20B), "{nome}: não é PE x86-64");
        let base = u64_em(opcional + 24);
        assert!(u32_em(opcional + 32).is_multiple_of(PAGINA), "{nome}: seções desalinhadas");
        assert_eq!(u32_em(opcional + 112 + 5 * 8 + 4), 0, "{nome}: não pode ter relocações");

        let entrada = base + u32_em(opcional + 16) as u64;
        writeln!(codigo, "pub static {}: Programa = Programa {{ entrada: {entrada:#x}, segmentos: &[", nome.to_uppercase()).unwrap();
        let secoes = opcional + u16_em(coff + 16) as usize;
        for i in 0..u16_em(coff + 2) as usize {
            let s = secoes + i * 40;
            let (virtual_, rva, bruto, inicio) =
                (u32_em(s + 8), u32_em(s + 12), u32_em(s + 16), u32_em(s + 20) as usize);
            let marcas = u32_em(s + 36);
            let (execucao, escrita) = (marcas & 1 << 29 != 0, marcas & 1 << 31 != 0);
            assert!(!(execucao && escrita), "{nome}: segmento gravável e executável");
            let dados = saida.join(format!("{nome}_{i}.bin"));
            fs::write(&dados, &pe[inicio..inicio + bruto.min(virtual_) as usize]).unwrap();
            writeln!(
                codigo,
                "Segmento {{ endereco: {:#x}, paginas: {}, escrita: {escrita}, execucao: {execucao}, dados: include_bytes!({dados:?}) }},",
                base + rva as u64,
                virtual_.div_ceil(PAGINA),
            )
            .unwrap();
        }
        codigo.push_str("] };\n");
    }
    fs::write(saida.join("programas.rs"), codigo).unwrap();
}
