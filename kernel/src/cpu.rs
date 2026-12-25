//! Instruções do processador.
use core::arch::asm;
use core::arch::x86_64::{__cpuid, _rdrand64_step};

use nucleo::Entropia;

/// Para a máquina de vez.
pub fn parar() -> ! {
    loop {
        // SAFETY: desligar interrupções e dormir não acessa memória.
        unsafe { asm!("cli", "hlt", options(nomem, nostack)) };
    }
}

/// Dorme até a próxima interrupção, a única hora em que o kernel as aceita.
pub fn dormir() {
    // SAFETY: a entrada das interrupções devolve o controle aqui com os registradores intactos.
    unsafe { asm!("sti", "hlt", "cli") };
}

/// Desliga a máquina, se ela for a máquina virtual para a qual o sistema foi feito.
pub fn desligar() -> ! {
    // SAFETY: registro de energia (PM1a_CNT) da placa q35, configurado pelo firmware em 0x600.
    unsafe { asm!("out dx, ax", in("dx") 0x604u16, in("ax") 0x2000u16, options(nomem, nostack)) };
    parar()
}

/// Escreve um byte em uma porta de E/S.
///
/// # Safety
/// A porta precisa pertencer a um dispositivo que o chamador controla.
pub unsafe fn escrever_porta(porta: u16, valor: u8) {
    // SAFETY: garantido pelo chamador.
    unsafe { asm!("out dx, al", in("dx") porta, in("al") valor, options(nomem, nostack, preserves_flags)) };
}

/// Lê um byte de uma porta de E/S.
///
/// # Safety
/// A porta precisa pertencer a um dispositivo que o chamador controla.
pub unsafe fn ler_porta(porta: u16) -> u8 {
    let valor;
    // SAFETY: garantido pelo chamador.
    unsafe { asm!("in al, dx", in("dx") porta, out("al") valor, options(nomem, nostack, preserves_flags)) };
    valor
}

/// Aleatoriedade do processador (RDRAND). Sem a instrução, não há entropia.
pub struct EntropiaCpu {
    disponivel: bool,
}

impl EntropiaCpu {
    pub fn nova() -> Self {
        Self { disponivel: __cpuid(1).ecx & (1 << 30) != 0 }
    }

    fn palavra(&self) -> Option<u64> {
        if !self.disponivel {
            return None;
        }
        let mut valor = 0;
        // A Intel recomenda dez tentativas antes de considerar a fonte quebrada.
        // SAFETY: o suporte a RDRAND foi conferido por CPUID.
        (0..10).any(|_| unsafe { _rdrand64_step(&mut valor) } == 1).then_some(valor)
    }
}

impl Entropia for EntropiaCpu {
    fn sortear(&mut self) -> Option<u128> {
        Some((self.palavra()? as u128) << 64 | self.palavra()? as u128)
    }
}

/// Lê um registrador específico do processador.
///
/// # Safety
/// O registrador precisa existir.
pub unsafe fn ler_msr(numero: u32) -> u64 {
    let (baixo, alto): (u32, u32);
    // SAFETY: garantido pelo chamador.
    unsafe { asm!("rdmsr", in("ecx") numero, out("eax") baixo, out("edx") alto, options(nomem, nostack, preserves_flags)) };
    (alto as u64) << 32 | baixo as u64
}

/// Escreve em um registrador específico do processador.
///
/// # Safety
/// O registrador precisa existir, e o valor não pode quebrar o que o kernel supõe.
pub unsafe fn escrever_msr(numero: u32, valor: u64) {
    // SAFETY: garantido pelo chamador.
    unsafe { asm!("wrmsr", in("ecx") numero, in("eax") valor as u32, in("edx") (valor >> 32) as u32, options(nostack, preserves_flags)) };
}

/// Troca o espaço de endereços e descarta as traduções do anterior.
///
/// # Safety
/// O mapa precisa conter o código, a pilha e os dados em uso.
pub unsafe fn trocar_mapa(raiz: u64) {
    // SAFETY: garantido pelo chamador.
    unsafe { asm!("mov cr3, {}", in(reg) raiz, options(nostack, preserves_flags)) };
}

/// Endereço que causou a última falha de página.
pub fn endereco_da_falha() -> u64 {
    let endereco;
    // SAFETY: só lê um registrador.
    unsafe { asm!("mov {}, cr2", out(reg) endereco, options(nomem, nostack, preserves_flags)) };
    endereco
}

