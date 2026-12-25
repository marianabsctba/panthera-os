# Arquitetura

Legenda: **pronto** = implementado e testado; **planejado** = ainda não existe.

## Modelo de ameaças

Supomos que o atacante já controla um aplicativo, uma página web, um driver fora do kernel ou o texto lido por uma IA. Mesmo assim, ele não deve obter segredos, alcançar outros processos nem persistir após o reinício.

Fora do alcance por enquanto: firmware ou processador maliciosos, ataque físico com a máquina ligada e canais laterais.

## Se invadirem, o que levam

| Alvo | O que o invasor encontra | Estado |
|---|---|---|
| Credencial usada por um app | Token aleatório, inútil para outro processo ou destino | pronto |
| Arquivo de outro app | Nada: sem capability, não há como pedir | pronto |
| Segredo lido por app legítimo invadido | O app pode ver, mas não consegue enviar para fora | pronto |
| Memória do kernel ou de outro processo | Nada: a tentativa encerra o invasor | pronto |
| Isca | Miragem e registro de auditoria | pronto |
| Disco roubado | Dados cifrados. A chave depende da conta do Windows ou, no pendrive, da frase | pronto |
| Tela e teclado | Só a própria janela e as teclas digitadas nela | pronto |
| Microfone | Nada: ligar depende de um clique, e nenhum programa recebe o som | pronto |
| Tráfego gravado hoje | Conteúdo protegido também contra computador quântico futuro | planejado |

## Isolamento (pronto)

- **Espaços separados.** Os programas ficam em uma faixa própria de endereços. O kernel aparece no mapa de cada processo só como páginas de supervisor.
- **Escrita ou execução, nunca as duas.** Vale para programas e para o próprio kernel, cujas seções são mapeadas uma a uma.
- **Fronteira única.** Programas entram no kernel só por exceção, interrupção ou `int 0x50`. As flags do programa são descartadas na entrada e saneadas na volta.
- **Ponteiros.** O kernel traduz o endereço pelas tabelas do processo e copia pelo endereço físico. SMEP e SMAP, quando existem, ficam sempre ligados.
- **Sem FPU.** Os registradores vetoriais estão desligados, então não carregam dados de um processo para outro.
- **Sem interpretar executáveis.** Os programas são convertidos em segmentos simples na compilação.
- **Pilhas com guarda.** Estourar a pilha, de um programa ou do kernel, é uma falha detectada.

| Chamada | Função |
|---|---|
| `SAIR` | encerra o processo |
| `CEDER` | passa a vez |
| `LER` | lê um objeto por meio de um handle |
| `ESCREVER` | escreve em um objeto por meio de um handle |
| `LISTAR` | mostra os acessos do próprio processo |
| `USAR_TOKEN` | manda o cofre entregar um segredo ao objeto de destino |

As chamadas da área de trabalho estão na próxima seção.

A conversa entre processos usa um objeto canal, que guarda uma mensagem por vez.

## Área de trabalho (pronto)

A área de trabalho é um programa comum, em modo usuário. Ela junta as janelas e distribui as teclas, mas não tem handle para as gavetas. Quem decide é o kernel, por handles:

| Chamada | Quem pode | Função |
|---|---|---|
| `JANELA`, `ATUALIZAR`, `REDIMENSIONAR` | programas e área de trabalho | abre a única janela do programa, avisa que ela mudou e troca o tamanho |
| `EVENTO` | quem tem janela | espera tecla, clique ou aviso |
| `ABRIR`, `GRAVAR` | Texto e Planilha | acessa as próprias gavetas |
| `EXPORTAR` | Texto e Planilha | pede para um arquivo sair |
| `SOM` | Texto | pede para gravar, ouvir, parar ou apagar a voz de uma folha |
| `DESLIGAR_MICROFONE` | área de trabalho | desliga o microfone pelo aviso na tela |
| `ANEXAR`, `ENVIAR`, `MOSTRAR`, `INICIAR`, `ENCERRAR`, `LIBERAR`, `DESLIGAR` | área de trabalho | cuida das janelas, da tela e dos programas |
| `SOLTAR`, `DESCREVER` | Vigia e o comando `soltar invasores` | solta os ataques de prova e conta o resultado |
| `VIGIAR`, `MOSTRAR_PASTA` | Vigia e alguns comandos | lê os relatos e abre a pasta de exame no Windows |
| `EXECUTAR`, `OUVIR`, `DIZER` | Terminal e comandos | inicia um comando e recebe a resposta dele |
| `LAUDAR` | cela | entrega o laudo de um arquivo |

