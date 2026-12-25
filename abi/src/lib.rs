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
    /// Insiste em acessos negados até o Vigia perder a paciência.
    pub const INSISTIR: u64 = 19;
    /// Cifra documentos de mentira, como um sequestrador de dados.
    pub const SEQUESTRAR: u64 = 20;
    /// Tem o acesso à voz das folhas e tenta usá-lo sem a pessoa saber.
    pub const GRAMPEAR: u64 = 21;
}

// Janelas e eventos.

/// Abre a única janela do processo. Argumentos: handle, largura << 32 | altura, e o menor
/// tamanho no mesmo formato. Se os dois forem iguais, a janela não muda de tamanho. A imagem
/// fica em [`SUPERFICIE`], com um `u32` 0xRRGGBB por ponto e [`LINHA`] pontos por linha.
pub const JANELA: u64 = 6;
/// Avisa que a imagem da janela mudou. Argumentos: handle, largura << 32 | altura desenhadas.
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
/// O programa fica parado até a pessoa responder. Devolve 1 se ela deixou, [`NO_PENDRIVE`] se além
/// disso o arquivo foi para o pendrive do sistema, ou 0.
pub const EXPORTAR: u64 = 19;
/// O arquivo saiu para o pendrive, e não para o Windows.
pub const NO_PENDRIVE: u64 = 2;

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
/// Muda o tamanho de uma janela. Argumentos: handle, processo, largura << 32 | altura.
pub const REDIMENSIONAR: u64 = 21;
/// Pulsos de 5 ms desde o boot. Argumento: handle. Só a área de trabalho tem relógio, para as
/// animações: relógio preciso ajuda a espiar os vizinhos.
pub const AGORA: u64 = 22;
/// Responde a um [`evento::PEDIDO`]. Argumentos: handle, processo, 1 para deixar. Devolve 1 se foi
/// feito.
pub const LIBERAR: u64 = 20;

// Terminal e comandos.

/// Roda um comando em um processo novo, que só recebe o acesso que o pedido cita. Argumentos:
/// handle, [`comando`] << 32 | número citado, e texto com [`MENSAGEM`] bytes, completado com
/// zeros. Vale uma vez por Enter apertado pela pessoa.
pub const EXECUTAR: u64 = 23;
/// Lê o que o comando respondeu. Argumentos: handle, destino, tamanho. Devolve quantos bytes
/// vieram.
pub const OUVIR: u64 = 24;
/// Responde ao terminal. Argumentos: handle, origem, tamanho até [`MENSAGEM`]. Devolve quantos
/// bytes couberam agora.
pub const DIZER: u64 = 25;

// Só para o examinador de arquivos.

/// Entrega o laudo. Argumentos: handle, origem.
pub const LAUDAR: u64 = 26;

// Vigia.