pub fn desligar_interrupcoes() {
    // SAFETY: não acessa memória.
    unsafe { asm!("cli", options(nostack)) };
}

/// Proteções do processador que o kernel conseguiu ligar.
#[derive(Clone, Copy)]
pub struct Protecoes {
    pub smep: bool,
    pub smap: bool,
    pub umip: bool,
}

/// Liga as proteções e ativa o mapa do kernel. Recusa processador sem o mínimo.
///
/// # Safety
/// `raiz` precisa mapear o kernel inteiro, com as interrupções desligadas.
pub unsafe fn ativar(raiz: u64) -> Result<Protecoes, &'static str> {
    const EFER: u32 = 0xC000_0080;
    const SYSCALL: u64 = 1;
    const NXE: u64 = 1 << 11;

    let maximo = __cpuid(0x8000_0000).eax;
    if maximo < 0x8000_0001 || __cpuid(0x8000_0001).edx & (1 << 20) == 0 {
        return Err("o processador não impede a execução de dados (NX)");
    }
    let cr4: u64;
    // SAFETY: só lê um registrador.
    unsafe { asm!("mov {}, cr4", out(reg) cr4, options(nomem, nostack, preserves_flags)) };
    if cr4 & 1 << 12 != 0 {
        return Err("o firmware ligou tabelas de cinco níveis, ainda não suportadas");
    }
    let f7 = if __cpuid(0).eax >= 7 { __cpuid(7) } else { __cpuid(0x8000_0000) };
    let tem7 = __cpuid(0).eax >= 7;
    let p = Protecoes {
        smep: tem7 && f7.ebx & 1 << 7 != 0,
        smap: tem7 && f7.ebx & 1 << 20 != 0,
        umip: tem7 && f7.ecx & 1 << 2 != 0,
    };
    // PAE é obrigatório. TSD nega o contador de ciclos aos programas, útil em canais laterais.
    let cr4 = 1 << 5 | 1 << 2
        | (p.umip as u64) << 11
        | (p.smep as u64) << 20
        | (p.smap as u64) << 21;
    // PG, WP, NE, ET, PE. EM e TS negam a FPU: seus registradores não são salvos entre processos.
    let cr0: u64 = 1 << 31 | 1 << 16 | 1 << 5 | 1 << 4 | 1 << 3 | 1 << 2 | 1;
    // SAFETY: os recursos foram conferidos. Zerar DR7 desliga pontos de parada do firmware.
    unsafe {
        escrever_msr(EFER, ler_msr(EFER) & !SYSCALL | NXE);
        trocar_mapa(raiz);
        asm!("mov cr0, {}", "mov cr4, {}", "mov dr7, {}", in(reg) cr0, in(reg) cr4, in(reg) 0x400u64, options(nostack));
    }
    Ok(p)
}

/// Escreve dois bytes em uma porta de E/S.
///
/// # Safety
/// A porta precisa pertencer a um dispositivo que o chamador controla.
pub unsafe fn escrever_porta16(porta: u16, valor: u16) {
    // SAFETY: garantido pelo chamador.
    unsafe { asm!("out dx, ax", in("dx") porta, in("ax") valor, options(nostack, preserves_flags)) };
}

/// Lê dois bytes de uma porta de E/S.
///
/// # Safety
/// A porta precisa pertencer a um dispositivo que o chamador controla.
pub unsafe fn ler_porta16(porta: u16) -> u16 {
    let valor;
    // SAFETY: garantido pelo chamador.
    unsafe { asm!("in ax, dx", in("dx") porta, out("ax") valor, options(nostack, preserves_flags)) };
    valor
}

/// Escreve quatro bytes em uma porta de E/S.
///
/// # Safety
/// A porta precisa pertencer a um dispositivo que o chamador controla.
pub unsafe fn escrever_porta32(porta: u16, valor: u32) {
    // SAFETY: garantido pelo chamador.
    unsafe { asm!("out dx, eax", in("dx") porta, in("eax") valor, options(nostack, preserves_flags)) };
}

/// Lê quatro bytes de uma porta de E/S.
///
/// # Safety
/// A porta precisa pertencer a um dispositivo que o chamador controla.
pub unsafe fn ler_porta32(porta: u16) -> u32 {
    let valor;
    // SAFETY: garantido pelo chamador.
    unsafe { asm!("in eax, dx", in("dx") porta, out("eax") valor, options(nostack, preserves_flags)) };
    valor
}