- **Imagem compartilhada só para leitura.** A área de trabalho vê a janela do programa, mas não a altera. Se o programa termina, as páginas passam a ser dela até a imagem sair da tela, para nunca haver leitura de memória devolvida.
- **Exportar exige um clique.** O programa fica parado até a resposta, então não troca o conteúdo depois do "sim".
- **Passagem estreita.** A máquina virtual não tem rede nem pasta compartilhada. Os arquivos para examinar entram por um disco virtual que recusa gravação. A chave entra, e arquivos e alertas saem, por uma porta serial, e o programa do lado do Windows confere tipo, tamanho e soma, escolhe o nome e nunca substitui um arquivo.
- **Boot reprovado não abre.** Se algum ataque de prova passar, a área de trabalho não é iniciada.

## Voz (pronto)

- **O programa pede, o kernel grava.** O Texto só fica sabendo quantos segundos há. O som vai da placa para o disco cifrado, e dele para o alto-falante ou para o PDF, sem passar por programa nenhum.
- **Ligar exige um clique.** O pedido usa o mesmo caminho da exportação: o programa fica parado, e a pergunta é do sistema. Se o programa ou a área de trabalho terminar, o microfone desliga.
- **Formato.** Lei µ, 16 kHz, um canal, 16 KB por segundo.
- **Cifra.** Cada gravação tem uma chave sorteada, guardada em uma gaveta. Os blocos usam XChaCha20-Poly1305 com o número do bloco como nonce, então trocar blocos de lugar é percebido. A área das gravações nasce cheia de ruído, para o disco não contar quanto foi gravado.
- **Placa.** AC97 emulada. Ela só pode ler e escrever memória (DMA) enquanto há som.

## Terminal (pronto)

Cada comando é um processo novo. O kernel, e não o Terminal, escolhe os acessos dele, conforme o comando: `mostrar 1` só lê a folha 1, e `quanto é` não alcança nada. Cada comando depende de um Enter da pessoa, então um Terminal invadido não executa comandos sozinho. Qualquer Enter no Terminal conta, mesmo o que ele resolve por conta própria.

## Vigia (pronto)

- **Sinais.** O kernel conta ao motor cada recusa, falha, isca e gravação. O motor soma pesos por processo e reage ao passar do limite.
- **Sequestro de documentos.** Trocar um texto por algo sem relação com ele é um sinal. Na terceira troca seguida, a gravação é recusada e as anteriores são desfeitas a partir da segunda cópia de cada gaveta.
- **Cela.** Cada arquivo do Windows é examinado por um processo novo, que só pode entregar um laudo de tamanho fixo. O kernel nunca interpreta o arquivo. Arquivo que derruba a cela é tratado como perigoso.
- **Lado do Windows.** O abridor trata o que vem do sistema como suspeito. Ele só muda arquivos de pasta, sem apagar, alterar nem substituir.
- **Regras.** O pacote é texto com limite de tamanho, e uma regra que acusaria arquivos comuns é recusada. A versão aceita fica no disco cifrado, para impedir a volta de um pacote antigo.
- **Assinatura.** LMS com SHA-256 (RFC 8554), que resiste a computador quântico e só depende de uma função de hash. A implementação é própria e confere com o vetor oficial, mas não passou por auditoria. Cada folha da chave só pode ser usada uma vez; o assinador marca a folha como gasta antes de assinar.

