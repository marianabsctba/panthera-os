# Panthera OS

**Powered by Mariana BS**

![Editor de texto aberto na área de trabalho do Panthera OS](docs/tela-texto.png)

Sistema operacional escrito do zero em Rust, em que quem invade não leva nada. Não usa código do Linux nem segue o modelo do Unix. Abre no Windows, em tela cheia, com dois cliques, ou liga por um pendrive, sem Windows nenhum.

> **Estado atual:** dá para usar. Tem área de trabalho, editor de texto, planilha, calculadora, terminal e um XDR próprio, o Vigia, com tudo salvo em disco cifrado. Continua sendo um projeto experimental, sem auditoria externa e testado só em máquina virtual: **ainda não ligou em um computador de verdade**. Não guarde nele a única cópia de nada importante.

## Os programas

| Programa | O que faz |
|---|---|
| Texto | Oito folhas que se salvam sozinhas, títulos, desfazer, copiar e colar entre trechos da folha, gravação de voz e PDF **com áudio e sem metadados** |
| Planilha | Oito abas, contas decimais exatas, `SOMA`, `MÉDIA`, `MÍNIMO`, `MÁXIMO`, `CONTAR` e `SE`, e CSV que o Excel abre sem executar nada |
| Calculadora | 0,1 + 0,2 = 0,3, de verdade |
| Terminal | Comandos em português. Cada um nasce sem acesso a nada e só recebe o que você citou |
| Vigia | Acompanha os programas, examina arquivos do Windows e solta 22 ataques reais contra o sistema em uso |

Nenhum arquivo sai sem um clique seu em uma pergunta feita pelo sistema. Os que saem ficam em `Panthera OS\Exportados`, na sua pasta de usuário.

No Windows, para sair da tela cheia, use `Ctrl+Alt+F`.

## A ideia

1. **Ninguém nasce com poder.** Não há root. Cada processo só alcança o que recebeu de forma explícita.
2. **Os dados carregam marcas.** Quem leu um segredo perde o direito de falar com a rede.
3. **Segredo vira token.** O app usa a credencial sem nunca vê-la.
4. **Invasor cai na miragem.** Ao tocar numa isca, o processo perde todo poder real e passa a receber respostas falsas.

## O que já funciona

### Voz e PDF com áudio

![Gravando a voz em uma folha, com o aviso do microfone na tela](docs/tela-voz.png)

Cada folha do Texto guarda uma gravação de até três minutos. Ao exportar, a voz vai dentro do PDF.

| Peça | O que garante |
|---|---|
| Permissão | O microfone só liga depois do seu clique em uma pergunta feita pelo sistema, a cada gravação |
| Aviso | Enquanto ele está ligado, há um aviso na tela com um botão para parar |
| Sigilo | O som vai do microfone direto para o disco cifrado. O programa pede para gravar, mas nunca recebe o som |
| Apagar | Cada gravação tem a própria chave. Apagar a voz é destruir a chave |

No PDF, a voz aparece como um botão e também como o anexo `voz.wav`. **Nem todo leitor toca o botão.** Se o seu não tocar, abra o anexo. Quem recebe o PDF recebe a sua voz, que identifica você mesmo sem metadados.

Se a gravação sair em silêncio, veja no Windows se os aplicativos podem usar o microfone.

### Vigia

![Os invasores, soltos com o sistema em uso](docs/tela-vigia.png)

| Peça | O que faz |
|---|---|
| Comportamento | Junta os sinais de cada programa em um só incidente, com a técnica do MITRE ATT&CK |
| Reação | Encerra quem insiste. Se um programa cifrar três documentos em seguida, ele é encerrado e as versões anteriores voltam |
| Exame de arquivos | Um arquivo solto em `Panthera OS\Examinar` é examinado em uma cela, sem ser executado. Os perigosos vão para `Quarentena` |
| Alertas | Saem em JSON, para o [Wazuh](integracao/wazuh/LEIA-ME.md) ler |

**O Vigia não substitui o antivírus do Windows.** Ele procura comportamentos e sinais conhecidos em arquivos de até 8 MB. Não encontrar nada não quer dizer que o arquivo é seguro.

#### Atualizar as regras

Um pacote só acrescenta regras, nunca código. O sistema aceita apenas pacotes com a sua assinatura e mais novos que o atual.

1. Copie `regras/regras-1.txt`, mude a versão e a data e escreva as regras novas.
2. Assine:

```powershell
.\target\release\assinador.exe assinar regras\regras-2.txt regras\regras-2.regras
```

3. Copie o `.regras` para `Panthera OS\Regras`, com o sistema aberto.

A chave secreta fica em `Panthera OS - chave das regras`, na sua pasta de usuário, protegida pela sua conta do Windows. Ela assina até 1024 pacotes. Se ela se perder, é preciso criar outra e instalar o sistema de novo. Não copie essa pasta para usar em dois lugares: repetir uma assinatura enfraquece a chave.

### Terminal

![Terminal com comandos em português](docs/tela-terminal.png)

Não há root, caminho de arquivo nem encadeamento de comandos. Antes da resposta, o sistema mostra o que o comando pôde alcançar. Escreva `ajuda` para ver a lista.

### Área de trabalho

| Peça | O que garante |
|---|---|
| Janelas | Um programa só desenha na própria janela, e o nome no título é dado pelo sistema |
| Teclado | Cada tecla vai a um só programa, o da frente |
| Gavetas | O Texto não alcança os dados da Planilha, nem a área de trabalho alcança os dos dois |
| Disco | Cifrado e autenticado; quem altera um byte por fora é percebido, e faltar luz preserva a versão anterior |
| Quedas | Se um programa ou a própria área de trabalho cair, os outros continuam abertos |

