//! Abre os dados do pendrive quando não há Windows por perto: mostra a frase na primeira vez e a
//! pede nas outras. Tudo acontece no kernel, antes de qualquer programa existir.
use core::fmt::Write;

use abi::{evento, tecla};
use gaveta::{Disco, Falha, Gavetas, SETOR};
use nucleo::Entropia;
use pendrive::frase::{Digitada, Frase, LETRAS, PALAVRA};
use pendrive::tranca::{self, Estado, Tranca};
use pendrive::{DADOS, EXPORTADOS, GAVETAS};
use teclado::Leiaute;

use crate::cenario::Frase as Texto;
use crate::cpu::EntropiaCpu;
use crate::disco::{Armazem, Fatia};
use crate::entrada::Entrada;
use crate::relogio::esperar_us;
use crate::serial::Serial;
use crate::tela::Tela;
use crate::uefi::Video;
use crate::xhci;

/// Setores de ruído gravados de cada vez.
const LOTE: usize = xhci::LOTE;

pub struct Aberto {
    pub gavetas: Gavetas<Armazem>,
    pub exportados: Fatia,
}

struct Cofre<'a> {
    video: &'a mut Video,
    entrada: &'a mut Entrada,
    /// Teclas que chegaram e ainda não foram lidas.
    fila: [u32; 32],
    na_fila: usize,
}

/// Procura o pendrive do sistema e tenta abri-lo com a pessoa. `None` se não houver pendrive ou se
/// ela preferir entrar sem os dados.
pub fn abrir(video: &mut Video, entrada: &mut Entrada) -> Option<Aberto> {
    let (pendrive, _) = xhci::pendrives()
        .filter(|(_, setores)| *setores >= pendrive::TOTAL)
        .find(|(p, _)| pendrive::e_nosso(&mut Fatia::inteira(*p)) == Ok(true))?;
    let _ = writeln!(Serial, "COFRE: pendrive da pantera encontrado");
    let mut dados = Fatia::nova(pendrive, DADOS.inicio, DADOS.setores);
    let mut c = Cofre { video, entrada, fila: [0; 32], na_fila: 0 };
    let chave = match tranca::olhar(&mut dados) {
        Ok(Estado::Novo) => c.criar(&mut dados)?,
        Ok(Estado::Fechado(t)) => c.pedir(&t)?,
        Ok(Estado::Estragado) => {
            c.recusar(&["A tranca deste pendrive estragou ou foi alterada.", "Não mexi em nada, e não vou criar outra por cima."]);
            return None;
        }
        Err(_) => {
            c.recusar(&["O pendrive parou de responder.", "Tire, coloque de novo e ligue outra vez."]);
            return None;
        }
    };
    let area = Fatia::nova(pendrive, DADOS.inicio + GAVETAS, gaveta::SETORES).lembrar();
    c.aviso("Abrindo as gavetas...");
    match Gavetas::abrir(Armazem::Usb(area), &chave, &mut EntropiaCpu::nova()) {
        Ok(gavetas) => {
            let _ = writeln!(Serial, "COFRE: aberto");
            Some(Aberto { gavetas, exportados: Fatia::nova(pendrive, EXPORTADOS.inicio, EXPORTADOS.setores).lembrar() })
        }
        Err(e) => {
            let _ = writeln!(Serial, "COFRE: as gavetas não abriram: {e:?}");
            c.recusar(&["A frase está certa, mas os dados não abriram.", "O disco foi alterado ou estragou. Não mexi em nada."]);
            None
        }
    }
}

