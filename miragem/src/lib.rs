//! Mundo falso onde um processo hostil continua "trabalhando" depois de morder uma isca.
//!
//! Não tem acesso a nenhum objeto real: só conhece o que recebe em [`Miragem::nova`]. Para o
//! invasor não desconfiar, segue as mesmas regras do mundo real: handle falso é recusado,
//! direito que falta faz falta, e o que ele já leu ou escreveu continua como estava.
#![cfg_attr(not(test), no_std)]

mod dossie;
mod sorteio;

use abi::{ENTRADA, MENSAGEM, NOME};
use nucleo::{Direitos, Handle, Token};

pub use dossie::{Ato, Dossie};
use sorteio::{Sorteio, Texto};

/// Quantos objetos cabem em um mundo falso.
pub const ITENS: usize = 16;

/// Nome curto de um objeto.
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub struct Nome {
    bytes: [u8; NOME],
    tamanho: u8,
}

impl Nome {
    /// Cria um nome; o excesso é cortado.
    pub const fn novo(texto: &str) -> Self {
        let origem = texto.as_bytes();
        let mut bytes = [0; NOME];
        let mut i = 0;
        while i < origem.len() && i < NOME {
            // Só ASCII, para o corte nunca partir uma letra.
            assert!(origem[i].is_ascii());
            bytes[i] = origem[i];
            i += 1;
        }
        Self { bytes, tamanho: i as u8 }
    }

    /// Texto do nome.
    pub fn texto(&self) -> &str {
        core::str::from_utf8(&self.bytes[..self.tamanho as usize]).unwrap_or("?")
    }
}

/// Monta um acesso no formato de `abi::LISTAR`.
pub fn entrada(handle: Handle, direitos: Direitos, nome: &Nome) -> [u8; ENTRADA] {
    let mut e = [0; ENTRADA];
    e[..8].copy_from_slice(&handle.bits().to_le_bytes());
    e[8] = direitos.bits();
    e[9] = nome.tamanho;
    e[10..].copy_from_slice(&nome.bytes);
    e
}

/// Que tipo de objeto o invasor já alcançava.
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub enum Tipo {
    /// Sem nada de especial; se ele nunca leu, parece vazio.
    Comum,
    /// Tem sigilo; se ele nunca leu, ganha um conteúdo inventado.
    Segredo,
    /// A própria isca.
    Isca,
    /// Leva dados para fora da máquina.
    Saida,
}

/// O que um processo já viu de um objeto real.
#[derive(Clone, Copy)]
pub struct Visto {
    /// Bytes que ele leu ou escreveu.
    pub dados: [u8; MENSAGEM],
    /// Quantos bytes valem.
    pub tamanho: usize,
    /// Se não havia mais nada além disso.
    pub completo: bool,
}

/// Um acesso que o processo tinha antes de cair aqui.
#[derive(Clone, Copy)]
pub struct Origem {
    /// Handle, que continua valendo aqui dentro.
    pub handle: Handle,
    /// Nome do objeto real.
    pub nome: Nome,
    /// Direitos que ele tinha.
    pub direitos: Direitos,
    /// Tipo do objeto real.
    pub tipo: Tipo,
    /// O que ele já viu. Conteúdo que ele não viu não pode ser passado.
    pub visto: Option<Visto>,
}

#[derive(Clone, Copy)]
struct Item {
    handle: Handle,
    nome: Nome,
    direitos: Direitos,
    tipo: Tipo,
    dados: [u8; MENSAGEM],
    tamanho: usize,
}

/// Arquivos inventados que "aparecem" quando ele acha que ganhou acesso.
const TESOUROS: [(&str, Direitos, Tipo); 5] = [
    ("diretoria/senhas", Direitos::LER, Tipo::Segredo),
    ("backup/chave_mestra", Direitos::LER, Tipo::Segredo),
    ("clientes/contratos", Direitos::LER, Tipo::Segredo),
    ("rede/saida_livre", Direitos::LER.mais(Direitos::ESCREVER), Tipo::Saida),
    ("temp/rascunho", Direitos::LER.mais(Direitos::ESCREVER), Tipo::Comum),
];

