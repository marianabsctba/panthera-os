//! Segmentos, vetores de interrupção e a fronteira entre kernel e programas.
use core::arch::{asm, global_asm};
use core::cell::UnsafeCell;
use core::mem::{offset_of, size_of};

use crate::memoria::PAGINA;

const CODIGO_KERNEL: u16 = 0x08;
const DADOS_KERNEL: u16 = 0x10;
const DADOS_USUARIO: u16 = 0x18 | 3;
const CODIGO_USUARIO: u16 = 0x20 | 3;
const SELETOR_TSS: u16 = 0x28;

pub const VETOR_RELOGIO: u8 = 32;
pub const VETOR_ESPURIO: u8 = 255;

/// Registradores de um programa parado, na ordem em que a pilha os guarda.
#[repr(C, align(16))]
#[derive(Clone)]
pub struct Contexto {
    pub rax: u64,
    pub rbx: u64,
    pub rcx: u64,
    pub rdx: u64,
    pub rsi: u64,
    pub rdi: u64,
    pub rbp: u64,
    pub r8: u64,
    pub r9: u64,
    pub r10: u64,
    pub r11: u64,
    pub r12: u64,
    pub r13: u64,
    pub r14: u64,
    pub r15: u64,
    pub vetor: u64,
    pub erro: u64,
    pub rip: u64,
    cs: u64,
    rflags: u64,
    pub rsp: u64,
    ss: u64,
}

// O código abaixo depende destas posições.
const _: () = {
    assert!(size_of::<Contexto>() == 22 * 8);
    assert!(offset_of!(Contexto, vetor) == 15 * 8);
    assert!(offset_of!(Contexto, cs) == 18 * 8);
};

impl Contexto {
    pub fn novo(entrada: u64, pilha: u64, argumentos: [u64; 6]) -> Self {
        let [rdi, rsi, rdx, rcx, r8, r9] = argumentos;
        Self {
            rax: 0, rbx: 0, rcx, rdx, rsi, rdi, rbp: 0,
            r8, r9, r10: 0, r11: 0, r12: 0, r13: 0, r14: 0, r15: 0,
            vetor: 0, erro: 0, rip: entrada, cs: 0, rflags: 0, rsp: pilha, ss: 0,
        }
    }

    /// Diz se o programa ligou marcas que nenhum programa honesto usa (NT e AC).
    pub fn marcas_estranhas(&self) -> bool {
        self.rflags & (1 << 14 | 1 << 18) != 0
    }

    /// Fixa tudo que o programa não pode escolher. `false` se não dá para continuar.
    fn preparar(&mut self) -> bool {
        const ARITMETICAS: u64 = 0xCD5;
        const INTERRUPCOES: u64 = 1 << 9;
        const SEMPRE_LIGADA: u64 = 1 << 1;
        self.cs = CODIGO_USUARIO as u64;
        self.ss = DADOS_USUARIO as u64;
        self.rflags = self.rflags & ARITMETICAS | INTERRUPCOES | SEMPRE_LIGADA;
        // Com endereço inválido, a própria volta ao programa falharia dentro do kernel.
        self.rip < 1 << 47 && self.rsp < 1 << 47
    }
}

/// Valor global alterado só durante a partida ou pelo processador.
struct Fixo<T>(UnsafeCell<T>);
// SAFETY: há um só processador ativo, e o kernel roda com interrupções desligadas.
unsafe impl<T> Sync for Fixo<T> {}

/// Pilha com a primeira página reservada para guarda: nunca é mapeada.
#[repr(C, align(4096))]
struct Pilha<const N: usize>(UnsafeCell<[u8; N]>);
// SAFETY: só o processador usa o conteúdo, uma pilha por vez.
unsafe impl<const N: usize> Sync for Pilha<N> {}

impl<const N: usize> Pilha<N> {
    const fn nova() -> Self {
        Self(UnsafeCell::new([0; N]))
    }
    fn inicio(&self) -> u64 {
        self.0.get() as u64
    }
    fn topo(&self) -> u64 {
        self.inicio() + N as u64
    }
}

static PILHA: Pilha<{ 320 * PAGINA }> = Pilha::nova();
/// Usada nas falhas graves, inclusive quando a pilha principal estoura.
static PILHA_DE_EMERGENCIA: Pilha<{ 9 * PAGINA }> = Pilha::nova();

/// Páginas que precisam ficar sem mapeamento.
pub fn guardas() -> [u64; 2] {
    [PILHA.inicio(), PILHA_DE_EMERGENCIA.inicio()]
}

