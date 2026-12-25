//! Desligar a máquina pelas tabelas ACPI, que o firmware deixa prontas na memória.
use core::fmt::Write;

use crate::cpu::{self, escrever_porta, escrever_porta16, ler_porta16};
use crate::relogio::esperar_us;
use crate::serial::Serial;
use crate::tela::Tela;
use crate::uefi::Video;

/// Como desligar esta máquina.
#[derive(Clone, Copy)]
pub struct Botao {
    portas: [u16; 2],
    valores: [u16; 2],
    /// Porta e valor que passam o controle da energia do firmware para o sistema.
    posse: (u16, u8),
}

/// Lê uma tabela inteira, depois de conferir o nome e a soma.
///
/// # Safety
/// `endereco` precisa vir do firmware, com a memória dele ainda mapeada em identidade.
unsafe fn tabela<'a>(endereco: u64, nome: &[u8; 4]) -> Option<&'a [u8]> {
    if endereco == 0 {
        return None;
    }
    // SAFETY: garantido pelo chamador. O cabeçalho tem 36 bytes, com o tamanho total nele.
    unsafe {
        let cabeca = core::slice::from_raw_parts(endereco as *const u8, 36);
        let tamanho = numero(cabeca, 4, 4)? as usize;
        if cabeca[..4] != *nome || !(36..=4 << 20).contains(&tamanho) {
            return None;
        }
        let t = core::slice::from_raw_parts(endereco as *const u8, tamanho);
        (t.iter().fold(0u8, |s, b| s.wrapping_add(*b)) == 0).then_some(t)
    }
}

fn numero(t: &[u8], onde: usize, bytes: usize) -> Option<u64> {
    Some(t.get(onde..onde + bytes)?.iter().rev().fold(0, |n, b| n << 8 | *b as u64))
}

/// Procura como desligar. Precisa rodar antes de o mapa de memória do firmware ser trocado.
///
/// # Safety
/// `rsdp` precisa ser o endereço que o firmware informou, ou zero.
pub unsafe fn procurar(rsdp: u64) -> Option<Botao> {
    if rsdp == 0 {
        return None;
    }
    // SAFETY: garantido pelo chamador; a ficha de entrada tem 36 bytes a partir da versão 2.
    let ficha = unsafe { core::slice::from_raw_parts(rsdp as *const u8, 36) };
    if ficha[..8] != *b"RSD PTR " {
        return None;
    }
    let (lista, largura) = match numero(ficha, 24, 8)? {
        // SAFETY: endereços das tabelas do firmware.
        0 => (unsafe { tabela(numero(ficha, 16, 4)?, b"RSDT") }?, 4),
        // SAFETY: idem.
        x => (unsafe { tabela(x, b"XSDT") }?, 8),
    };
    // SAFETY: idem.
    let fadt = lista[36..].chunks_exact(largura).find_map(|e| unsafe { tabela(numero(e, 0, largura)?, b"FACP") })?;
    let dsdt = match numero(fadt, 140, 8) {
        Some(x) if x != 0 => x,
        _ => numero(fadt, 40, 4)?,
    };
    // SAFETY: idem.
    let dsdt = unsafe { tabela(dsdt, b"DSDT") }?;
    // O valor de desligar fica em um pacote chamado \_S5_.
    let i = dsdt.windows(5).position(|j| j == b"_S5_\x12")? + 5;
    let mut resto = dsdt.get(i..)?;
    let extras = (*resto.first()? >> 6) as usize;
    resto = resto.get(1 + extras + 1..)?;
    let mut valor = || -> Option<u16> {
        let (v, n) = match *resto {
            [0x0A, v, ..] => (v, 2),
            [v @ (0 | 1), ..] => (v, 1),
            _ => return None,
        };
        resto = &resto[n..];
        Some((v as u16 & 7) << 10)
    };
    let valores = [valor()?, valor()?];
    let porta = |onde| numero(fadt, onde, 4).and_then(|p| u16::try_from(p).ok());
    let portas = [porta(64).filter(|p| *p != 0)?, porta(68)?];
    Some(Botao { portas, valores, posse: (porta(48)?, *fadt.get(52)?) })
}

impl Botao {
    fn apertar(&self) {
        const LIGAR: u16 = 1 << 13;
        // SAFETY: as portas e os valores vieram das tabelas do firmware, feitas para isto.
        unsafe {
            if ler_porta16(self.portas[0]) & 1 == 0 && self.posse.0 != 0 && self.posse.1 != 0 {
                escrever_porta(self.posse.0, self.posse.1);
                for _ in 0..300 {
                    if ler_porta16(self.portas[0]) & 1 != 0 {
                        break;
                    }
                    esperar_us(10_000);
                }
            }
            for (porta, valor) in self.portas.into_iter().zip(self.valores).filter(|(p, _)| *p != 0) {
                let antes = ler_porta16(porta) & 0xC3FF;
                escrever_porta16(porta, antes | valor | LIGAR);
            }
        }
        esperar_us(1_000_000);
    }
}

/// Desliga, ou avisa que já pode desligar no botão.
pub fn desligar(botao: Option<Botao>, video: &mut Video) -> ! {
    if let Some(b) = botao {
        b.apertar();
    }
    let _ = writeln!(Serial, "energia: não consegui desligar sozinha");
    let (largura, altura) = video.tamanho();
    let mut t = Tela::nova(video.quadro(), largura, altura);
    t.cena("Pode desligar no botão.");
    t.marca(0);
    t.escrever(0, "Está tudo salvo. Segure o botão de energia.", false);
    video.mostrar();
    cpu::parar()
}
