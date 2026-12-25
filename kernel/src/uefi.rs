//! O mínimo da interface UEFI 2.x. Todo ponteiro do firmware fica neste módulo.
use core::ffi::c_void;
use core::marker::PhantomData;
use core::ptr::{null_mut, NonNull};
use core::slice;

pub type Handle = *mut c_void;
type Status = usize;
type Reservado = *const c_void;

const SUCESSO: Status = 0;
pub const NAO_SUPORTADO: Status = 1 << 63 | 3;
const PAGINA: usize = 4096;
const PAGINAS_DO_MAPA: usize = 32;
const DADOS_DO_CARREGADOR: u32 = 2;

#[repr(C)]
pub struct TabelaSistema {
    cabecalho: [u64; 3],
    fabricante: Reservado,
    revisao: u32,
    consoles: [Reservado; 6],
    execucao: Reservado,
    boot: *const ServicosDeBoot,
    quantas: usize,
    tabelas: *const (Guid, u64),
}

#[repr(C)]
struct ServicosDeBoot {
    cabecalho: [u64; 3],
    _tpl: [Reservado; 2],
    alocar_paginas: extern "efiapi" fn(u32, u32, usize, *mut u64) -> Status,
    _liberar_paginas: Reservado,
    mapa_de_memoria:
        extern "efiapi" fn(*mut usize, *mut c_void, *mut usize, *mut usize, *mut u32) -> Status,
    _ate_exit: [Reservado; 21],
    sair: extern "efiapi" fn(Handle, usize) -> Status,
    _contador: Reservado,
    esperar: extern "efiapi" fn(usize) -> Status,
    cao_de_guarda: extern "efiapi" fn(usize, u64, usize, *const u16) -> Status,
    _ate_localizar: [Reservado; 7],
    localizar_protocolo: extern "efiapi" fn(*const Guid, *mut c_void, *mut *mut c_void) -> Status,
}

// Conferem as posições fixadas pela especificação UEFI (cabeçalho de 24 bytes + índice * 8).
const _: () = {
    use core::mem::offset_of;
    assert!(offset_of!(TabelaSistema, boot) == 96);
    assert!(offset_of!(ServicosDeBoot, alocar_paginas) == 24 + 2 * 8);
    assert!(offset_of!(ServicosDeBoot, mapa_de_memoria) == 24 + 4 * 8);
    assert!(offset_of!(ServicosDeBoot, sair) == 24 + 26 * 8);
    assert!(offset_of!(ServicosDeBoot, esperar) == 24 + 28 * 8);
    assert!(offset_of!(ServicosDeBoot, localizar_protocolo) == 24 + 37 * 8);
};

#[repr(C)]
#[derive(PartialEq, Eq)]
struct Guid(u32, u16, u16, [u8; 8]);

const GRAFICOS: Guid =
    Guid(0x9042_A9DE, 0x23DC, 0x4A38, [0x96, 0xFB, 0x7A, 0xDE, 0xD0, 0x80, 0x51, 0x6A]);

/// Tabelas de energia da máquina, na versão 2.
const ACPI: Guid = Guid(0x8868_E871, 0xE4F1, 0x11D3, [0xBC, 0x22, 0x00, 0x80, 0xC7, 0x3C, 0x88, 0x81]);

#[repr(C)]
struct Graficos {
    consultar: extern "efiapi" fn(*const Graficos, u32, *mut usize, *mut *const InfoGrafica) -> Status,
    escolher: extern "efiapi" fn(*const Graficos, u32) -> Status,
    _copiar: Reservado,
    modo: *const ModoGrafico,
}

#[repr(C)]
struct ModoGrafico {
    quantidade: u32,
    atual: u32,
    info: *const InfoGrafica,
    _tamanho_info: usize,
    base: u64,
    tamanho: usize,
}

#[repr(C)]
struct InfoGrafica {
    _versao: u32,
    largura: u32,
    altura: u32,
    formato: u32,
    _mascaras: [u32; 4],
    pixels_por_linha: u32,
}

/// Serviços do firmware. Deixa de existir quando [`Firmware::encerrar`] funciona.
pub struct Firmware {
    imagem: Handle,
    boot: &'static ServicosDeBoot,
    energia: u64,
    _so_neste_nucleo: PhantomData<*mut ()>,
}

