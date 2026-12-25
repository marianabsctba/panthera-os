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
    pub const INVADIR_MESA: u64 = 18;
}

// Janelas e eventos.

/// Abre a única janela do processo. Argumentos: handle, largura, altura. A imagem fica em
/// [`SUPERFICIE`], com um `u32` 0xRRGGBB por ponto.
pub const JANELA: u64 = 6;
/// Avisa que a imagem da janela mudou. Argumento: handle.
pub const ATUALIZAR: u64 = 7;
/// Espera um evento. Argumentos: destino (`[u32; 4]`) e prazo em pulsos de 5 ms, ou `u64::MAX`
/// para esperar sem prazo. Devolve 1, ou 0 se o prazo acabar.
pub const EVENTO: u64 = 8;
/// Lê uma gaveta do disco cifrado. Argumentos: handle, número e destino, com [`GAVETA`] bytes.
/// Devolve o tamanho, ou [`ADULTERADA`].
pub const ABRIR: u64 = 9;
/// Grava uma gaveta. Argumentos: handle, número << 32 | tamanho, e origem.
pub const GRAVAR: u64 = 10;

/// Pede para um arquivo sair do sistema. Argumentos: handle, tipo << 32 | tamanho, e origem.
/// O programa fica parado até a pessoa responder. Devolve 1 se ela deixou, ou 0.
pub const EXPORTAR: u64 = 19;

// Só para a área de trabalho, que tem o handle da tela.

/// Deixa a área de trabalho ver a imagem de uma janela. Argumentos: handle, processo.
/// Devolve o endereço.
pub const ANEXAR: u64 = 11;
/// Entrega um evento a um programa. Argumentos: handle, processo, origem (`[u32; 4]`).
pub const ENVIAR: u64 = 12;
/// Mostra um trecho de [`TELA`]. Argumentos: handle, x << 32 | y, largura << 32 | altura.
pub const MOSTRAR: u64 = 13;
/// Inicia um programa. Argumentos: handle, número de [`programa`]. Devolve o processo.
pub const INICIAR: u64 = 14;
/// Encerra um programa. Argumentos: handle, processo.
pub const ENCERRAR: u64 = 15;
/// Desliga a máquina. Argumento: handle.
pub const DESLIGAR: u64 = 16;
/// Responde a um pedido de exportação. Argumentos: handle, processo, 1 para deixar sair.
pub const LIBERAR: u64 = 20;

// Só para o painel de segurança.

/// Solta um invasor. Argumentos: handle, número do ataque.
pub const SOLTAR: u64 = 17;
/// Descreve um ataque. Argumentos: handle, número, destino com [`MENSAGEM`] bytes. O texto traz
/// o nome e o comentário, separados por uma quebra de linha. A partir de [`ATAQUES`], traz as
/// [`PASSEIO`] linhas da última miragem: o que o invasor pensou e o que aconteceu. Devolve o
/// tamanho.
pub const DESCREVER: u64 = 18;

/// Endereço da imagem da janela.
pub const SUPERFICIE: u64 = 0x6400_5000_0000;
/// Onde a área de trabalho vê as janelas: uma a cada [`PASSO`] bytes, pelo número do processo.
pub const ANEXOS: u64 = 0x6400_7000_0000;
/// Distância entre duas janelas anexadas.
pub const PASSO: u64 = 0x40_0000;
/// Endereço do rascunho da tela, na área de trabalho.
pub const TELA: u64 = 0x6400_6000_0000;
/// Maior janela.
pub const JANELA_MAXIMA: (u32, u32) = (1100, 700);
/// Bytes de uma gaveta.
pub const GAVETA: usize = 32 * 512 - 12;
/// Resposta de [`ABRIR`] quando o conteúdo foi alterado fora do sistema.
pub const ADULTERADA: u64 = u64::MAX - 1;
/// Quantos ataques o painel de segurança pode soltar.
pub const ATAQUES: usize = 19;
/// Linhas da história de quem caiu na miragem.
pub const PASSEIO: usize = 7;
/// Tipo de arquivo exportado: PDF.
pub const PDF: u64 = 0;
/// Tipo de arquivo exportado: CSV.
pub const CSV: u64 = 1;
/// Maior arquivo exportado, em bytes.
pub const EXPORTACAO_MAXIMA: usize = 1 << 20;
/// Gavetas que cada programa enxerga.
pub const GAVETAS_POR_PROGRAMA: usize = 8;

/// Primeiro número de um evento; os outros três são os argumentos.
pub mod evento {
    /// Mouse: x, y, botões (1 = esquerdo).
    pub const PONTEIRO: u32 = 1;
    /// Tecla: código, modificadores (1 = Ctrl, 2 = Shift).
    pub const TECLA: u32 = 2;
    /// Um programa abriu a janela: processo, programa, largura << 16 | altura.
    pub const JANELA: u32 = 3;
    /// Um programa mudou a imagem: processo.
    pub const ATUALIZOU: u32 = 4;
    /// Um programa terminou: processo, 1 se foi por falha.
    pub const TERMINOU: u32 = 5;
    /// Hora: horas, minutos.
    pub const HORA: u32 = 6;
    /// Rolagem: linhas para baixo, como `i32`.
    pub const RODA: u32 = 7;
    /// Clique dentro da janela: x, y.
    pub const CLIQUE: u32 = 8;
    /// Pedido para salvar e sair.
    pub const FECHAR: u32 = 9;
    /// Um invasor terminou: ataque, 1 se foi contido.
    pub const RESULTADO: u32 = 10;
    /// Um programa quer exportar um arquivo: processo, tipo, tamanho.
    pub const PEDIDO: u32 = 11;
}

/// Teclas sem caractere próprio. As demais usam o código Unicode.
#[allow(missing_docs)]
pub mod tecla {
    pub const APAGAR: u32 = 8;
    pub const TAB: u32 = 9;
    pub const ENTER: u32 = 10;
    pub const ESC: u32 = 27;
    pub const ESQUERDA: u32 = 0x11_0000;
    pub const DIREITA: u32 = 0x11_0001;
    pub const CIMA: u32 = 0x11_0002;
    pub const BAIXO: u32 = 0x11_0003;
    pub const INICIO: u32 = 0x11_0004;
    pub const FIM: u32 = 0x11_0005;
    pub const PAGINA_CIMA: u32 = 0x11_0006;
    pub const PAGINA_BAIXO: u32 = 0x11_0007;
    pub const DELETE: u32 = 0x11_0008;
}

/// Programas que a área de trabalho pode iniciar.
#[allow(missing_docs)]
pub mod programa {
    pub const TEXTO: u64 = 0;
    pub const PLANILHA: u64 = 1;
    pub const CALCULADORA: u64 = 2;
    pub const SEGURANCA: u64 = 3;
    /// Nome que o sistema mostra no título. O programa não escolhe.
    pub const NOMES: [&str; 4] = ["Texto", "Planilha", "Calculadora", "Segurança"];
}
