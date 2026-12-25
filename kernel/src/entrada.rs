//! Teclado PS/2 e mouse de posição absoluta do QEMU (vmmouse), consultados a cada pulso.
use core::arch::asm;

use abi::evento;
use teclado::{Leiaute, Teclado};

use crate::cpu::{escrever_porta, ler_porta};
use crate::xhci::{self, Sinal};

const DADOS: u16 = 0x60;
const ESTADO: u16 = 0x64;
const TEM_DADO: u8 = 1;
const OCUPADO: u8 = 2;
const DO_MOUSE: u8 = 1 << 5;

const MOUSE_DADOS: u32 = 39;
const MOUSE_ESTADO: u32 = 40;
const MOUSE_COMANDO: u32 = 41;
const PEDIR_VERSAO: u32 = 0x4541_4552;
const VERSAO: u32 = 0x3442_554A;
const PEDIR_ABSOLUTO: u32 = 0x5342_4152;
const BOTAO_ESQUERDO: u32 = 0x20;

pub struct Entrada {
    teclado: Teclado,
    tem_mouse: bool,
    tela: (usize, usize),
    /// Onde está a seta, para mouses que só contam quanto andaram.
    seta: (i32, i32),
}

impl Entrada {
    pub fn nova(leiaute: Leiaute, tela: (usize, usize)) -> Self {
        comandar(0xAD);
        comandar(0xA7);
        esvaziar();
        comandar(0x20);
        let modo = esperar_dado().unwrap_or(0);
        // Com tradução para o conjunto 1, sem interrupções e só com o teclado.
        comandar(0x60);
        enviar(modo & !0b0001_0011 | 1 << 6 | 1 << 5);
        comandar(0xAE);
        enviar(0xF4);

        vmmouse(MOUSE_COMANDO, PEDIR_VERSAO);
        let tem_mouse = vmmouse(MOUSE_ESTADO, 0)[0] & 0xFFFF != 0 && vmmouse(MOUSE_DADOS, 1)[0] == VERSAO;
        if tem_mouse {
            vmmouse(MOUSE_COMANDO, PEDIR_ABSOLUTO);
        }
        Self { teclado: Teclado::novo(leiaute), tem_mouse, tela, seta: (tela.0 as i32 / 2, tela.1 as i32 / 2) }
    }

    pub fn trocar_leiaute(&mut self, leiaute: Leiaute) {
        self.teclado = Teclado::novo(leiaute);
    }

    pub fn tem_mouse(&self) -> bool {
        self.tem_mouse || xhci::tem_mouse()
    }

    /// Entrega o que chegou desde a última consulta, no formato dos eventos.
    pub fn colher(&mut self, mut entregar: impl FnMut([u32; 4])) {
        // Limites: um dispositivo com defeito não prende o kernel.
        for _ in 0..32 {
            // SAFETY: o controlador é usado só por este módulo.
            let estado = unsafe { ler_porta(ESTADO) };
            if estado & TEM_DADO == 0 {
                break;
            }
            // SAFETY: idem.
            let byte = unsafe { ler_porta(DADOS) };
            if estado & DO_MOUSE == 0 {
                teclar(&mut self.teclado, byte, &mut entregar);
            }
        }
        xhci::colher(|sinal| match sinal {
            Sinal::Tecla(byte) => teclar(&mut self.teclado, byte, &mut entregar),
            Sinal::Mouse(m) => {
                let (l, a) = (self.tela.0 as i32, self.tela.1 as i32);
                let novo = |antes: i32, v: i32, total: i32| {
                    let v = if m.absoluto { ((v as i64 * total as i64) >> 16) as i32 } else { antes.saturating_add(v) };
                    v.clamp(0, total - 1)
                };
                self.seta = (novo(self.seta.0, m.x, l), novo(self.seta.1, m.y, a));
                entregar([evento::PONTEIRO, self.seta.0 as u32, self.seta.1 as u32, m.apertado as u32]);
                if m.roda != 0 {
                    entregar([evento::RODA, (-m.roda.clamp(-8, 8) * 3) as u32, 0, 0]);
                }
            }
        });
        for _ in 0..32 {
            let prontos = if self.tem_mouse { vmmouse(MOUSE_ESTADO, 0)[0] } else { 0 };
            if prontos >> 16 != 0 {
                self.tem_mouse = false;
            }
            if prontos >> 16 != 0 || prontos < 4 {
                break;
            }
            let [botoes, x, y, roda] = vmmouse(MOUSE_DADOS, 4);
            let posicao = |v: u32, total: usize| ((v.min(0xFFFF) as usize * total) >> 16) as u32;
            let esquerdo = (botoes & BOTAO_ESQUERDO != 0) as u32;
            entregar([evento::PONTEIRO, posicao(x, self.tela.0), posicao(y, self.tela.1), esquerdo]);
            let roda = roda as u8 as i8 as i32;
            if roda != 0 {
                entregar([evento::RODA, (roda.clamp(-8, 8) * 3) as u32, 0, 0]);
            }
        }
    }
}

fn teclar(teclado: &mut Teclado, byte: u8, entregar: &mut impl FnMut([u32; 4])) {
    for t in teclado.byte(byte).into_iter().flatten() {
        entregar([evento::TECLA, t.codigo, t.ctrl as u32 | (t.shift as u32) << 1, 0]);
    }
}

fn esperar_vaga() {
    for _ in 0..100_000 {
        // SAFETY: o controlador é usado só por este módulo.
        if unsafe { ler_porta(ESTADO) } & OCUPADO == 0 {
            break;
        }
    }
}

fn comandar(comando: u8) {
    esperar_vaga();
    // SAFETY: idem.
    unsafe { escrever_porta(ESTADO, comando) };
}

fn enviar(byte: u8) {
    esperar_vaga();
    // SAFETY: idem.
    unsafe { escrever_porta(DADOS, byte) };
}

fn esperar_dado() -> Option<u8> {
    // SAFETY: idem.
    (0..100_000).any(|_| unsafe { ler_porta(ESTADO) } & TEM_DADO != 0).then(|| unsafe { ler_porta(DADOS) })
}

fn esvaziar() {
    for _ in 0..64 {
        // SAFETY: idem.
        if unsafe { ler_porta(ESTADO) } & TEM_DADO == 0 {
            break;
        }
        // SAFETY: idem.
        unsafe { ler_porta(DADOS) };
    }
}

/// Conversa com o mouse do QEMU. Em outra máquina, a porta não responde nada útil.
fn vmmouse(comando: u32, valor: u32) -> [u32; 4] {
    let (a, b, c, d): (u32, u64, u32, u32);
    // SAFETY: a porta só troca registradores, todos declarados. RBX é reservado pelo
    // compilador, por isso entra e sai por outro registrador.
    unsafe {
        asm!("xchg rbx, {b}", "in eax, dx", "xchg rbx, {b}",
            b = inout(reg) valor as u64 => b,
            inout("eax") 0x564D_5868u32 => a,
            inout("ecx") comando => c,
            inout("edx") 0x5658u32 => d,
            options(nomem, nostack, preserves_flags));
    }
    [a, b as u32, c, d]
}