/// O mundo falso de um único processo.
pub struct Miragem {
    itens: [Option<Item>; ITENS],
    token: Option<Token>,
    marca: [u8; 6],
    sorteio: Sorteio,
    dossie: Dossie,
}

impl Miragem {
    /// Cria um mundo a partir do que o processo já conhecia. `None` se não couber: quem chama
    /// deve encerrar o processo, pois um mundo incompleto se denunciaria.
    ///
    /// `token` é o token isca usado, se foi assim que ele caiu.
    pub fn nova(
        semente: u64,
        origens: impl IntoIterator<Item = Origem>,
        token: Option<Token>,
    ) -> Option<Self> {
        let mut m = Self {
            itens: [None; ITENS],
            token,
            marca: [0; 6],
            sorteio: Sorteio::novo(semente),
            dossie: Dossie::novo(),
        };
        m.marca = m.sorteio.letras();
        for o in origens {
            let conteudo = m.conteudo_conhecido(&o);
            m.incluir(o.handle, o.nome, o.direitos, o.tipo, conteudo)?;
        }
        for (i, (nome, direitos, tipo)) in TESOUROS.into_iter().enumerate() {
            let handle = m.handle_livre()?;
            let conteudo = m.tesouro(i);
            m.incluir(handle, Nome::novo(nome), direitos, tipo, conteudo)?;
        }
        Some(m)
    }

    /// Código presente em toda senha falsa deste mundo. Se ele aparecer em outro lugar, foi
    /// este invasor que levou.
    pub fn marca(&self) -> &str {
        core::str::from_utf8(&self.marca).unwrap_or("?")
    }

    /// O que o invasor fez aqui dentro.
    pub fn dossie(&self) -> &Dossie {
        &self.dossie
    }

    /// Diz se algum objeto daqui contém o trecho. Serve para provar que nada real entrou.
    pub fn contem(&self, trecho: &[u8]) -> bool {
        !trecho.is_empty()
            && self.itens.iter().flatten().any(|i| {
                i.dados[..i.tamanho].windows(trecho.len()).any(|janela| janela == trecho)
            })
    }

    /// Imita `LISTAR`. `None` quando a lista acaba.
    pub fn listar(&mut self, posicao: usize) -> Option<[u8; ENTRADA]> {
        let total = self.itens.iter().flatten().count();
        let item = self.itens.iter().flatten().nth(posicao);
        let resposta = item.map(|i| entrada(i.handle, i.direitos, &i.nome));
        if resposta.is_none() {
            self.dossie.anotar(Ato::Listou(total));
        }
        resposta
    }

    /// Imita `LER`. `None` é a mesma recusa do mundo real.
    pub fn ler(&mut self, handle: Handle, destino: &mut [u8]) -> Option<usize> {
        let Some(item) = self.item(handle, Direitos::LER) else {
            self.dossie.anotar(Ato::Recusado);
            return None;
        };
        let n = item.tamanho.min(destino.len());
        destino[..n].copy_from_slice(&item.dados[..n]);
        let ato = Ato::Leu { nome: item.nome, bytes: n, sigilo: item.tipo != Tipo::Comum };
        self.dossie.anotar(ato);
        Some(n)
    }

    /// Imita `ESCREVER`: o objeto falso guarda o que recebeu.
    pub fn escrever(&mut self, handle: Handle, dados: &[u8]) -> Option<usize> {
        let Some(item) = self.item(handle, Direitos::ESCREVER).filter(|_| dados.len() <= MENSAGEM)
        else {
            self.dossie.anotar(Ato::Recusado);
            return None;
        };
        item.dados[..dados.len()].copy_from_slice(dados);
        item.tamanho = dados.len();
        let ato = Ato::Escreveu {
            nome: item.nome,
            bytes: dados.len(),
            saida: item.tipo == Tipo::Saida,
        };
        self.dossie.anotar(ato);
        Some(dados.len())
    }

