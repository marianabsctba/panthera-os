//! Janela, eventos, gavetas e exportação para os programas.
use core::slice;

use abi::evento;

use crate::desenho::Quadro;
use crate::{chamar, sair};

/// Janela do programa.
pub struct Janela {
    handle: u64,
    largura: i32,
    altura: i32,
    pontos: &'static mut [u32],
}

impl Janela {
    /// Abre a janela, ou encerra o programa se o kernel negar.
    pub fn abrir(handle: u64, largura: i32, altura: i32) -> Self {
        if chamar(abi::JANELA, handle, largura as u64, altura as u64) == abi::NEGADO {
            sair(abi::saida::ERRADO);
        }
        // SAFETY: o kernel acabou de mapear a imagem, uma vez só, com este tamanho.
        let pontos = unsafe {
            slice::from_raw_parts_mut(abi::SUPERFICIE as *mut u32, (largura * altura) as usize)
        };
        Self { handle, largura, altura, pontos }
    }

    /// Desenha e mostra.
    pub fn pintar(&mut self, f: impl FnOnce(&mut Quadro)) {
        f(&mut Quadro::novo(self.pontos, self.largura, self.altura));
        chamar(abi::ATUALIZAR, self.handle, 0, 0);
    }
}

/// O que aconteceu.
#[derive(Clone, Copy, PartialEq, Eq)]
pub enum Evento {
    /// Tecla com o código de `abi::tecla` ou do caractere.
    Tecla { codigo: u32, ctrl: bool, shift: bool },
    /// Clique na posição.
    Clique(i32, i32),
    /// Rolagem, em linhas para baixo.
    Roda(i32),
    /// Hora de salvar e sair.
    Fechar,
    /// Um invasor terminou: número e se foi contido.
    Resultado(u32, bool),
    /// O prazo acabou sem novidade.
    Nada,
}

/// Espera o próximo evento por até `prazo` pulsos de 5 ms, ou para sempre com `None`.
pub fn esperar(prazo: Option<u64>) -> Evento {
    let e = esperar_bruto(prazo).unwrap_or([0; 4]);
    match e[0] {
        evento::TECLA => Evento::Tecla { codigo: e[1], ctrl: e[2] & 1 != 0, shift: e[2] & 2 != 0 },
        evento::CLIQUE => Evento::Clique(e[1] as i32, e[2] as i32),
        evento::RODA => Evento::Roda(e[1] as i32),
        evento::FECHAR => Evento::Fechar,
        evento::RESULTADO => Evento::Resultado(e[1], e[2] == 1),
        _ => Evento::Nada,
    }
}

/// Evento como o kernel o entrega.
pub fn esperar_bruto(prazo: Option<u64>) -> Option<[u32; 4]> {
    let mut e = [0u32; 4];
    let r = chamar(abi::EVENTO, e.as_mut_ptr() as u64, prazo.unwrap_or(u64::MAX), 0);
    (r == 1).then_some(e)
}

/// O que veio de uma gaveta.
pub enum Gaveta<'a> {
    /// Conteúdo, talvez vazio.
    Texto(&'a str),
    /// Alguém alterou o disco por fora.
    Adulterada,
    /// Não há disco.
    SemDisco,
}

/// Lê uma gaveta do disco cifrado.
pub fn abrir_gaveta(handle: u64, n: usize, destino: &mut [u8; abi::GAVETA]) -> Gaveta<'_> {
    match chamar(abi::ABRIR, handle, n as u64, destino.as_mut_ptr() as u64) {
        abi::NEGADO => Gaveta::SemDisco,
        abi::ADULTERADA => Gaveta::Adulterada,
        tamanho => match core::str::from_utf8(&destino[..tamanho as usize]) {
            Ok(texto) => Gaveta::Texto(texto),
            Err(_) => Gaveta::Adulterada,
        },
    }
}

/// Grava uma gaveta; `false` se não deu.
pub fn gravar_gaveta(handle: u64, n: usize, dados: &[u8]) -> bool {
    let quem = (n as u64) << 32 | dados.len() as u64;
    chamar(abi::GRAVAR, handle, quem, dados.as_ptr() as u64) != abi::NEGADO
}

/// Pede para um arquivo sair. Devolve o que contar para a pessoa.
pub fn exportar(handle: u64, tipo: u64, dados: &[u8]) -> &'static str {
    match chamar(abi::EXPORTAR, handle, tipo << 32 | dados.len() as u64, dados.as_ptr() as u64) {
        1 => "Saiu! Está na pasta Panthera OS\\Exportados, sem metadados.",
        0 => "Você disse não. Ficou tudo aqui.",
        _ => "Sem passagem para o Windows. Abra pelo ícone do Panthera OS.",
    }
}