/// Consulta o Vigia. Argumentos: handle, assunto de [`assunto`] | posição, destino com
/// [`FICHA`] bytes. Devolve o tamanho do texto, ou 0 se não houver nada na posição.
pub const VIGIAR: u64 = 27;
/// Pede ao Windows para mostrar a pasta dos arquivos a examinar. Argumento: handle.
pub const MOSTRAR_PASTA: u64 = 28;
/// Cuida da gravação de voz de uma folha. Argumentos: handle, ação de [`som`] << 32 | folha. O
/// programa nunca recebe o som.
pub const SOM: u64 = 29;
/// Desliga o microfone. Argumento: handle da tela.
pub const DESLIGAR_MICROFONE: u64 = 30;
/// No lugar do número do ataque em [`SOLTAR`]: todos, um depois do outro.
pub const TODOS: u64 = u64::MAX;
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
pub const PASSO: u64 = 0x80_0000;
/// Endereço do rascunho da tela, na área de trabalho.
pub const TELA: u64 = 0x6400_6000_0000;
/// Maior tela e maior janela.
pub const MAIOR: (u32, u32) = (1920, 1080);
/// Distância entre duas linhas da imagem de uma janela, em pontos. Não muda com o tamanho dela.
pub const LINHA: usize = MAIOR.0 as usize;
/// Onde um comando encontra o texto do pedido, com [`MENSAGEM`] bytes.
pub const PEDIDO: u64 = 0x6400_5000_0000;
/// Onde o examinador encontra o arquivo.
pub const VISITA: u64 = 0x6400_5000_0000;
/// Maior texto devolvido por [`VIGIAR`].
pub const FICHA: usize = 512;
/// Onde o examinador encontra as regras que chegaram depois.
pub const REGRAS: u64 = 0x6400_5800_0000;
/// Bytes de um laudo.
pub const LAUDO: usize = 49;
/// Bytes de uma gaveta.
pub const GAVETA: usize = 32 * 512 - 12;
/// Resposta de [`ABRIR`] quando o conteúdo foi alterado fora do sistema.
pub const ADULTERADA: u64 = u64::MAX - 1;
/// Quantos ataques o painel de segurança pode soltar.
pub const ATAQUES: usize = 22;
/// Linhas da história de quem caiu na miragem.
pub const PASSEIO: usize = 7;
/// Tipo de arquivo exportado: PDF.
pub const PDF: u64 = 0;
/// Tipo de arquivo exportado: CSV.
pub const CSV: u64 = 1;
/// Tipo de arquivo exportado: PDF com a voz de uma folha. Antes dele vêm [`PEDIDO_DE_VOZ`] bytes:
/// handle da voz (8), folha (4) e posição do PDF onde o kernel põe o som (4).
pub const PDF_COM_VOZ: u64 = 2;
/// Tamanho do que vem antes de um [`PDF_COM_VOZ`].
pub const PEDIDO_DE_VOZ: usize = 16;
/// Tipo de pedido, só no evento: ligar o microfone.
pub const MICROFONE: u64 = 3;
/// Tipo de pedido, só no evento: apagar uma gravação.
pub const APAGAR_VOZ: u64 = 4;
/// Maior arquivo exportado, em bytes, sem contar a voz.
pub const EXPORTACAO_MAXIMA: usize = 1 << 20;
/// Gavetas que cada programa enxerga.
pub const GAVETAS_POR_PROGRAMA: usize = 8;

/// Primeiro número de um evento; os outros três são os argumentos.
pub mod evento {
    /// Mouse: x, y, botões (1 = esquerdo).
    pub const PONTEIRO: u32 = 1;
    /// Tecla: código, modificadores (1 = Ctrl, 2 = Shift).
    pub const TECLA: u32 = 2;
    /// Um programa abriu a janela: processo | programa << 16, largura << 16 | altura, e o menor
    /// tamanho.
    pub const JANELA: u32 = 3;
    /// Um programa mudou a imagem: processo, largura << 16 | altura desenhadas.
    pub const ATUALIZOU: u32 = 4;
    /// Um programa terminou: processo, 1 se foi por falha.
    pub const TERMINOU: u32 = 5;
    /// Hora: horas, minutos.
    pub const HORA: u32 = 6;
    /// Rolagem: linhas para baixo, como `i32`.
    pub const RODA: u32 = 7;
    /// Clique dentro da janela: x, y e 2 se foi duplo.
    pub const CLIQUE: u32 = 8;
    /// Pedido para salvar e sair.
    pub const FECHAR: u32 = 9;
    /// Um invasor terminou: ataque, 1 se foi contido.
    pub const RESULTADO: u32 = 10;
    /// Um programa quer algo que só a pessoa pode deixar: processo, tipo, tamanho em bytes.
    pub const PEDIDO: u32 = 11;
    /// Mouse sobre a janela: x, y, 1 se o botão está apertado. Fora dela, x é `u32::MAX`.
    pub const MOVEU: u32 = 12;
    /// A janela mudou de tamanho: largura, altura.
    pub const TAMANHO: u32 = 13;
    /// O Vigia registrou algo: número do incidente, gravidade.
    pub const ALERTA: u32 = 14;
    /// O comando terminou: código.
    pub const COMANDO: u32 = 15;
    /// Som da folha: estado de [`som`](super::som), segundos e, se parou, o
    /// [`motivo`](super::motivo).
    pub const SOM: u32 = 16;
    /// Microfone, para o aviso na tela: segundos, volume até 255 e 1 se está ligado.
    pub const MICROFONE: u32 = 17;
}

