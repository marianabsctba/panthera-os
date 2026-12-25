//! O pouco que precisa do Windows: proteção da chave, sorteio, teclado e aviso.
use std::ffi::c_void;
use std::ptr::{null, null_mut};

#[repr(C)]
struct Bloco {
    tamanho: u32,
    dados: *mut u8,
}

type Transformar = unsafe extern "system" fn(
    *const Bloco, *const u16, *const Bloco, *const c_void, *const c_void, u32, *mut Bloco,
) -> i32;

#[link(name = "crypt32")]
extern "system" {
    fn CryptProtectData(a: *const Bloco, b: *const u16, c: *const Bloco, d: *const c_void, e: *const c_void, f: u32, g: *mut Bloco) -> i32;
    fn CryptUnprotectData(a: *const Bloco, b: *const u16, c: *const Bloco, d: *const c_void, e: *const c_void, f: u32, g: *mut Bloco) -> i32;
}
#[link(name = "bcrypt")]
extern "system" {
    fn BCryptGenRandom(algoritmo: *mut c_void, destino: *mut u8, tamanho: u32, opcoes: u32) -> i32;
}
#[link(name = "user32")]
extern "system" {
    fn GetKeyboardLayoutNameW(nome: *mut u16) -> i32;
    fn MessageBoxW(janela: *mut c_void, texto: *const u16, titulo: *const u16, tipo: u32) -> i32;
}
#[link(name = "gdi32")]
extern "system" {
    fn GetDeviceCaps(tela: *mut c_void, qual: i32) -> i32;
}
#[link(name = "user32")]
extern "system" {
    fn GetDC(janela: *mut c_void) -> *mut c_void;
    fn ReleaseDC(janela: *mut c_void, tela: *mut c_void) -> i32;
}
#[link(name = "kernel32")]
extern "system" {
    fn LocalFree(memoria: *mut c_void) -> *mut c_void;
}

const SEM_PERGUNTAS: u32 = 1;
const SORTEIO_DO_SISTEMA: u32 = 2;

fn transformar(f: Transformar, dados: &[u8]) -> Option<Vec<u8>> {
    let entrada = Bloco { tamanho: u32::try_from(dados.len()).ok()?, dados: dados.as_ptr().cast_mut() };
    let mut saida = Bloco { tamanho: 0, dados: null_mut() };
    // SAFETY: os blocos são válidos durante a chamada, que não altera a entrada. A saída é
    // alocada pelo Windows, copiada, apagada e devolvida a ele.
    unsafe {
        if f(&entrada, null(), null(), null(), null(), SEM_PERGUNTAS, &mut saida) == 0 {
            return None;
        }
        let trecho = std::slice::from_raw_parts_mut(saida.dados, saida.tamanho as usize);
        let copia = trecho.to_vec();
        trecho.fill(0);
        std::hint::black_box(&trecho);
        LocalFree(saida.dados.cast());
        Some(copia)
    }
}

/// Cifra com a conta do Windows (DPAPI).
pub fn proteger(dados: &[u8]) -> Option<Vec<u8>> {
    transformar(CryptProtectData, dados)
}

/// Decifra o que esta mesma conta cifrou.
pub fn desproteger(dados: &[u8]) -> Option<Vec<u8>> {
    transformar(CryptUnprotectData, dados)
}

pub fn sortear() -> Option<[u8; 32]> {
    let mut b = [0; 32];
    embaralhar(&mut b).then_some(b)
}

/// Enche de números aleatórios.
pub fn embaralhar(destino: &mut [u8]) -> bool {
    destino.chunks_mut(1 << 20).all(|b| {
        // SAFETY: o destino tem o tamanho informado, que cabe em 32 bits.
        unsafe { BCryptGenRandom(null_mut(), b.as_mut_ptr(), b.len() as u32, SORTEIO_DO_SISTEMA) == 0 }
    })
}

/// Letra do leiaute do teclado em uso, como o kernel espera.
pub fn leiaute() -> char {
    let mut nome = [0u16; 9];
    // SAFETY: a função escreve no máximo nove posições.
    unsafe { GetKeyboardLayoutNameW(nome.as_mut_ptr()) };
    match String::from_utf16_lossy(&nome[..8]).as_str() {
        "00020409" => 'I',
        "00000409" => 'U',
        _ => 'A',
    }
}

/// Largura e altura da tela principal em pontos de verdade, sem a ampliação do Windows.
pub fn tela() -> (u32, u32) {
    const LARGURA_REAL: i32 = 118;
    const ALTURA_REAL: i32 = 117;
    // SAFETY: sem janela, `GetDC` devolve a tela inteira, que é solta logo depois. Nulo faz as
    // outras funções devolverem zero.
    let (l, a) = unsafe {
        let t = GetDC(null_mut());
        let lados = (GetDeviceCaps(t, LARGURA_REAL), GetDeviceCaps(t, ALTURA_REAL));
        ReleaseDC(null_mut(), t);
        lados
    };
    (l.max(0) as u32, a.max(0) as u32)
}

pub fn avisar(texto: &str) {
    let largo = |t: &str| t.encode_utf16().chain([0]).collect::<Vec<u16>>();
    let (texto, titulo) = (largo(texto), largo("Panthera OS"));
    // SAFETY: os dois textos terminam em zero e vivem até a caixa fechar.
    unsafe { MessageBoxW(null_mut(), texto.as_ptr(), titulo.as_ptr(), 0x30) };
}

#[cfg(test)]
mod testes {
    use super::*;

    #[test]
    fn chave_vai_e_volta_e_adulterada_nao_abre() {
        let chave = sortear().unwrap();
        let mut protegida = proteger(&chave).unwrap();
        assert!(!protegida.windows(32).any(|j| j == chave));
        assert_eq!(desproteger(&protegida).unwrap(), chave);
        let meio = protegida.len() / 2;
        protegida[meio] ^= 1;
        assert!(desproteger(&protegida).is_none());
    }
}
