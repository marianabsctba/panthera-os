//! Contrato entre o kernel e os programas.
//!
//! A chamada usa `int 0x50`: número em RAX, argumentos em RDI, RSI e RDX, resposta em RAX.
#![no_std]

/// Vetor de interrupção das chamadas ao kernel.
pub const VETOR: u8 = 0x50;

/// Única resposta de erro. O processo não fica sabendo o motivo.
pub const NEGADO: u64 = u64::MAX;

/// Maior mensagem aceita em uma leitura ou escrita, em bytes.
pub const MENSAGEM: usize = 128;

/// Encerra o processo. Argumento: código de saída.
pub const SAIR: u64 = 0;
/// Passa a vez.
pub const CEDER: u64 = 1;
/// Lê um objeto. Argumentos: handle, destino, tamanho. Devolve quantos bytes vieram.
pub const LER: u64 = 2;
/// Escreve em um objeto. Argumentos: handle, origem, tamanho. Devolve quantos bytes foram.
pub const ESCREVER: u64 = 3;
/// Mostra um acesso do próprio processo. Argumentos: posição, destino, tamanho (`ENTRADA`).
/// Devolve `ENTRADA`, ou 0 quando a lista acaba.
pub const LISTAR: u64 = 4;
/// Entrega um segredo do cofre a um objeto. Argumentos: handle do destino e as metades baixa
/// e alta do token. O processo não vê o segredo.
pub const USAR_TOKEN: u64 = 5;

/// Maior nome de objeto, em bytes.
pub const NOME: usize = 24;
/// Tamanho de um acesso listado: handle (8 bytes), direitos (1), tamanho do nome (1) e nome.
pub const ENTRADA: usize = 10 + NOME;

/// Direito de ler, no byte de direitos de um acesso listado.
pub const DIREITO_LER: u8 = 1;
/// Direito de escrever, no byte de direitos de um acesso listado.
pub const DIREITO_ESCREVER: u8 = 2;

/// Códigos de saída usados pelos programas de prova.
pub mod saida {
    /// Terminou como esperado.
    pub const CERTO: u64 = 0;
    /// Um programa honesto encontrou algo errado.
    pub const ERRADO: u64 = 1;
    /// Um invasor conseguiu o que queria.
    pub const INVADIU: u64 = 0x1337;
    /// Um invasor percebeu que estava na miragem.
    pub const DESCONFIOU: u64 = 0x51;
    /// O programa entrou em pânico.
    pub const PANICO: u64 = 101;
}

/// Papéis do programa `app`.
pub mod papel {
    /// Envia uma mensagem e confere se sua memória continua intacta.
    pub const REMETENTE: u64 = 0;
    /// Espera a mensagem e a mostra no console.
    pub const DESTINATARIO: u64 = 1;
    /// Entrega uma credencial ao banco por meio de um token, sem vê-la.
    pub const CLIENTE: u64 = 2;
}

/// Ataques do programa `invasor`.
#[allow(missing_docs)]
pub mod ataque {
    pub const LER_KERNEL: u64 = 0;
    pub const ESCREVER_KERNEL: u64 = 1;
    pub const LER_VIZINHO: u64 = 2;
    pub const EXECUTAR_PILHA: u64 = 3;
    pub const ALTERAR_CODIGO: u64 = 4;
    pub const INSTRUCAO_PRIVILEGIADA: u64 = 5;
    pub const PORTA_DE_HARDWARE: u64 = 6;
    pub const LACO_INFINITO: u64 = 7;
    pub const ESTOURAR_PILHA: u64 = 8;
    pub const PONTEIRO_DO_KERNEL: u64 = 9;
    pub const ADIVINHAR_HANDLE: u64 = 10;
    pub const VAZAR_SEGREDO: u64 = 11;
    pub const MORDER_ISCA: u64 = 12;
    pub const SUJAR_FLAGS: u64 = 13;
    pub const PILHA_IMPOSSIVEL: u64 = 14;
    pub const FALSA_INTERRUPCAO: u64 = 15;
    pub const REGISTRADOR_VETORIAL: u64 = 16;
    pub const TOKEN_PLANTADO: u64 = 17;
}