/// O que pedir em [`SOM`], e o que contam os eventos dela.
pub mod som {
    /// Devolve os bytes gravados, 0 se não há gravação, ou [`ADULTERADA`](super::ADULTERADA).
    pub const TAMANHO: u64 = 0;
    /// Pede o microfone. O programa fica parado até a pessoa responder. Devolve 1 se ela deixou.
    pub const GRAVAR: u64 = 1;
    /// Para de gravar ou de tocar. Devolve o [`motivo`](super::motivo) a contar para a pessoa.
    pub const PARAR: u64 = 2;
    /// Toca a gravação. Devolve 0, ou [`ADULTERADA`](super::ADULTERADA).
    pub const OUVIR: u64 = 3;
    /// Pede para apagar a gravação. Espera e devolve como [`GRAVAR`].
    pub const APAGAR: u64 = 4;

    /// Estado no evento: parou.
    pub const PARADO: u32 = 0;
    /// Estado no evento: gravando.
    pub const GRAVANDO: u32 = 1;
    /// Estado no evento: tocando.
    pub const TOCANDO: u32 = 2;
}

/// Por que o som parou.
pub mod motivo {
    /// Alguém pediu, ou a gravação acabou de tocar.
    pub const PEDIDO: u32 = 0;
    /// Chegou ao tamanho máximo.
    pub const CHEIO: u32 = 1;
    /// A placa de som não respondeu.
    pub const PLACA: u32 = 2;
    /// O microfone só entregou silêncio absoluto.
    pub const SILENCIO: u32 = 3;
    /// O disco falhou.
    pub const DISCO: u32 = 4;
    /// A gravação foi alterada por fora.
    pub const ADULTERADA: u32 = 5;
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
    pub const TERMINAL: u64 = 3;
    pub const VIGIA: u64 = 4;
    /// Nome que o sistema mostra no título. O programa não escolhe.
    pub const NOMES: [&str; 5] = ["Texto", "Planilha", "Calculadora", "Terminal", "Vigia"];
}

/// Comandos do terminal que rodam em processo próprio.
#[allow(missing_docs)]
pub mod comando {
    pub const FOLHAS: u32 = 0;
    pub const PLANILHAS: u32 = 1;
    pub const MOSTRAR_FOLHA: u32 = 2;
    pub const MOSTRAR_PLANILHA: u32 = 3;
    pub const PROCURAR: u32 = 4;
    pub const CALCULAR: u32 = 5;
    pub const EXPORTAR_FOLHA: u32 = 6;
    pub const EXPORTAR_PLANILHA: u32 = 7;
    pub const SOLTAR: u32 = 8;
    pub const ALERTAS: u32 = 9;
    pub const LAUDOS: u32 = 10;
    pub const PROCESSOS: u32 = 11;
    pub const EXAMINAR: u32 = 12;
    pub const ABRIR: u32 = 13;
    pub const REGRAS: u32 = 14;
}

/// O que se pode perguntar em [`VIGIAR`]. Os campos vêm um por linha.
pub mod assunto {
    /// Situação geral: incidentes, exames, ataques contidos, ataques que escaparam, 1 se ainda
    /// há ataque em andamento, versão das regras recebidas, data e quantas são.
    pub const RESUMO: u64 = 0;
    /// Incidente, do mais novo ao mais antigo: número, gravidade, técnica, quem, título, sinais,
    /// reação e segundos desde então.
    pub const INCIDENTE: u64 = 1 << 32;
    /// Laudo, do mais novo ao mais antigo: veredito (0 a 3), nome, tipo, impressão digital,
    /// motivos. O veredito 3 quer dizer que não foi possível examinar.
    pub const LAUDO: u64 = 2 << 32;
    /// Processo pelo número: nome e o que ele pode acessar.
    pub const PROCESSO: u64 = 3 << 32;
}