impl Firmware {
    /// # Safety
    /// Os argumentos precisam ser os recebidos em `efi_main`, e só pode haver uma chamada.
    pub unsafe fn novo(imagem: Handle, sistema: *const TabelaSistema) -> Self {
        // SAFETY: garantido pelo chamador; a tabela vive até `encerrar`.
        let boot = unsafe { &*(*sistema).boot };
        // SAFETY: idem. O firmware diz quantas tabelas há.
        let tabelas = unsafe { slice::from_raw_parts((*sistema).tabelas, (*sistema).quantas) };
        let energia = tabelas.iter().find(|t| t.0 == ACPI).map_or(0, |t| t.1);
        // Sem isto, o firmware reinicia a máquina após cinco minutos.
        (boot.cao_de_guarda)(0, 0, 0, core::ptr::null());
        Self { imagem, boot, energia, _so_neste_nucleo: PhantomData }
    }

    /// Endereço da ficha das tabelas de energia, ou zero.
    pub fn tabelas_de_energia(&self) -> u64 {
        self.energia
    }

    pub fn esperar_ms(&self, ms: usize) {
        (self.boot.esperar)(ms * 1000);
    }

    fn alocar(&self, paginas: usize) -> Option<NonNull<u8>> {
        let mut endereco = 0;
        let s = (self.boot.alocar_paginas)(0, DADOS_DO_CARREGADOR, paginas, &mut endereco);
        if s == SUCESSO { NonNull::new(endereco as *mut u8) } else { None }
    }

    /// Reserva memória que continua do kernel depois de [`Firmware::encerrar`].
    pub fn reservar(&self, paginas: usize) -> Option<Regiao> {
        Some(Regiao { base: self.alocar(paginas)?.as_ptr() as u64, paginas })
    }

    /// Prepara o vídeo com um quadro de rascunho do tamanho da tela.
    pub fn video(&self) -> Option<Video> {
        let mut p = null_mut();
        if (self.boot.localizar_protocolo)(&GRAFICOS, null_mut(), &mut p) != SUCESSO || p.is_null() {
            return None;
        }
        // SAFETY: o firmware devolveu um protocolo gráfico válido.
        unsafe { escolher_modo(p.cast()) };
        // SAFETY: idem, e o modo não muda mais.
        let (modo, info) = unsafe {
            let modo = &*(*p.cast::<Graficos>()).modo;
            (modo, &*modo.info)
        };
        let (largura, altura) = (info.largura as usize, info.altura as usize);
        let por_linha = info.pixels_por_linha as usize;
        let necessario = por_linha.checked_mul(altura)?.checked_mul(4)?;
        let (inteira, alta) = (largura, altura);
        // Tela maior do que o sistema desenha: a imagem fica no meio.
        let (largura, altura) = (largura.min(abi::MAIOR.0 as usize), altura.min(abi::MAIOR.1 as usize));
        let desvio = (alta - altura) / 2 * por_linha + (inteira - largura) / 2;
        let inverter = match info.formato {
            0 => true,  // RGBX
            1 => false, // BGRX
            _ => return None,
        };
        let pixels = largura * altura;
        if pixels == 0 || por_linha < inteira || modo.base == 0 || necessario > modo.tamanho {
            return None;
        }
        let rascunho = self.alocar(pixels.checked_mul(4)?.div_ceil(PAGINA))?.cast::<u32>();
        // SAFETY: a região recém-alocada tem ao menos `pixels` posições e é só nossa.
        unsafe { rascunho.as_ptr().write_bytes(0, pixels) };
        let inicio = modo.base as *mut u32;
        for i in 0..por_linha * alta {
            // SAFETY: `necessario` cabe na memória de vídeo. Apaga o que o firmware deixou em volta.
            unsafe { inicio.add(i).write_volatile(0) };
        }
        // SAFETY: o desvio fica dentro da mesma área.
        let base = unsafe { inicio.add(desvio) };
        Some(Video { base, rascunho, largura, altura, por_linha, inverter })
    }

    /// Toma a máquina do firmware.
    pub fn encerrar(self) -> Result<(), Status> {
        let mapa = self.alocar(PAGINAS_DO_MAPA).ok_or(NAO_SUPORTADO)?;
        let mut status = NAO_SUPORTADO;
        // O mapa pode mudar entre as duas chamadas; a especificação manda tentar de novo.
        for _ in 0..4 {
            let (mut tamanho, mut chave) = (PAGINAS_DO_MAPA * PAGINA, 0);
            let (mut tamanho_item, mut versao) = (0, 0);
            status = (self.boot.mapa_de_memoria)(
                &mut tamanho,
                mapa.as_ptr().cast(),
                &mut chave,
                &mut tamanho_item,
                &mut versao,
            );
            if status != SUCESSO {
                break;
            }
            status = (self.boot.sair)(self.imagem, chave);
            if status == SUCESSO {
                return Ok(());
            }
        }
        Err(status)
    }
}

