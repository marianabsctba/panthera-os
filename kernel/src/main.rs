//! Kernel do Panthera OS: boot UEFI, isolamento de memória, processos e tela.
#![no_std]
#![no_main]

mod cenario;
mod cofre;
mod comando;
mod cpu;
mod descritores;
mod disco;
mod energia;
mod entrada;
mod gravacao;
mod humor;
mod imagem;
mod memoria;
mod mesa;
mod pci;
mod processo;
mod provas;
mod relogio;
mod saida;
mod serial;
mod som;
mod tela;
mod uefi;
mod visita;
mod xhci;

use core::cell::UnsafeCell;
use core::fmt::Write;
use core::panic::PanicInfo;

use cpu::EntropiaCpu;
use disco::{Armazem, Ide, Unidade};
use energia::Botao;
use entrada::Entrada;
use gaveta::{Falha, Gavetas};
use memoria::{Mapa, Permissao, Quadros};
use processo::Sistema;
use relogio::Relogio;
use saida::Saida;
use serial::{Passagem, Serial};
use teclado::Leiaute;
use tela::Tela;
use uefi::{Regiao, Video};

const QUADROS_DE_BRILHO: usize = 48;
/// Tempo para ler o relatório antes de a área de trabalho abrir.
const SEGUNDOS_DE_RELATORIO: usize = 2;

/// O que o firmware entrega ao kernel, guardado enquanto a pilha muda.
struct Partida(UnsafeCell<Option<(Video, Regiao, Option<Botao>)>>);
// SAFETY: escrita uma vez em `efi_main` e retirada uma vez em `principal`, no mesmo processador.
unsafe impl Sync for Partida {}
static PARTIDA: Partida = Partida(UnsafeCell::new(None));

/// A tela, guardada para o aviso de pane.
struct Pane(UnsafeCell<Option<Video>>);
// SAFETY: escrita uma vez em `efi_main` e retirada só em `panico`, no mesmo processador.
unsafe impl Sync for Pane {}
static PANE: Pane = Pane(UnsafeCell::new(None));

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
    let Some(reserva) = firmware.reservar(memoria::QUADROS) else {
        let _ = writeln!(serial, "ERRO: memória insuficiente");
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

    relogio::medir(|| firmware.esperar_ms(10));
    // SAFETY: o endereço veio do firmware, e a memória dele ainda está mapeada.
    let botao = unsafe { energia::procurar(firmware.tabelas_de_energia()) };
    let _ = writeln!(serial, "energia: {}", if botao.is_some() { "sei desligar" } else { "só no botão" });

    if firmware.encerrar().is_err() {
        let _ = writeln!(serial, "ERRO: o firmware não entregou a máquina");
        cpu::parar();
    }
    cpu::desligar_interrupcoes();
    // Daqui em diante nenhum código do firmware é chamado, nem a pilha dele é usada.
    // SAFETY: único acesso até `principal` retirar o valor; a troca acontece uma vez só.
    unsafe {
        *PANE.0.get() = Some(video.copia());
        *PARTIDA.0.get() = Some((video, reserva, botao));
        descritores::trocar_de_pilha(principal)
    }
}