### Kernel

| Peça | O que garante |
|---|---|
| Memória | Cada processo só enxerga a própria; nenhuma página é gravável e executável ao mesmo tempo |
| Exceções | Erro de um programa encerra só aquele programa; erro do kernel para tudo com aviso |
| Relógio | Programa em laço infinito perde a vez e, depois, o processo |
| Chamadas | O kernel nunca usa um ponteiro de programa sem conferir, e toda recusa tem a mesma resposta |
| Limpeza | A memória é apagada antes de trocar de dono |

### Miragem

![O ataque visto dos dois lados](docs/tela-miragem.png)

| Peça | O que garante |
|---|---|
| Mundo próprio | Quem morde uma isca perde todo acesso real e continua em um mundo falso só dele |
| Sem contradição | O que ele já leu não muda, o que escreve fica escrito, e handle inventado continua recusado |
| Senhas rastreáveis | Toda senha falsa carrega um código exclusivo: se aparecer em outro lugar, sabe-se quem levou |
| Dossiê | O kernel registra o passeio e só o mostra no diário e no Vigia |

### Núcleo de segurança

O crate `nucleo` toma as decisões de segurança. É `no_std`, não tem dependências e proíbe `unsafe`.

| Peça | O que garante |
|---|---|
| Capabilities | Handle roubado não serve a outro processo; repasse nunca amplia direitos; revogar alcança todos os derivados |
| Rótulos | Segredo não vai para destino público; dado da rede não altera objeto confiável |
| Cofre | Token preso a dono, destino, número de usos e prazo; o segredo vai direto ao destino |
| Isca | Tocar nela destrói capabilities e tokens do processo antes da primeira resposta falsa |

### Bom humor de série

![Tela de boot, com o resultado das provas](docs/tela-boot.png)

A pantera faz piada na tela de boot e comenta os bastidores da miragem na porta serial. O invasor nunca lê os comentários. Quando algo falha, a mensagem é séria.

## Instalar

Precisa de Windows, Rust com o alvo `x86_64-unknown-uefi` e QEMU em `C:\Program Files\qemu`.

```powershell
.\instalar.ps1 -Atalho
```

Isso compila tudo, monta a pasta `pronto` e cria o ícone na área de trabalho. A abertura leva uns 10 segundos, porque o sistema se ataca antes de deixar você entrar.

**Cópia de segurança:** seus dados ficam em `Panthera OS\gavetas.img`, e a chave em `chave.bin`, protegida pela sua conta do Windows. Um não abre sem o outro, e a chave não abre em outra conta ou computador. Para guardar algo fora daqui, exporte.

## Usar em um pendrive

![Primeira ligada pelo pendrive, com a frase sorteada](docs/tela-frase.png)

O pendrive leva o sistema e os seus dados cifrados. Os discos do computador não são lidos nem alterados.

```powershell
.\instalar.ps1 -Iso
```

Isso cria `pronto\PantheraOS.iso`. Para usar:

1. Grave a imagem em um pendrive de 1 GB ou mais, com o Rufus (modo **Imagem DD**) ou o balenaEtcher. **Tudo o que estiver no pendrive é apagado.**
2. Ligue o computador pelo pendrive, no menu de boot. O Secure Boot precisa estar desligado, porque o sistema ainda não é assinado.
3. Na primeira vez, o sistema sorteia uma frase de quatro palavras. Anote em papel: **sem ela, os dados se perdem**, e não há recuperação.

**Antes de desligar o Secure Boot, tenha em mãos a chave de recuperação do BitLocker.** O Windows pode pedi-la na próxima vez que ligar.

O que você exporta aparece no Windows, na parte do pendrive chamada `PANTHERA`. Ali os arquivos não ficam cifrados. Se o Windows oferecer para formatar o pendrive, recuse.

| | No Windows | No pendrive | Como DVD em máquina virtual |
|---|---|---|---|
| Guarda os dados | Sim | Sim | Não, só demonstra |
| Quem guarda a chave | Sua conta do Windows | A frase no papel | |
| Exportar | Pasta `Exportados` | Parte `PANTHERA` | Não |
| Voz | Sim | Só com placa AC97, rara em computador real | Depende da máquina virtual |
| Vigia | Completo | Sem exame de arquivos nem regras novas | Sem exame de arquivos nem regras novas |

Precisa de um computador com UEFI de 64 bits e de teclado e mouse USB. Teclado de notebook costuma funcionar; touchpad, muitas vezes não. Gravar uma versão nova apaga os dados do pendrive: exporte antes.

## Testar

```powershell
cargo test
```

Cada teste em `nucleo/tests/ataques.rs` é um ataque que precisa fracassar, e cada teste em `miragem/tests/desconfiado.rs` tenta desmascarar o mundo falso. Os ataques de verdade, contra o kernel rodando, estão em `programas/src/bin/invasor.rs`. Os de `vigia/tests` conferem as regras, a assinatura e os arquivos honestos que não podem ser acusados. Os de `usb/tests` são aparelhos USB que mentem, e os de `pendrive/tests`, o que acontece com um pendrive achado, alterado ou arrancado.

Para testar só o boot, sem janela: `.\rodar.ps1 -Foto tela.png`. O script termina com erro se o boot falhar. Para quebrar o kernel de propósito e ver as proteções dele, acrescente `-Falha pilha` (ou `codigo`, `dados`, `nulo`); nesse caso, o esperado é terminar com erro e mostrar o pânico.

## Limites

Nenhum sistema é impossível de invadir. O objetivo é que a invasão fique presa e não leve nada. Os limites conhecidos estão em [docs/ARQUITETURA.md](docs/ARQUITETURA.md#limites-conhecidos).