/// Escolhe o maior modo que o sistema sabe desenhar, se o atual for grande demais.
///
/// # Safety
/// `g` precisa ser o protocolo gráfico do firmware, ainda no comando.
unsafe fn escolher_modo(g: *const Graficos) {
    // SAFETY: garantido pelo chamador.
    let (g, modo) = unsafe { (&*g, &*(*g).modo) };
    // SAFETY: idem.
    let info = unsafe { &*modo.info };
    if (info.largura, info.altura) <= abi::MAIOR && info.altura <= abi::MAIOR.1 && info.formato < 2 {
        return;
    }
    let mut melhor = None;
    for n in 0..modo.quantidade {
        let (mut tamanho, mut info) = (0, core::ptr::null());
        if (g.consultar)(g, n, &mut tamanho, &mut info) != SUCESSO || info.is_null() {
            continue;
        }
        // SAFETY: o firmware acabou de preencher a ficha deste modo.
        let i = unsafe { &*info };
        let cabe = i.largura <= abi::MAIOR.0 && i.altura <= abi::MAIOR.1 && i.largura >= 1024 && i.altura >= 700;
        let area = i.largura as u64 * i.altura as u64;
        if cabe && i.formato < 2 && melhor.is_none_or(|(a, _)| area > a) {
            melhor = Some((area, n));
        }
    }
    if let Some((_, n)) = melhor.filter(|m| m.1 != modo.atual) {
        (g.escolher)(g, n);
    }
}

/// Trecho de memória física entregue ao kernel.
pub struct Regiao {
    pub base: u64,
    pub paginas: usize,
}

/// Memória de vídeo e o quadro onde a imagem é montada antes de aparecer.
pub struct Video {
    base: *mut u32,
    rascunho: NonNull<u32>,
    largura: usize,
    altura: usize,
    por_linha: usize,
    inverter: bool,
}

impl Video {
    pub fn tamanho(&self) -> (usize, usize) {
        (self.largura, self.altura)
    }

    /// Trechos de memória que o kernel precisa mapear: tela e rascunho, com tamanho em bytes.
    pub fn memoria(&self) -> [(u64, usize); 2] {
        [
            (self.base as u64, self.por_linha * self.altura * 4),
            (self.rascunho.as_ptr() as u64, self.largura * self.altura * 4),
        ]
    }

    /// Outra mão na mesma tela, para mostrar uma pane.
    ///
    /// # Safety
    /// Só pode ser usada quando o dono original não for mais rodar.
    pub unsafe fn copia(&self) -> Self {
        Self { ..*self }
    }

    /// Quadro de rascunho, em 0xRRGGBB.
    pub fn quadro(&mut self) -> &mut [u32] {
        // SAFETY: `video` alocou e zerou esta região; `&mut self` impede outro acesso.
        unsafe { slice::from_raw_parts_mut(self.rascunho.as_ptr(), self.largura * self.altura) }
    }

    /// Mostra um pedaço de linha. O que passar da tela é ignorado.
    pub fn mostrar_linha(&mut self, x: usize, y: usize, pontos: &[u32]) {
        if y >= self.altura || x >= self.largura {
            return;
        }
        let pontos = &pontos[..pontos.len().min(self.largura - x)];
        // SAFETY: a posição está dentro da tela, conferida em `video`.
        let destino = unsafe { self.base.add(y * self.por_linha + x) };
        if !self.inverter {
            // SAFETY: `pontos` cabe no resto da linha, e a memória de vídeo não é de mais ninguém.
            unsafe { destino.copy_from_nonoverlapping(pontos.as_ptr(), pontos.len()) };
            return;
        }
        for (i, c) in pontos.iter().enumerate() {
            // SAFETY: idem.
            unsafe { destino.add(i).write_volatile(c.swap_bytes() >> 8) };
        }
    }

    /// Copia o rascunho para a tela.
    pub fn mostrar(&mut self) {
        let (base, por_linha, largura) = (self.base, self.por_linha, self.largura);
        let inverter = self.inverter;
        for (y, linha) in self.quadro().chunks_exact(largura).enumerate() {
            // SAFETY: `video` conferiu que `por_linha * altura` cabe na memória de vídeo.
            let destino = unsafe { base.add(y * por_linha) };
            if !inverter {
                // SAFETY: a linha inteira cabe, e a memória de vídeo não é de mais ninguém.
                unsafe { destino.copy_from_nonoverlapping(linha.as_ptr(), largura) };
                continue;
            }
            for (x, c) in linha.iter().enumerate() {
                // SAFETY: idem.
                unsafe { destino.add(x).write_volatile(c.swap_bytes() >> 8) };
            }
        }
    }
}