## Disco cifrado (pronto)

- XChaCha20-Poly1305, da biblioteca RustCrypto, com nonce sorteado a cada gravação.
- Cada gaveta tem tamanho fixo e duas cópias. O disco não revela nomes, datas, tamanhos nem quais gavetas estão em uso.
- A posição entra na autenticação: trocar gavetas de lugar é percebido.
- No Windows, a chave é sorteada por ele, guardada com DPAPI e entregue ao kernel a cada abertura. Ela não fica em claro no disco.

## Pendrive (pronto)

O kernel decide sozinho onde está. Se o abridor do Windows responder pela porta serial, usa os discos virtuais dele. Se não, procura o próprio pendrive. Sem nenhum dos dois, abre em demonstração, sem salvar.

| Parte | Tamanho | Conteúdo |
|---|---|---|
| Exportados | 128 MB, FAT16 | O que a pessoa deixou sair, legível em qualquer computador |
| Partida | 16 MB, FAT16 | O sistema. É também a imagem de partida do DVD |
| Dados | 26 MB | A tranca, as gavetas e as gravações |

- **Só o próprio pendrive.** O sistema só grava em um aparelho USB cuja tabela de partes e cuja ficha sejam exatamente as da pantera. Não existe driver para NVMe ou SATA.
- **Frase sorteada.** São 72 bits, em quatro palavras inventadas. Ninguém escolhe a própria, porque frases escolhidas são fáceis de adivinhar.
- **Tranca.** A frase passa por 200 mil voltas de PBKDF2 e abre uma chave de disco sorteada. Assim, uma chave física poderá ser acrescentada sem cifrar tudo de novo. A tranca tem duas cópias.
- **Nunca recriar.** Se a tranca sumir e houver dados, o sistema avisa e não grava nada.
- **Área das gravações com ruído.** Ela é preenchida antes do primeiro uso, então não mostra quanto foi gravado.
- **Exportar só acrescenta.** O sistema não abre, altera nem apaga arquivos. O arquivo novo só aparece na pasta depois de inteiro, e a data é sempre 1º de janeiro de 1980.
- **USB.** O driver (xHCI) roda no kernel. A leitura do que os aparelhos dizem fica no crate `usb`, sem `unsafe`, e é testada com respostas mentirosas.
- **Pendrive arrancado.** O programa avisa que não salvou. Ao voltar, o pendrive é reconhecido pela tranca e a gravação continua.

## Miragem (pronto)

Há dois jeitos de cair: ler um objeto isca ou usar um token plantado. Nos dois, na mesma chamada:

1. O núcleo destrói os acessos e tokens reais do processo.
2. O kernel monta um mundo falso com o que ele já conhecia: mesmos handles, nomes e direitos, e o conteúdo que ele já tinha visto. O que ele nunca viu é inventado.
3. O pedido que o derrubou é respondido por esse mundo, assim como todos os seguintes.
4. "Aparecem" acessos novos e tentadores, com senhas marcadas por um código exclusivo do invasor.

O crate `miragem` não alcança nenhum objeto real, não usa `unsafe` e é testado fora do kernel. Se não houver como montar um mundo completo, o processo é encerrado, pois um mundo incompleto se denunciaria.

Os invasores de prova rodam a mesma bateria de desconfiança no mundo real e na miragem: handles inventados, ponteiros ruins, token falso, leituras repetidas, escrita e releitura. Qualquer diferença reprova o boot.

### Como a miragem ainda pode ser percebida

- **Regra de sigilo.** Lá dentro, quem leu um segredo consegue "mandar" pela rede, o que o mundo real proíbe. É de propósito, para ele mostrar o que levaria, e a isca o justifica como modo de manutenção. Quem conhece o Panthera OS pode desconfiar.
- **Mundo parado.** Nenhum outro processo muda os objetos falsos. O canal, por exemplo, nunca recebe mensagem nova.
- **Tokens próprios.** Se o invasor tinha um token legítimo, ele para de funcionar.
- **Tempo.** Montar o mundo demora mais que uma leitura comum. Os programas não têm acesso ao contador de ciclos, mas isso só dificulta a medição.
- **Repertório.** Os arquivos falsos têm sempre os mesmos nomes.

