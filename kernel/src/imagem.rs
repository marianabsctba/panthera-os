//! O próprio executável do kernel: quais trechos são código, constantes ou dados.
use crate::descritores::guardas;
use crate::memoria::{Falha, Mapa, Permissao, Quadros, PAGINA};

extern "C" {
    /// Início da imagem, definido pelo ligador.
    static __ImageBase: u8;
}

/// Mapeia cada seção só com o que ela precisa, e deixa as guardas das pilhas de fora.
pub fn mapear(mapa: &mut Mapa, quadros: &mut Quadros) -> Result<(), Falha> {
    let base = &raw const __ImageBase as u64;
    let ler16 = |d: u64| {
        // SAFETY: o firmware carregou a imagem com os cabeçalhos, e só eles são lidos aqui.
        unsafe { ((base + d) as *const u16).read_unaligned() }
    };
    let ler32 = |d: u64| ler16(d) as u32 | (ler16(d + 2) as u32) << 16;

    let coff = ler32(0x3C) as u64 + 4;
    let secoes = coff + 20 + ler16(coff + 16) as u64;
    for i in 0..ler16(coff + 2) as u64 {
        let s = secoes + i * 40;
        let marcas = ler32(s + 36);
        let permissao = Permissao::de(marcas & 1 << 31 != 0, marcas & 1 << 29 != 0)?;
        let inicio = base + ler32(s + 12) as u64;
        let paginas = (ler32(s + 8) as usize).div_ceil(PAGINA);
        for n in 0..paginas {
            let pagina = inicio + (n * PAGINA) as u64;
            if !guardas().contains(&pagina) {
                mapa.mapear_kernel(quadros, pagina, PAGINA, permissao)?;
            }
        }
    }
    Ok(())
}
