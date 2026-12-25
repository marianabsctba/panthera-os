//! Kernel do Panthera OS: boot UEFI, tela e verificação do núcleo de segurança.
#![no_std]
#![no_main]

mod cpu;
mod humor;
mod provas;
mod serial;
mod tela;
mod uefi;

use core::fmt::Write;
use core::panic::PanicInfo;

use serial::Serial;
use tela::Tela;

const QUADROS_DE_BRILHO: usize = 48;

#[no_mangle]
extern "efiapi" fn efi_main(imagem: uefi::Handle, sistema: *const uefi::TabelaSistema) -> usize {
    let mut serial = Serial::iniciar();
    let _ = writeln!(serial, "\nPanthera OS {}\nPowered by Mariana BS", env!("CARGO_PKG_VERSION"));

    // SAFETY: o firmware chama `efi_main` uma única vez, com ponteiros válidos.
    let firmware = unsafe { uefi::Firmware::novo(imagem, sistema) };
    let Some(mut video) = firmware.video() else {
        let _ = writeln!(serial, "ERRO: vídeo não suportado");
        return uefi::NAO_SUPORTADO;
    };

    let (largura, altura) = video.tamanho();
    let _ = writeln!(serial, "vídeo: {largura}x{altura}");
    let mut tela = Tela::nova(video.quadro(), largura, altura);
    let frase = humor::frase();
    let _ = writeln!(serial, "{frase}");
    tela.cena(frase);
    for i in 0..QUADROS_DE_BRILHO {
        tela.marca(i * 2000 / QUADROS_DE_BRILHO);
        video.mostrar();
        tela = Tela::nova(video.quadro(), largura, altura);
        firmware.esperar_ms(25);
    }

    if firmware.encerrar().is_err() {
        let _ = writeln!(serial, "ERRO: o firmware não entregou a máquina");
        cpu::parar();
    }

    // Daqui em diante nenhum código do firmware é chamado.
    tela.linha(0, "Firmware: dispensado por justa causa", true);
    let _ = writeln!(serial, "[ok] Firmware: dispensado por justa causa");
    let mut tudo_certo = true;
    for (i, (texto, passou)) in provas::executar().into_iter().enumerate() {
        tudo_certo &= passou;
        tela.linha(i + 1, texto, passou);
        let _ = writeln!(serial, "[{}] {texto}", if passou { "ok" } else { "FALHOU" });
    }
    video.mostrar();
    if provas::bastidores(&mut serial).is_err() {
        tudo_certo = false;
        let _ = writeln!(serial, "[FALHOU] A demonstração da miragem não terminou");
    }
    let _ = writeln!(serial, "{}", if tudo_certo { "BOOT: OK" } else { "BOOT: FALHOU" });
    cpu::parar()
}

#[panic_handler]
fn panico(info: &PanicInfo) -> ! {
    let _ = writeln!(Serial::iniciar(), "PÂNICO: a pantera tropeçou, e a culpa é do kernel.\n{info}");
    cpu::parar()
}
