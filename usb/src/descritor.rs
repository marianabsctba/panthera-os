//! Fichas em que o aparelho conta o que é.

/// Classe dos aparelhos de entrada, como teclado e mouse.
pub const ENTRADA: u8 = 3;
/// Classe dos pendrives.
pub const ARMAZENAMENTO: u8 = 8;
/// Classe dos hubs.
pub const HUB: u8 = 9;

const DE_INTERFACE: u8 = 4;
const DE_PONTA: u8 = 5;
const DE_RELATO: u8 = 0x22;
const DE_HID: u8 = 0x21;

/// Por onde os dados passam.
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub struct Ponta {
    /// Número de 1 a 15.
    pub numero: u8,
    /// Se os dados vão do aparelho para o computador.
    pub entra: bool,
    /// Se é de interrupção. Senão, é de blocos.
    pub interrupcao: bool,
    /// Maior pacote, em bytes.
    pub pacote: u16,
    /// De quanto em quanto tempo o aparelho quer ser consultado, na unidade dele.
    pub intervalo: u8,
}

/// Uma função do aparelho. Um só aparelho pode ser teclado e mouse ao mesmo tempo.
#[derive(Clone, Copy, PartialEq, Eq, Debug, Default)]
pub struct Interface {
    /// Número usado nos pedidos.
    pub numero: u8,
    /// Classe, subclasse e protocolo.
    pub tipo: (u8, u8, u8),
    /// Ponta que traz dados.
    pub entrada: Option<Ponta>,
    /// Ponta que leva dados.
    pub saida: Option<Ponta>,
    /// Tamanho da ficha que explica os relatos de um aparelho de entrada.
    pub relato: u16,
}

/// Quantas interfaces de um aparelho são consideradas.
pub const INTERFACES: usize = 6;

/// Lê a configuração inteira. Para na primeira ficha sem sentido.
pub fn interfaces(dados: &[u8]) -> [Option<Interface>; INTERFACES] {
    let mut achadas = [None; INTERFACES];
    let (mut n, mut atual, mut resto) = (0, None::<usize>, dados);
    while let [tamanho, tipo, ..] = *resto {
        let tamanho = tamanho as usize;
        if tamanho < 2 || tamanho > resto.len() {
            break;
        }
        let (ficha, depois) = resto.split_at(tamanho);
        resto = depois;
        match (tipo, ficha) {
            // Só a primeira alternativa de cada interface.
            (DE_INTERFACE, &[_, _, numero, 0, _, a, b, c, ..]) if n < INTERFACES => {
                achadas[n] = Some(Interface { numero, tipo: (a, b, c), ..Interface::default() });
                atual = Some(n);
                n += 1;
            }
            (DE_INTERFACE, _) => atual = None,
            (DE_HID, &[_, _, _, _, _, _, DE_RELATO, a, b, ..]) => {
                if let Some(i) = atual.and_then(|i| achadas[i].as_mut()) {
                    i.relato = u16::from_le_bytes([a, b]);
                }
            }
            (DE_PONTA, &[_, _, endereco, modo, a, b, intervalo, ..]) => {
                let Some(i) = atual.and_then(|i| achadas[i].as_mut()) else { continue };
                let (numero, entra) = (endereco & 15, endereco & 0x80 != 0);
                let pacote = u16::from_le_bytes([a, b]) & 0x7FF;
                if numero == 0 || pacote == 0 || pacote > 1024 || modo & 3 < 2 {
                    continue;
                }
                let ponta = Ponta { numero, entra, interrupcao: modo & 3 == 3, pacote, intervalo };
                let vaga = if entra { &mut i.entrada } else { &mut i.saida };
                vaga.get_or_insert(ponta);
            }
            _ => {}
        }
    }
    achadas
}
