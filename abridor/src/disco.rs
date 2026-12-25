//! Disco virtual que leva arquivos para dentro, um por vez, pelo protocolo NBD.
//!
//! Só aceita uma conexão, vinda deste computador, e recusa qualquer gravação.
use std::io::{self, Read, Write};
use std::net::{Ipv4Addr, TcpListener, TcpStream};
use std::sync::{Arc, Mutex};
use std::thread;

const SETOR: usize = 512;
/// A apresentação ocupa o primeiro bloco; o conteúdo começa no segundo.
const BLOCO: usize = 16 * SETOR;
pub const MAIOR: usize = vigia::exame::MAIOR;
const TAMANHO: u64 = (BLOCO + MAIOR) as u64;

#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub enum Carga {
    Arquivo,
    Regras,
}

/// O que está no disco agora.
#[derive(Default)]
pub struct Conteudo {
    apresentacao: Vec<u8>,
    dados: Vec<u8>,
}

impl Conteudo {
    /// `tamanho` é o verdadeiro; arquivo grande demais vai sem os dados.
    pub fn novo(carga: Carga, numero: u64, nome: &str, tamanho: u64, dados: Vec<u8>) -> Self {
        let mut fim = nome.len().min(200);
        while !nome.is_char_boundary(fim) {
            fim -= 1;
        }
        let marca: &[u8; 16] = if carga == Carga::Regras { b"PANTHERA PACOTE1" } else { b"PANTHERA VISITA1" };
        let mut a = [&marca[..], &numero.to_le_bytes(), &tamanho.to_le_bytes(), &[fim as u8]].concat();
        a.extend(&nome.as_bytes()[..fim]);
        Self { apresentacao: a, dados }
    }

    #[cfg(test)]
    pub fn numero(&self) -> u64 {
        self.apresentacao.get(16..).and_then(|n| n.first_chunk()).map_or(0, |n| u64::from_le_bytes(*n))
    }

    /// Lê um trecho do disco. O que não existe vem com zeros.
    fn ler(&self, inicio: u64, destino: &mut [u8]) {
        destino.fill(0);
        for (parte, onde) in [(&self.apresentacao, 0), (&self.dados, BLOCO as u64)] {
            let (de, ate) = (inicio.max(onde), (inicio + destino.len() as u64).min(onde + parte.len() as u64));
            if de < ate {
                let (de_la, ate_la) = ((de - onde) as usize, (ate - onde) as usize);
                destino[(de - inicio) as usize..(ate - inicio) as usize].copy_from_slice(&parte[de_la..ate_la]);
            }
        }
    }
}

pub type Compartilhado = Arc<Mutex<Conteudo>>;

/// Começa a servir e devolve a porta.
pub fn servir(conteudo: Compartilhado) -> io::Result<u16> {
    let escuta = TcpListener::bind((Ipv4Addr::LOCALHOST, 0))?;
    let porta = escuta.local_addr()?.port();
    thread::spawn(move || {
        if let Ok((mut c, _)) = escuta.accept() {
            drop(escuta);
            let _ = c.set_nodelay(true);
            // Se a conversa falhar, o sistema só fica sem o disco de visitas.
            let _ = cumprimentar(&mut c).and_then(|segue| if segue { atender(&mut c, &conteudo) } else { Ok(()) });
        }
    });
    Ok(porta)
}

fn ler<const N: usize>(c: &mut TcpStream) -> io::Result<[u8; N]> {
    let mut b = [0; N];
    c.read_exact(&mut b)?;
    Ok(b)
}

fn estranho() -> io::Error {
    io::Error::new(io::ErrorKind::InvalidData, "conversa fora do protocolo")
}

const OPCAO: &[u8; 8] = b"IHAVEOPT";
/// O disco tem opções. Não se anuncia como só de leitura porque o disco IDE do QEMU exige um
/// gravável; as gravações são recusadas uma a uma.
const OPCOES: u16 = 1;

fn cumprimentar(c: &mut TcpStream) -> io::Result<bool> {
    c.write_all(&[b"NBDMAGIC", &OPCAO[..], &3u16.to_be_bytes()].concat())?;
    let sem_zeros = u32::from_be_bytes(ler(c)?) & 2 != 0;
    // Quem abre faz poucas perguntas.
    for _ in 0..32 {
        if ler::<8>(c)? != *OPCAO {
            return Err(estranho());
        }
        let opcao = u32::from_be_bytes(ler(c)?);
        let tamanho = u32::from_be_bytes(ler(c)?);
        if tamanho > 4096 {
            return Err(estranho());
        }
        io::copy(&mut Read::take(&mut *c, tamanho as u64), &mut io::sink())?;
        let mut responder = |tipo: u32, dados: &[u8]| {
            let cabeca = [&0x0003_E889_0455_65A9_u64.to_be_bytes()[..], &opcao.to_be_bytes(), &tipo.to_be_bytes()];
            c.write_all(&[&cabeca.concat()[..], &(dados.len() as u32).to_be_bytes(), dados].concat())
        };
        let disco = [&TAMANHO.to_be_bytes()[..], &OPCOES.to_be_bytes()].concat();
        match opcao {
            1 => {
                c.write_all(&disco)?;
                if !sem_zeros {
                    c.write_all(&[0; 124])?;
                }
                return Ok(true);
            }
            2 => {
                responder(1, &[])?;
                return Ok(false);
            }
            6 | 7 => {
                responder(3, &[&[0, 0], &disco[..]].concat())?;
                responder(1, &[])?;
                if opcao == 7 {
                    return Ok(true);
                }
            }
            _ => responder(0x8000_0001, &[])?,
        }
    }
    Err(estranho())
}

