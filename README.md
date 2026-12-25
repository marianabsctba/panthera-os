# Panthera OS

**Powered by Mariana BS**

![Editor de texto aberto na área de trabalho do Panthera OS](docs/tela-texto.png)

Sistema operacional escrito do zero em Rust, em que quem invade não leva nada. Não usa código do Linux nem segue o modelo do Unix. Abre em uma janela do Windows, com dois cliques.

> **Estado atual:** dá para usar. Tem área de trabalho, editor de texto, planilha, calculadora e painel de segurança, com tudo salvo em disco cifrado. Continua sendo um projeto experimental, sem auditoria externa e testado só no QEMU: não guarde nele a única cópia de nada importante.

## Os programas

| Programa | O que faz |
|---|---|
| Texto | Oito folhas que se salvam sozinhas, títulos, desfazer, copiar e colar entre trechos da folha, e PDF **sem metadados** |
| Planilha | Oito abas, contas decimais exatas, `SOMA`, `MÉDIA`, `MÍNIMO`, `MÁXIMO`, `CONTAR` e `SE`, e CSV que o Excel abre sem executar nada |
| Calculadora | 0,1 + 0,2 = 0,3, de verdade |
| Segurança | Solta 19 invasores reais contra o sistema em uso e mostra o que aconteceu com cada um |

Nenhum arquivo sai sem um clique seu em uma pergunta feita pelo sistema. Os que saem ficam em `Panthera OS\Exportados`, na sua pasta de usuário.

## A ideia

1. **Ninguém nasce com poder.** Não há root. Cada processo só alcança o que recebeu de forma explícita.
2. **Os dados carregam marcas.** Quem leu um segredo perde o direito de falar com a rede.
3. **Segredo vira token.** O app usa a credencial sem nunca vê-la.
4. **Invasor cai na miragem.** Ao tocar numa isca, o processo perde todo poder real e passa a receber respostas falsas.

## O que já funciona

### Área de trabalho

![Os invasores, soltos com o sistema em uso](docs/tela-seguranca.png)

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
| Dossiê | O kernel registra o passeio e só o mostra no diário e no painel de segurança |

### Núcleo de segurança

O crate `nucleo` toma as decisões de segurança. É `no_std`, não tem dependências e proíbe `unsafe`.

| Peça | O que garante |
|---|---|
| Capabilities | Handle roubado não serve a outro processo; repasse nunca amplia direitos; revogar alcança todos os derivados |
| Rótulos | Segredo não vai para destino público; dado da rede não altera objeto confiável |
| Cofre | Token preso a dono, destino, número de usos e prazo; o segredo vai direto ao destino |
| Isca | Tocar nela destrói capabilities e tokens do processo antes da primeira resposta falsa |

### Bom humor de série

A pantera faz piada na tela de boot e comenta os bastidores da miragem na porta serial. O invasor nunca lê os comentários. Quando algo falha, a mensagem é séria.

## Instalar

Precisa de Windows, Rust com o alvo `x86_64-unknown-uefi` e QEMU em `C:\Program Files\qemu`.

```powershell
.\instalar.ps1 -Atalho
```

Isso compila tudo, monta a pasta `pronto` e cria o ícone na área de trabalho. A abertura leva uns 10 segundos, porque o sistema se ataca antes de deixar você entrar.

**Cópia de segurança:** seus dados ficam em `Panthera OS\gavetas.img`, e a chave em `chave.bin`, protegida pela sua conta do Windows. Um não abre sem o outro, e a chave não abre em outra conta ou computador. Para guardar algo fora daqui, exporte.

## Testar

```powershell
cargo test
```

Cada teste em `nucleo/tests/ataques.rs` é um ataque que precisa fracassar, e cada teste em `miragem/tests/desconfiado.rs` tenta desmascarar o mundo falso. Os ataques de verdade, contra o kernel rodando, estão em `programas/src/bin/invasor.rs`.

Para testar só o boot, sem janela: `.\rodar.ps1 -Foto tela.png`. O script termina com erro se o boot falhar. Para quebrar o kernel de propósito e ver as proteções dele, acrescente `-Falha pilha` (ou `codigo`, `dados`, `nulo`); nesse caso, o esperado é terminar com erro e mostrar o pânico.

## Limites

Nenhum sistema é impossível de invadir. O objetivo é que a invasão fique presa e não leve nada. Os limites conhecidos estão em [docs/ARQUITETURA.md](docs/ARQUITETURA.md#limites-conhecidos).