## Entrar sem senha (planejado)

- **Chave física.** Uma chave de segurança guarda a credencial, que não sai do dispositivo. Não há senha para vazar, reutilizar ou digitar em site falso.
- **Gesto local.** A chave exige toque com biometria ou PIN conferido por ela mesma, que bloqueia após poucos erros.
- **Entrar não dá poder total.** Ação sensível pede novo toque, e uma tela controlada pelo sistema mostra exatamente o que será autorizado.
- **Gesto de coação.** Um segundo dedo ou PIN abre a miragem: um sistema plausível, sem os dados reais, e com as chaves verdadeiras já descartadas da memória.
- **Recuperação.** Segunda chave física e código dividido em três partes, das quais duas bastam. Sem isso, perder a chave é perder os dados.

PIN de coação e volume oculto já existem em outros produtos. A novidade buscada é usar o mesmo mecanismo de miragem para o invasor remoto e para a coação presencial. Alguém que conheça o Panthera OS pode desconfiar da miragem, então ela não garante a segurança física da pessoa.

## Criptografia (planejado)

Nenhum algoritmo próprio, só padrões públicos. Nas trocas de chaves e no boot, em modo híbrido: é preciso quebrar o clássico **e** o pós-quântico.

| Uso | Escolha |
|---|---|
| Troca de chaves | X25519 + ML-KEM-768 (FIPS 203) |
| Assinatura do boot | Ed25519 + ML-DSA-65 (FIPS 204) |
| Assinatura das regras do Vigia | LMS com SHA-256 (RFC 8554) (**pronto**) |
| Disco em repouso | XChaCha20-Poly1305, com chave de 256 bits (**pronto**) |
| Segredo digitado, quando inevitável | Argon2id (RFC 9106) |

O token do cofre é aleatório, não cifrado: não há chave nem algoritmo que o converta de volta.

## Rede, VPN e navegador (planejado)

- **VPN:** WireGuard, com chave pré-compartilhada renovada por uma troca pós-quântica, pois o protocolo sozinho não é pós-quântico. O app só recebe capability do túnel; se ele cair, não há outro caminho.
- **Navegador:** um processo por site, sem acesso a arquivos ou credenciais. Começa com HTML e texto, sem JavaScript.
- **Drivers:** fora do kernel, com acesso à memória limitado por IOMMU.

## IA nativa (planejado)

A IA ajuda e nunca decide segurança.

- Roda localmente, como processo comum e não confiável, sem capability de rede.
- Todo texto que ela lê a contamina; o que ela produz não altera objeto confiável.
- Credenciais só chegam a ela como token.
- Ação sensível proposta por ela depende do toque da pessoa na tela do sistema.
- Usos previstos: explicar alertas, resumir a auditoria e dar vida ao mundo falso da miragem.

## Visual

Preto com rosa metálico, a partir da paleta do Panthera Roar.

| Uso | Cor |
|---|---|
| Fundo | `#1a0614` → `#0a0509` → `#120617` |
| Metal | `#7d1257` → `#d6339a` 35% → `#ffc4e8` 72% → `#ff6cc6` 88% → `#c2237f` |
| Destaque | `#ff1fa8` |
| Texto | `#f6eef3` |

A assinatura "Powered by Mariana BS" aparece no boot e na área de trabalho.

## Limites conhecidos