#[repr(C, packed(4))]
struct Tss {
    _r0: u32,
    pilha_kernel: u64,
    _r1: [u64; 3],
    emergencia: u64,
    _r2: [u64; 7],
    _r3: u16,
    mapa_de_portas: u16,
}
const _: () = assert!(size_of::<Tss>() == 104 && offset_of!(Tss, emergencia) == 36);

static TSS: Fixo<Tss> = Fixo(UnsafeCell::new(Tss {
    _r0: 0,
    pilha_kernel: 0,
    _r1: [0; 3],
    emergencia: 0,
    _r2: [0; 7],
    _r3: 0,
    // Fora do limite do TSS: nenhum programa tem acesso a portas.
    mapa_de_portas: size_of::<Tss>() as u16,
}));
static GDT: Fixo<[u64; 7]> = Fixo(UnsafeCell::new([
    0,
    0x00AF_9A00_0000_FFFF, // código do kernel
    0x00CF_9200_0000_FFFF, // dados do kernel
    0x00CF_F200_0000_FFFF, // dados de usuário
    0x00AF_FA00_0000_FFFF, // código de usuário
    0,
    0,
]));
static IDT: Fixo<[[u64; 2]; 256]> = Fixo(UnsafeCell::new([[0; 2]; 256]));

#[repr(C, packed)]
struct Ponteiro {
    limite: u16,
    base: u64,
}

// Uma entrada de 16 bytes por vetor: completa o código de erro e guarda o número.
global_asm!(
    ".balign 16",
    "pantera_vetores:",
    ".set v, 0",
    ".rept 256",
    ".balign 16, 0xCC",
    ".if !((v == 8) || (v >= 10 && v <= 14) || (v == 17) || (v == 21) || (v == 29) || (v == 30))",
    "pushq $0",
    ".endif",
    "pushq $v",
    "jmp pantera_entrada",
    ".set v, v + 1",
    ".endr",
    options(att_syntax)
);

global_asm!(
    "pantera_entrada:",
    "push r15", "push r14", "push r13", "push r12", "push r11", "push r10", "push r9", "push r8",
    "push rbp", "push rdi", "push rsi", "push rdx", "push rcx", "push rbx", "push rax",
    // Nenhuma flag escolhida pelo programa vale dentro do kernel (AC desligaria o SMAP).
    "push 2", "popfq",
    // Falhas graves usam a pilha de emergência e não voltam.
    "mov rax, [rsp + 15*8]",
    "cmp rax, 2", "je 3f",
    "cmp rax, 8", "je 3f",
    "cmp rax, 18", "je 3f",
    "test byte ptr [rsp + 18*8], 3",
    "jz 4f",
    // Veio de um programa: guarda o contexto e retorna de `pantera_entrar`.
    "mov rsi, rsp",
    "mov rdi, [rsp + 22*8]",
    "mov ecx, 22",
    "rep movsq",
    "mov rsp, rsi",
    "pop rdi",
    "pop r15", "pop r14", "pop r13", "pop r12", "pop rbp", "pop rbx",
    "ret",
    // O kernel só aceita interrupções enquanto dorme: o relógio o acorda onde parou.
    "4: cmp rax, 32", "je 5f",
    "cmp rax, 255", "jne 3f",
    "5: pop rax", "pop rbx", "pop rcx", "pop rdx", "pop rsi", "pop rdi", "pop rbp",
    "pop r8", "pop r9", "pop r10", "pop r11", "pop r12", "pop r13", "pop r14", "pop r15",
    "add rsp, 16",
    "iretq",
    "3: mov rdi, rsp",
    "and rsp, -16",
    "call {falha}",
    "ud2",

    // rdi = contexto, rsi = campo do TSS com a pilha do kernel.
    "pantera_entrar:",
    "push rbx", "push rbp", "push r12", "push r13", "push r14", "push r15",
    "push rdi",
    "mov [rsi], rsp",
    // Seletores também guardam estado; nenhum programa vê os do anterior.
    "xor eax, eax",
    "mov ds, eax", "mov es, eax", "mov fs, eax", "mov gs, eax",
    "mov rsp, rdi",
    "pop rax", "pop rbx", "pop rcx", "pop rdx", "pop rsi", "pop rdi", "pop rbp",
    "pop r8", "pop r9", "pop r10", "pop r11", "pop r12", "pop r13", "pop r14", "pop r15",
    "add rsp, 16",
    "iretq",
    falha = sym falha_do_kernel,
);