extern "sysv64" fn principal() -> ! {
    // SAFETY: `efi_main` já terminou de escrever e não volta a rodar.
    let (mut video, reserva, botao) = unsafe { (*PARTIDA.0.get()).take() }.expect("partida vazia");
    // SAFETY: única chamada, com as interrupções desligadas.
    unsafe { descritores::instalar() };

    let mut sistema = isolar(&video, reserva);
    let mut ok = Relatorio { video: &mut video, linha: 0, tudo_certo: true };
    ok.linha(true, "Firmware: dispensado por justa causa", "");

    let provas = provas::executar();
    for (texto, passou) in provas {
        let _ = writeln!(Serial, "[{}] {texto}", if passou { "ok" } else { "FALHOU" });
    }
    ok.linha(
        provas.iter().all(|(_, passou)| *passou),
        "Núcleo: 5 golpes ensaiados, 5 vexames",
        "O núcleo de segurança falhou nas provas",
    );

    if let Some(falha) = option_env!("PANTHERA_FALHA") {
        provocar(falha);
    }

    match cenario::executar(&mut sistema) {
        Ok(r) => {
            ok.linha(r.memoria, "Memória: cada um no seu quadrado", "O isolamento de memória falhou");
            ok.linha(r.honestos, "Honestos: trabalharam em paz no meio do caos", "Um programa honesto foi afetado");
            ok.linha(r.invasores, "Invasores: 20 entraram, nenhum levou nada", "Um invasor não foi contido");
            ok.linha(r.vigia, "Vigia: viu os 20, sem acusar um inocente", "O Vigia errou a conta");
            ok.linha(r.miragem, "Miragem: dois deles ainda acham que venceram", "A miragem não funcionou");
        }
        Err(motivo) => ok.linha(false, "", motivo),
    }
    let tudo_certo = ok.tudo_certo;
    let _ = writeln!(Serial, "{}", if tudo_certo { "BOOT: OK" } else { "BOOT: FALHOU" });

    if !tudo_certo {
        // Usar o sistema com uma proteção quebrada seria pior do que não usar.
        cpu::parar();
    }

    let (passagem, chave, leiaute) = match Passagem::abrir() {
        Some((p, a)) => (Some(p), Some(a.chave), a.leiaute),
        None => (None, None, Leiaute::Abnt2),
    };
    xhci::ligar();
    let mut entrada = Entrada::nova(leiaute, video.tamanho());
    // Só procura os discos emprestados pelo Windows se houver Windows: nunca os da máquina.
    let disco = if passagem.is_some() { Ide::procurar(Unidade::Gavetas, gaveta::SETORES) } else { None };
    let visitas = if passagem.is_some() { Ide::procurar(Unidade::Visitas, mesa::SETORES_DE_VISITA) } else { None };
    let placa = som::Placa::procurar();
    let achou = |a| if a { "sim" } else { "não" };
    let _ = writeln!(Serial, "passagem: {}, disco: {}, visitas: {}, som: {}", achou(passagem.is_some()), achou(disco.is_some()), achou(visitas.is_some()), achou(placa.is_some()));
    for _ in 0..SEGUNDOS_DE_RELATORIO * 100 {
        relogio::esperar_10_ms();
    }
    let (gavetas, saida) = match (passagem, chave, disco) {
        (Some(p), Some(chave), Some(disco)) => {
            (Gavetas::abrir(Armazem::Ide(disco), &chave, &mut EntropiaCpu::nova()), Saida::Windows(p))
        }
        (Some(p), ..) => (Err(Falha::Disco), Saida::Windows(p)),
        // Sem o Windows, os dados e os arquivos ficam no pendrive.
        (None, ..) => match cofre::abrir(&mut video, &mut entrada) {
            Some(a) => (Ok(a.gavetas), Saida::Pendrive(a.exportados)),
            None => (Err(Falha::Disco), Saida::Nenhuma),
        },
    };
    let erro = sistema.abrir_mesa(video, entrada, gavetas, saida, visitas, placa, botao);
    panic!("a área de trabalho não abriu: {erro:?}")
}

// O texto da tela cita este número.
const _: () = assert!(cenario::INVASORES == 20);