impl Cofre<'_> {
    fn tela(&mut self) -> Tela<'_> {
        let (largura, altura) = self.video.tamanho();
        Tela::nova(self.video.quadro(), largura, altura)
    }

    fn cena(&mut self, titulo: &str, linhas: &[(&str, bool)]) {
        let mut t = self.tela();
        t.cena(titulo);
        t.marca(0);
        for (i, (texto, forte)) in linhas.iter().enumerate() {
            t.escrever(i, texto, *forte);
        }
        self.video.mostrar();
    }

    fn linha(&mut self, n: usize, texto: &str, forte: bool) {
        self.tela().escrever(n, texto, forte);
        self.video.mostrar();
    }

    fn aviso(&mut self, texto: &str) {
        self.linha(6, texto, false);
    }

    fn tecla(&mut self) -> u32 {
        while !self.tem_tecla() {
            esperar_us(5000);
        }
        let t = self.fila[0];
        self.fila.copy_within(1.., 0);
        self.na_fila -= 1;
        t
    }

    /// Guarda tudo que foi digitado, para quem digita rápido não perder letra.
    fn tem_tecla(&mut self) -> bool {
        self.entrada.colher(|e| {
            if e[0] == evento::TECLA && e[2] & 1 == 0 && self.na_fila < self.fila.len() {
                self.fila[self.na_fila] = e[1];
                self.na_fila += 1;
            }
        });
        self.na_fila > 0
    }

    /// Espera uma destas teclas.
    fn uma_de(&mut self, quais: &[u32]) -> u32 {
        loop {
            let t = self.tecla();
            if quais.contains(&t) {
                return t;
            }
        }
    }

    fn recusar(&mut self, motivo: &[&str; 2]) {
        let _ = writeln!(Serial, "COFRE: {}", motivo[0]);
        self.cena("Não consegui abrir os seus dados.", &[(motivo[0], false), (motivo[1], false), ("", false), ("Enter: entrar assim mesmo, sem salvar nada.", true)]);
        self.uma_de(&[tecla::ENTER]);
    }

    /// Lê uma frase inteira. `None` se a pessoa apertar Esc.
    fn digitar(&mut self) -> Option<Frase> {
        let (mut d, mut mostra) = (Digitada::default(), false);
        loop {
            // Mostra as palavras separadas, como estão no papel.
            let (letras, mut campo) = (d.letras(), Texto::<48>::nova());
            for i in 0..LETRAS {
                if i > 0 && i % PALAVRA == 0 {
                    let _ = campo.write_char(' ');
                }
                let c = match letras.as_bytes().get(i) {
                    Some(b) if mostra => *b as char,
                    Some(_) => '*',
                    None => '_',
                };
                let _ = campo.write_char(c);
            }
            if !self.tem_tecla() {
                self.linha(2, campo.texto(), true);
            }
            match self.tecla() {
                tecla::ESC => {
                    d.limpar();
                    return None;
                }
                tecla::TAB => mostra = !mostra,
                tecla::APAGAR => d.voltar(),
                tecla::ENTER => match d.pronta() {
                    Some(f) => {
                        d.limpar();
                        return Some(f);
                    }
                    None => self.aviso("Ainda faltam letras."),
                },
                t => char::from_u32(t).into_iter().for_each(|c| d.por(c)),
            }
        }
    }

    fn pedir(&mut self, t: &Tranca) -> Option<[u8; 32]> {
        self.entrada.trocar_leiaute(leiaute(t.leiaute()));
        self.cena(
            "Quem é? Prove.",
            &[
                ("Digite as quatro palavras da sua frase:", false),
                ("", false),
                ("", true),
                ("", false),
                ("Tab: mostrar as letras.   Enter: abrir.", false),
                ("Esc: entrar sem os dados, e sem salvar nada.", false),
            ],
        );
        loop {
            let mut frase = self.digitar()?;
            self.aviso("Conferindo...");
            let chave = t.abrir(&frase);
            frase.apagar();
            if chave.is_some() {
                return chave;
            }
            let _ = writeln!(Serial, "COFRE: frase errada");
            self.aviso("Essa frase não abre. Confira letra por letra.");
        }
    }

    fn criar(&mut self, dados: &mut Fatia) -> Option<[u8; 32]> {
        let t = |c: char| c as u32;
        self.cena(
            "Prazer. Este pendrive agora é seu.",
            &[
                ("Qual é o seu teclado?", false),
                ("1  Brasileiro, com Ç", true),
                ("2  Americano, com acentos", true),
                ("3  Americano comum", true),
                ("", false),
                ("Esc: só olhar, sem salvar nada.", false),
            ],
        );
        let qual = self.uma_de(&[t('1'), t('2'), t('3'), tecla::ESC]);
        if qual == tecla::ESC {
            return None;
        }
        let leiaute_escolhido = (qual - t('1')) as u8;
        self.entrada.trocar_leiaute(leiaute(leiaute_escolhido));
        let Some(mut frase) = Frase::sortear(&mut EntropiaCpu::nova()) else {
            self.recusar(&["Este computador não tem gerador de números aleatórios.", "Sem ele, a sua frase poderia ser adivinhada."]);
            return None;
        };
        loop {
            let mut pares = [Texto::<48>::nova(), Texto::<48>::nova()];
            for (i, p) in frase.palavras().enumerate() {
                let _ = write!(pares[i / 2], "{p}   ");
            }
            self.cena(
                "Esta frase é a sua chave.",
                &[
                    (pares[0].texto(), true),
                    (pares[1].texto(), true),
                    ("", false),
                    ("Anote em papel e guarde longe do pendrive.", false),
                    ("Sem ela, os dados se perdem. Nem eu consigo abrir.", false),
                    ("", false),
                    ("Enter: já anotei.", true),
                ],
            );
            self.uma_de(&[tecla::ENTER]);
            self.cena(
                "Agora confira o que anotou.",
                &[
                    ("Digite as quatro palavras do papel:", false),
                    ("", false),
                    ("", true),
                    ("", false),
                    ("Tab: mostrar as letras.   Enter: conferir.", false),
                    ("Esc: ver a frase de novo.", false),
                ],
            );
            let certa = loop {
                match self.digitar() {
                    Some(f) if f == frase => break true,
                    Some(_) => self.aviso("Não é igual. Confira o papel letra por letra."),
                    None => break false,
                }
            };
            if certa {
                break;
            }
        }
        let chave = self.preparar(dados, &frase, leiaute_escolhido);
        frase.apagar();
        if let Err(e) = &chave {
            let _ = writeln!(Serial, "COFRE: não preparei o pendrive: {e:?}");
            self.recusar(&["O pendrive recusou a gravação.", "Ele pode estar protegido, com defeito ou cheio de manias."]);
        }
        chave.ok()
    }

    /// Enche a área das gravações de ruído e só então põe a tranca: se faltar luz antes, o
    /// pendrive continua novo.
    fn preparar(&mut self, dados: &mut Fatia, frase: &Frase, leiaute: u8) -> Result<[u8; 32], Falha> {
        let mut entropia = EntropiaCpu::nova();
        let mut ruido = [0; LOTE * SETOR];
        let (inicio, fim) = (gaveta::SETORES_DAS_GAVETAS, gaveta::SETORES);
        let mut dito = u32::MAX;
        for n in (inicio..fim).step_by(LOTE) {
            for p in ruido.as_chunks_mut::<16>().0 {
                *p = entropia.sortear().ok_or(Falha::SemEntropia)?.to_le_bytes();
            }
            let quantos = (fim - n).min(LOTE as u32) as usize;
            dados.gravar_varios(GAVETAS + n, &ruido[..quantos * SETOR])?;
            let parte = (n - inicio) * 20 / (fim - inicio) * 5;
            if parte != dito {
                dito = parte;
                let mut t = Texto::<48>::nova();
                let _ = write!(t, "Preparando o pendrive... {parte}%");
                self.aviso(t.texto());
            }
        }
        dados.confirmar()?;
        tranca::criar(dados, frase, leiaute, &mut entropia)
    }
}

fn leiaute(n: u8) -> Leiaute {
    match n {
        1 => Leiaute::Internacional,
        2 => Leiaute::Americano,
        _ => Leiaute::Abnt2,
    }
}