- Testado só no QEMU, em um processador emulado. Nunca rodou em máquina real, nem pelo pendrive.
- Um teclado USB malicioso digita como se fosse a pessoa, e um controlador USB comprometido alcança a memória toda, pois não há IOMMU.
- Quem tiver o pendrive nas mãos pode trocar o sistema por um falso, que copie a frase. Sem boot assinado, não há como perceber.
- Quem copiar o pendrive pode tentar frases à vontade, sem limite de tentativas. A defesa é o tamanho do sorteio.
- Quem perder a frase perde os dados.
- No pendrive, não há som sem placa AC97, suporte a touchpad I2C, exame de arquivos nem atualização do sistema sem apagar os dados. Hub USB 3 nunca foi testado.
- O kernel continua no mapa dos processos, embora inacessível. Em processador vulnerável a Meltdown, isso não basta.
- Os endereços dos programas são fixos, sem sorteio (ASLR).
- Só um núcleo de processador é usado, e há 160 MiB para todos os processos.
- No modo Windows, quem controla a sua conta controla tudo: pode abrir a chave, ler a memória da máquina virtual e ver a tela.
- Quem alcança o arquivo do disco pode trocá-lo inteiro por uma cópia antiga dele, e o sistema não percebe. Isso também traz de volta as regras antigas do Vigia.
- O Vigia trabalha com regras e pistas. Um arquivo feito para não se parecer com nada conhecido passa, assim como o que estiver dentro de um ZIP: nele, só os nomes são vistos.
- Um sistema invadido pode mentir nos laudos e nos alertas que manda ao Windows.
- A área de trabalho enxerga todas as janelas e pode responder pela pessoa ao pedido de exportação. Se ela for invadida, isso vale para o invasor.
- O Windows e o QEMU estão entre o microfone e o sistema. Um programa malicioso no Windows pode gravar por conta própria.
- A área de trabalho também responde pela pessoa ao pedido do microfone. Se for invadida, pode ligá-lo e esconder o aviso, mas não recebe o som.
- Apagar uma gravação destrói a chave dela no arquivo do disco. O SSD ou uma cópia de segurança do Windows ainda podem guardar a versão antiga.
- O botão de som do PDF depende do leitor. O anexo `voz.wav` é o caminho garantido.
- O comando `exportar` do Terminal não leva a voz.
- Uma folha guarda até 16 KB de texto, cerca de cinco páginas.
- O que é copiado não passa de um programa para outro.
- Delegação e revogação existem no núcleo, mas ainda não são chamadas disponíveis aos programas. Quem cria tokens é só o kernel.
- Cabem quatro miragens ao mesmo tempo. Sem vaga, quem morde uma isca é encerrado.
- A senha falsa rastreável só ajuda se alguém procurar o código dela em outros sistemas; essa busca não existe.
- Sem SMEP, SMAP ou UMIP no processador, o sistema avisa no diário e continua.
- A aleatoriedade vem só do RDRAND. Sem ele, o cofre se recusa a criar tokens.
- O boot não é assinado.
- Rust não evita erro de lógica, `unsafe` incorreto no kernel, DMA nem Spectre.
- Um processo pode sinalizar bits por tempo, por erros ou revogando uma capability que repassou. Os rótulos não fecham esses canais.
- Apagar segredos da memória é melhor esforço, pois o núcleo não usa `unsafe`.
- Um app legítimo comprometido ainda pode mandar o cofre usar um token no destino autorizado, dentro do limite de usos.
- A miragem é um bônus. A contenção não depende de o invasor acreditar nela.

## Ordem de construção

1. Núcleo de segurança (**pronto**)
2. Boot UEFI e tela (**pronto**)
3. Exceções, isolamento de memória e processos (**pronto**)
4. Miragem completa, com demonstração de ataque (**pronto**)
5. Área de trabalho, escritório e disco cifrado (**pronto**)
6. Terminal e Vigia, com regras assinadas (**pronto**)
7. Áudio: gravar pelo microfone e exportar PDF com som (**pronto**)
8. Pendrive e DVD que ligam sem o Windows (**pronto**, falta um computador de verdade)
9. Entrada com chave física e cofre de senhas
10. Rede e VPN
11. IA local
12. Navegador