extern "sysv64" {
    fn pantera_vetores();
    fn pantera_entrar(contexto: *mut Contexto, pilha_no_tss: *mut u64);
}

/// Exceção dentro do próprio kernel: não há como continuar com segurança.
extern "sysv64" fn falha_do_kernel(c: &Contexto) -> ! {
    let (vetor, erro, rip, endereco) = (c.vetor, c.erro, c.rip, crate::cpu::endereco_da_falha());
    panic!("exceção {vetor} no kernel, erro {erro:#x}, instrução {rip:#x}, endereço {endereco:#x}")
}

/// Instala segmentos, TSS e vetores.
///
/// # Safety
/// Só pode ser chamada uma vez, com as interrupções desligadas.
pub unsafe fn instalar() {
    let tss = TSS.0.get();
    let base = tss as u64;
    // SAFETY: nada usa estas tabelas ainda; os ponteiros são de estáticos, e as estruturas
    // seguem o formato do processador.
    unsafe {
        (*tss).emergencia = PILHA_DE_EMERGENCIA.topo();
        let gdt = &mut *GDT.0.get();
        gdt[5] = (size_of::<Tss>() as u64 - 1)
            | (base & 0xFF_FFFF) << 16
            | 0x89 << 40
            | (base >> 24 & 0xFF) << 56;
        gdt[6] = base >> 32;

        let idt = &mut *IDT.0.get();
        for (v, porta) in idt.iter_mut().enumerate() {
            let alvo = pantera_vetores as *const () as u64 + v as u64 * 16;
            let pilha = matches!(v, 2 | 8 | 18) as u64;
            // Só o vetor das chamadas pode ser acionado por um programa.
            let tipo = if v == abi::VETOR as usize { 0xEE } else { 0x8E };
            porta[0] = alvo & 0xFFFF
                | (CODIGO_KERNEL as u64) << 16
                | pilha << 32
                | tipo << 40
                | (alvo >> 16 & 0xFFFF) << 48;
            porta[1] = alvo >> 32;
        }

        let gdtr = Ponteiro { limite: size_of::<[u64; 7]>() as u16 - 1, base: GDT.0.get() as u64 };
        let idtr = Ponteiro { limite: size_of::<[[u64; 2]; 256]>() as u16 - 1, base: IDT.0.get() as u64 };
        asm!(
            "lgdt [{gdtr}]",
            "lidt [{idtr}]",
            "push {codigo}",
            "lea {t}, [rip + 2f]",
            "push {t}",
            "retfq",
            "2: mov ss, {dados:x}",
            "xor {t:e}, {t:e}",
            "mov ds, {t:e}", "mov es, {t:e}", "mov fs, {t:e}", "mov gs, {t:e}",
            "ltr {tss:x}",
            gdtr = in(reg) &gdtr,
            idtr = in(reg) &idtr,
            codigo = in(reg) CODIGO_KERNEL as u64,
            dados = in(reg) DADOS_KERNEL as u64,
            tss = in(reg) SELETOR_TSS as u64,
            t = out(reg) _,
        );
    }
}

/// Abandona a pilha do firmware e continua em `destino`.
///
/// # Safety
/// Só pode ser chamada uma vez, e nada da pilha antiga pode ser usado depois.
pub unsafe fn trocar_de_pilha(destino: extern "sysv64" fn() -> !) -> ! {
    // SAFETY: a pilha nova é exclusiva; `call` deixa o alinhamento que a função espera.
    unsafe {
        asm!("mov rsp, {p}", "xor ebp, ebp", "call {d}", "ud2",
            p = in(reg) PILHA.topo(), d = in(reg) destino, options(noreturn))
    }
}

/// Roda o programa até a próxima exceção, interrupção ou chamada.
/// Devolve `false`, sem rodar, se o contexto for impossível.
///
/// # Safety
/// `raiz` precisa ser um mapa válido com o kernel mapeado, e `raiz_kernel` o mapa do kernel.
pub unsafe fn entrar(contexto: &mut Contexto, raiz: u64, raiz_kernel: u64) -> bool {
    if !contexto.preparar() {
        return false;
    }
    // SAFETY: os dois mapas têm o kernel nos mesmos endereços. O contexto foi saneado, e as
    // interrupções só voltam a existir quando o programa começa a rodar.
    unsafe {
        crate::cpu::trocar_mapa(raiz);
        pantera_entrar(contexto, &raw mut (*TSS.0.get()).pilha_kernel);
        crate::cpu::trocar_mapa(raiz_kernel);
    }
    true
}