fn atender(c: &mut TcpStream, conteudo: &Compartilhado) -> io::Result<()> {
    const PROIBIDO: u32 = 1;
    const INVALIDO: u32 = 22;
    loop {
        let p: [u8; 28] = ler(c)?;
        if p[..4] != 0x2560_9513_u32.to_be_bytes() {
            return Err(estranho());
        }
        let tipo = u16::from_be_bytes([p[6], p[7]]);
        let inicio = u64::from_be_bytes(p[16..24].try_into().unwrap_or_default());
        let tamanho = u32::from_be_bytes(p[24..].try_into().unwrap_or_default());
        let mut dados = Vec::new();
        let erro = match tipo {
            0 if tamanho <= 1 << 25 && inicio.checked_add(tamanho as u64).is_some_and(|fim| fim <= TAMANHO) => {
                dados.resize(tamanho as usize, 0);
                conteudo.lock().map_err(|_| estranho())?.ler(inicio, &mut dados);
                0
            }
            1 => {
                io::copy(&mut Read::take(&mut *c, tamanho as u64), &mut io::sink())?;
                PROIBIDO
            }
            2 => return Ok(()),
            3 => 0,
            _ => INVALIDO,
        };
        let cabeca = [&0x6744_6698_u32.to_be_bytes()[..], &erro.to_be_bytes(), &p[8..16]].concat();
        c.write_all(&[cabeca, dados].concat())?;
    }
}

#[cfg(test)]
mod testes {
    use super::*;

    fn pedir(c: &mut TcpStream, tipo: u16, inicio: u64, tamanho: u32, dados: &[u8]) -> u32 {
        let p = [&0x2560_9513_u32.to_be_bytes()[..], &[0, 0], &tipo.to_be_bytes(), &[7; 8], &inicio.to_be_bytes(), &tamanho.to_be_bytes(), dados];
        c.write_all(&p.concat()).unwrap();
        let r: [u8; 16] = ler(c).unwrap();
        assert_eq!((&r[..4], &r[8..]), (&0x6744_6698_u32.to_be_bytes()[..], &[7; 8][..]));
        u32::from_be_bytes(r[4..8].try_into().unwrap())
    }

    #[test]
    fn entrega_o_arquivo_e_recusa_gravacao() {
        let conteudo = Compartilhado::default();
        *conteudo.lock().unwrap() = Conteudo::novo(Carga::Arquivo, 5, "olá.txt", 3, b"abc".to_vec());
        let porta = servir(conteudo).unwrap();
        let mut c = TcpStream::connect((Ipv4Addr::LOCALHOST, porta)).unwrap();
        ler::<18>(&mut c).unwrap();
        c.write_all(&3u32.to_be_bytes()).unwrap();
        // Uma opção desconhecida e depois a abertura do disco.
        for (opcao, resposta) in [(8u32, 20), (7, 20 + 12 + 20)] {
            c.write_all(&[&OPCAO[..], &opcao.to_be_bytes(), &0u32.to_be_bytes()].concat()).unwrap();
            c.read_exact(&mut vec![0; resposta]).unwrap();
        }
        assert_eq!(pedir(&mut c, 0, 0, 512, &[]), 0);
        let s: [u8; 512] = ler(&mut c).unwrap();
        assert_eq!((&s[..16], s[16], s[24], &s[33..41]), (&b"PANTHERA VISITA1"[..], 5, 3, "olá.txt".as_bytes()));
        assert_eq!(pedir(&mut c, 0, BLOCO as u64 - 1, 6, &[]), 0);
        assert_eq!(ler::<6>(&mut c).unwrap(), *b"\0abc\0\0");
        assert_eq!(pedir(&mut c, 1, 0, 4, b"nao!"), 1);
        assert_eq!(pedir(&mut c, 0, TAMANHO, 1, &[]), 22);
        assert_eq!(pedir(&mut c, 0, u64::MAX, 1, &[]), 22);
        // Só o primeiro a chegar é atendido.
        assert!(TcpStream::connect((Ipv4Addr::LOCALHOST, porta)).is_err());
    }
}
