//! Voz em lei µ (G.711): um byte por amostra, com mais precisão nos sons baixos.
#![cfg_attr(not(test), no_std)]

/// Amostras por segundo, em um canal só. É a qualidade das chamadas de voz em HD.
pub const TAXA: usize = 16_000;
/// Bytes do cabeçalho de [`cabecalho_wav`].
pub const CABECALHO: usize = 58;

const DESVIO: i32 = 0x84;
const MAIOR: i32 = 32_635;

/// Comprime uma amostra.
pub fn comprimir(amostra: i16) -> u8 {
    let sinal = if amostra < 0 { 0x80 } else { 0 };
    let n = (amostra as i32).abs().min(MAIOR) + DESVIO;
    // `n` tem de 8 a 15 bits: o mais alto escolhe a faixa, e os quatro seguintes, o degrau.
    let faixa = 24 - n.leading_zeros();
    !(sinal | (faixa as u8) << 4 | (n >> (faixa + 3)) as u8 & 15)
}

/// Desfaz [`comprimir`], com a perda própria do formato.
pub fn expandir(byte: u8) -> i16 {
    let b = !byte;
    let n = (((b & 15) as i32) << 3 | DESVIO) << (b >> 4 & 7);
    (if b & 0x80 != 0 { DESVIO - n } else { n - DESVIO }) as i16
}

/// Segundos inteiros de uma gravação com tantos bytes.
pub fn segundos(bytes: usize) -> usize {
    bytes / TAXA
}

/// Cabeçalho de um arquivo WAV com tantos bytes de som. Só diz o formato e o tamanho.
pub fn cabecalho_wav(bytes: usize) -> [u8; CABECALHO] {
    let mut c = [0; CABECALHO];
    let mut n = 0;
    let mut por = |dados: &[u8]| {
        c[n..n + dados.len()].copy_from_slice(dados);
        n += dados.len();
    };
    let (taxa, bytes) = ((TAXA as u32).to_le_bytes(), bytes as u32);
    por(b"RIFF");
    por(&(bytes + CABECALHO as u32 - 8).to_le_bytes());
    por(b"WAVEfmt \x12\0\0\0");
    // Lei µ, um canal.
    por(&[7, 0, 1, 0]);
    por(&taxa);
    // Bytes por segundo: um por amostra.
    por(&taxa);
    por(&[1, 0, 8, 0, 0, 0]);
    por(b"fact\x04\0\0\0");
    por(&bytes.to_le_bytes());
    por(b"data");
    por(&bytes.to_le_bytes());
    c
}

#[cfg(test)]
mod testes {
    use super::*;

    #[test]
    fn confere_com_a_norma() {
        // Pontos da tabela da G.711 e extremos.
        for (amostra, byte) in [(0, 0xFF), (-1, 0x7F), (32_767, 0x80), (-32_768, 0x00), (1000, 0xCE), (-1000, 0x4E)] {
            assert_eq!(comprimir(amostra), byte, "{amostra}");
        }
        for (byte, amostra) in [(0xFF, 0), (0x7F, 0), (0x80, 32_124), (0x00, -32_124), (0xCE, 988)] {
            assert_eq!(expandir(byte), amostra, "{byte:x}");
        }
    }

    #[test]
    fn ida_e_volta_perde_pouco() {
        for a in i16::MIN..=i16::MAX {
            let erro = (expandir(comprimir(a)) as i32 - a as i32).abs();
            assert!(erro <= 8 + (a as i32).abs() / 32 || a.unsigned_abs() > 32_000, "{a}: {erro}");
        }
        for b in 0..=255 {
            // Só o zero negativo não volta igual.
            assert!(b == 0x7F || comprimir(expandir(b)) == b, "{b:x}");
        }
    }

    #[test]
    fn cabecalho_diz_o_tamanho_certo() {
        let c = cabecalho_wav(32_000);
        assert_eq!(c[4..8], 32_050u32.to_le_bytes());
        assert_eq!(c[36..40], *b"\0\0fa");
        assert_eq!(c[54..], 32_000u32.to_le_bytes());
        assert_eq!(segundos(32_000), 2);
    }
}