/// Troca as tabelas do firmware pelas do kernel e liga as proteções do processador.
fn isolar(video: &Video, reserva: Regiao) -> Sistema {
    let (base, tamanho) = (reserva.base, reserva.paginas * memoria::PAGINA);
    // SAFETY: a reserva foi alocada para isto, e o firmware deixou toda a memória em identidade.
    let mut quadros = unsafe { Quadros::novos(reserva) };
    let mut mapa = Mapa::novo(&mut quadros).expect("sem memória para o mapa");
    imagem::mapear(&mut mapa, &mut quadros).expect("imagem do kernel");
    mapa.mapear_kernel(&mut quadros, base, tamanho, Permissao::Escrita).expect("reserva");
    for ((inicio, tamanho), permissao) in video.memoria().into_iter().zip([Permissao::Video, Permissao::Escrita]) {
        mapa.mapear_kernel(&mut quadros, inicio, tamanho, permissao).expect("vídeo");
    }
    mapa.mapear_kernel(&mut quadros, relogio::pagina(), memoria::PAGINA, Permissao::Dispositivo)
        .expect("relógio");
    let controladores = xhci::mapear(&mut mapa, &mut quadros);
    let _ = writeln!(Serial, "USB: {controladores} controlador(es)");

    // SAFETY: o mapa inclui código, dados, pilhas, reserva, vídeo e relógio.
    let p = unsafe { cpu::ativar(mapa.raiz()) }.unwrap_or_else(|motivo| panic!("{motivo}"));
    let sim = |b| if b { "sim" } else { "NÃO, este processador não tem" };
    let _ = writeln!(Serial, "memória: SMEP {}, SMAP {}, UMIP {}", sim(p.smep), sim(p.smap), sim(p.umip));
    // SAFETY: a página do relógio acabou de ser mapeada, e esta é a única chamada.
    let relogio = unsafe { Relogio::iniciar(descritores::VETOR_RELOGIO, descritores::VETOR_ESPURIO) };
    Sistema::novo(mapa, quadros, relogio)
}

struct Relatorio<'a> {
    video: &'a mut Video,
    linha: usize,
    tudo_certo: bool,
}

impl Relatorio<'_> {
    /// Mostra um resultado na tela e no diário.
    fn linha(&mut self, passou: bool, certo: &str, errado: &str) {
        let texto = if passou { certo } else { errado };
        let (largura, altura) = self.video.tamanho();
        Tela::nova(self.video.quadro(), largura, altura).linha(self.linha, texto, passou);
        self.video.mostrar();
        self.linha += 1;
        self.tudo_certo &= passou;
        let _ = writeln!(Serial, "[{}] {texto}", if passou { "ok" } else { "FALHOU" });
    }
}

/// Quebra o kernel de propósito, para testar as proteções contra os erros dele mesmo.
/// Só existe quando compilado com a variável `PANTHERA_FALHA`.
fn provocar(falha: &str) {
    #[allow(unconditional_recursion)]
    #[inline(never)]
    fn afundar(n: u64) -> u64 {
        let peso = core::hint::black_box([n; 64]);
        afundar(peso[0] + 1) + peso[1]
    }
    let codigo = provocar as *const () as *mut u8;
    // SAFETY: nenhuma; o objetivo é justamente provocar a exceção.
    unsafe {
        match falha {
            "codigo" => codigo.write_volatile(0xC3),
            "nulo" => core::arch::asm!("mov al, [{}]", in(reg) 0u64, out("al") _),
            "dados" => core::arch::asm!("call {}", in(reg) PARTIDA.0.get()),
            "pilha" => {
                core::hint::black_box(afundar(0));
            }
            _ => panic!("falha desconhecida"),
        }
    }
}

#[panic_handler]
fn panico(info: &PanicInfo) -> ! {
    let _ = writeln!(Serial::iniciar(), "PÂNICO: a pantera tropeçou, e a culpa é do kernel.\n{info}");
    // SAFETY: só este caminho usa a cópia. Quem usava a tela parou aqui, e uma pane dentro da pane
    // já encontra o lugar vazio.
    if let Some(mut video) = unsafe { (*PANE.0.get()).take() } {
        let (largura, altura) = video.tamanho();
        let mut t = Tela::nova(video.quadro(), largura, altura);
        t.cena("O sistema parou por um erro dele mesmo.");
        t.marca(0);
        t.escrever(0, "O que já estava salvo continua salvo.", false);
        t.escrever(1, "Desligue no botão e ligue de novo.", false);
        let motivo = cenario::Frase::<240>::de(format_args!("{info}"));
        let mut linhas = [cenario::Frase::<128>::nova(); 5];
        for (i, c) in motivo.texto().chars().enumerate() {
            let _ = linhas[i / 48].write_char(if c == '\n' { ' ' } else { c });
        }
        for (i, l) in linhas.iter().enumerate() {
            t.escrever(3 + i, l.texto(), false);
        }
        video.mostrar();
    }
    cpu::parar()
}
