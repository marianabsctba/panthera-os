//! Janela, eventos, gavetas e exportação para os programas.
use core::slice;

use abi::evento;

use crate::desenho::{Quadro, Ret};
use crate::{chamar, sair};

/// Janela do programa.
pub struct Janela {
    handle: u64,
    largura: i32,
    altura: i32,
    pontos: &'static mut [u32],
    mouse: (i32, i32),
    apertado: bool,
    /// Áreas que reagem ao mouse, do último desenho.
    botoes: ([Ret; 48], usize),
}

fn par((l, a): (i32, i32)) -> u64 {
    (l as u64) << 32 | a as u64
}

impl Janela {
    /// Abre a janela, ou encerra o programa se o kernel negar. Com o menor tamanho igual ao
    /// inicial, ela não muda de tamanho.
    pub fn abrir(handle: u64, tamanho: (i32, i32), menor: (i32, i32)) -> Self {
        if chamar(abi::JANELA, handle, par(tamanho), par(menor)) == abi::NEGADO {
            sair(abi::saida::ERRADO);
        }
        let quantos = abi::LINHA * abi::MAIOR.1 as usize;
        // SAFETY: o kernel acabou de mapear a imagem, uma vez só, com o tamanho da maior janela.
        let pontos = unsafe { slice::from_raw_parts_mut(abi::SUPERFICIE as *mut u32, quantos) };
        let (largura, altura) = tamanho;
        Self { handle, largura, altura, pontos, mouse: (-1, -1), apertado: false, botoes: ([Ret::default(); 48], 0) }
    }

    /// Largura e altura.
    pub fn tamanho(&self) -> (i32, i32) {
        (self.largura, self.altura)
    }

    /// Desenha e mostra.
    pub fn pintar(&mut self, f: impl FnOnce(&mut Quadro)) {
        let mut q = Quadro::novo(self.pontos, abi::LINHA as i32, self.largura, self.altura).com_mouse(self.mouse);
        f(&mut q);
        self.botoes = q.botoes();
        chamar(abi::ATUALIZAR, self.handle, par((self.largura, self.altura)), 0);
    }

    fn sobre(&self) -> Option<usize> {
        self.botoes.0[..self.botoes.1].iter().rposition(|b| b.contem(self.mouse.0, self.mouse.1))
    }

    /// Espera o próximo evento por até `prazo` pulsos de 5 ms, ou para sempre com `None`.
    pub fn esperar(&mut self, prazo: Option<u64>) -> Evento {
        loop {
            let e = esperar_bruto(prazo).unwrap_or([0; 4]);
            return match e[0] {
                evento::TECLA => Evento::Tecla { codigo: e[1], ctrl: e[2] & 1 != 0, shift: e[2] & 2 != 0 },
                evento::CLIQUE => Evento::Clique { x: e[1] as i32, y: e[2] as i32, duplo: e[3] == 2 },
                evento::MOVEU => {
                    let (antes, apertado) = (self.sobre(), e[3] == 1);
                    self.mouse = (e[1] as i32, e[2] as i32);
                    let soltou = self.apertado && !apertado;
                    self.apertado = apertado;
                    if apertado {
                        return Evento::Arrasto(self.mouse.0, self.mouse.1);
                    }
                    if !soltou && antes == self.sobre() {
                        continue;
                    }
                    Evento::Redesenhar
                }
                evento::TAMANHO => {
                    (self.largura, self.altura) = (e[1] as i32, e[2] as i32);
                    Evento::Redesenhar
                }
                evento::RODA => Evento::Roda(e[1] as i32),
                evento::FECHAR => Evento::Fechar,
                evento::RESULTADO => Evento::Resultado(e[1], e[2]),
                evento::ALERTA => Evento::Alerta,
                evento::COMANDO => Evento::Comando(e[1]),
                _ => Evento::Nada,
            };
        }
    }
}

/// O que aconteceu.
#[derive(Clone, Copy, PartialEq, Eq)]
pub enum Evento {
    /// Tecla com o código de `abi::tecla` ou do caractere.
    Tecla { codigo: u32, ctrl: bool, shift: bool },
    /// Clique na posição.
    Clique { x: i32, y: i32, duplo: bool },
    /// Mouse arrastado com o botão apertado.
    Arrasto(i32, i32),
    /// Rolagem, em linhas para baixo.
    Roda(i32),
    /// Hora de salvar e sair.
    Fechar,
    /// Um invasor terminou: número e 1 se foi contido, 2 se nem pôde ser solto.
    Resultado(u32, u32),
    /// O Vigia tem novidade.
    Alerta,
    /// O comando terminou.
    Comando(u32),
    /// Mudou só a aparência.
    Redesenhar,
    /// O prazo acabou sem novidade.
    Nada,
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

/// Consulta o Vigia e devolve os campos, um por linha. Vazio se não houver nada.
pub fn consultar(handle: u64, pergunta: u64, destino: &mut [u8; abi::FICHA]) -> &str {
    let n = chamar(abi::VIGIAR, handle, pergunta, destino.as_mut_ptr() as u64);
    destino.get(..n as usize).and_then(|b| core::str::from_utf8(b).ok()).unwrap_or("")
}