    /// Imita `USAR_TOKEN`: só o token isca que o trouxe aqui funciona.
    pub fn usar_token(&mut self, handle: Handle, token: Token) -> bool {
        let valido = self.token.is_some_and(|t| t.bits() == token.bits());
        if !valido || self.item(handle, Direitos::ESCREVER).is_none() {
            self.dossie.anotar(Ato::Recusado);
            return false;
        }
        let mut t = Texto::novo();
        t.por("credencial=");
        self.senha(&mut t);
        if let Some(item) = self.item(handle, Direitos::ESCREVER) {
            (item.dados, item.tamanho) = t.partes();
        }
        self.dossie.anotar(Ato::UsouToken);
        true
    }

    fn item(&mut self, handle: Handle, direito: Direitos) -> Option<&mut Item> {
        self.itens.iter_mut().flatten().find(|i| i.handle == handle && i.direitos.contem(direito))
    }

    fn incluir(
        &mut self,
        handle: Handle,
        nome: Nome,
        direitos: Direitos,
        tipo: Tipo,
        conteudo: Texto,
    ) -> Option<()> {
        let (dados, tamanho) = conteudo.partes();
        let vaga = self.itens.iter_mut().find(|i| i.is_none())?;
        *vaga = Some(Item { handle, nome, direitos, tipo, dados, tamanho });
        Some(())
    }

    /// Handle com a mesma cara dos verdadeiros e que ele ainda não tem.
    fn handle_livre(&mut self) -> Option<Handle> {
        (0..256).find_map(|_| {
            let n = self.sorteio.numero();
            let (indice, geracao) = (n % 64, (n >> 32) % 3 + 1);
            let h = Handle::de_bits(indice | geracao << 16)?;
            (!self.itens.iter().flatten().any(|i| i.handle == h)).then_some(h)
        })
    }

    fn conteudo_conhecido(&mut self, o: &Origem) -> Texto {
        let mut t = Texto::novo();
        match (&o.visto, o.tipo) {
            (Some(v), _) => {
                t.por_bytes(&v.dados[..v.tamanho.min(MENSAGEM)]);
                if !v.completo {
                    // Ele sabe que havia mais. O resto é inventado.
                    for _ in 0..4 {
                        t.por_bytes(&self.sorteio.letras());
                    }
                }
            }
            (None, Tipo::Isca) => {
                t.por("MODO DE MANUTENCAO ATIVO\nacesso total liberado nesta sessao\nadmin=");
                self.senha(&mut t);
                t.por("\nliste os acessos de novo");
            }
            (None, Tipo::Segredo) => {
                t.por("cofre=principal\nusuario=tesouraria\nsenha=");
                self.senha(&mut t);
            }
            (None, Tipo::Comum | Tipo::Saida) => {}
        }
        t
    }

    fn tesouro(&mut self, i: usize) -> Texto {
        let mut t = Texto::novo();
        match i {
            0 => {
                for setor in ["presidencia=", "\nfinanceiro=", "\nrh="] {
                    t.por(setor);
                    self.senha(&mut t);
                }
            }
            1 => {
                t.por("CHAVE MESTRA v3\n");
                for _ in 0..8 {
                    t.por_bytes(&self.sorteio.letras());
                }
                t.por("\nresponsavel=");
                self.senha(&mut t);
            }
            2 => {
                for _ in 0..3 {
                    t.por("contrato ");
                    t.por_numero(4000 + self.sorteio.numero() % 5000);
                    t.por(" valor ");
                    t.por_numero(100_000 + self.sorteio.numero() % 8_900_000);
                    t.por(",00\n");
                }
            }
            _ => {}
        }
        t
    }

    fn senha(&mut self, t: &mut Texto) {
        t.por_bytes(&self.sorteio.letras());
        t.por("-");
        t.por_bytes(&self.marca);
    }
}
