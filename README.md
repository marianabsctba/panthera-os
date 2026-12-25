# Panthera OS

**Powered by Mariana BS**

![Tela de boot do Panthera OS](docs/tela-boot.png)

Sistema operacional experimental, escrito do zero em Rust, em que quem invade não leva nada. Não usa código do Linux nem segue o modelo do Unix.

> **Estado atual:** o sistema dá boot por UEFI no QEMU, isola a memória e roda programas em modo usuário. A cada partida, 18 programas invasores atacam o kernel ao mesmo tempo que 3 programas honestos trabalham. Dois dos invasores caem na miragem e saem achando que venceram. É um protótipo de pesquisa, testado só no QEMU: não use para proteger dados reais. O que está planejado aparece como planejado em [docs/ARQUITETURA.md](docs/ARQUITETURA.md).

## A ideia

1. **Ninguém nasce com poder.** Não há root. Cada processo só alcança o que recebeu de forma explícita.
2. **Os dados carregam marcas.** Quem leu um segredo perde o direito de falar com a rede.
3. **Segredo vira token.** O app usa a credencial sem nunca vê-la.
4. **Invasor cai na miragem.** Ao tocar numa isca, o processo perde todo poder real e passa a receber respostas falsas.

## O que já funciona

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
| Dossiê | O kernel registra o passeio e só o mostra no diário |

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

## Rodar

Precisa de Windows, Rust com o alvo `x86_64-unknown-uefi` e QEMU em `C:\Program Files\qemu`.

```powershell
.\rodar.ps1
```

Para rodar sem janela e salvar a tela: `.\rodar.ps1 -Foto tela.png`. O script termina com erro se o boot falhar.

Para fotografar a demonstração da miragem, que aparece depois do relatório: `.\rodar.ps1 -Foto tela.png -Cena miragem`.

Para quebrar o kernel de propósito e ver as proteções dele: `.\rodar.ps1 -Foto tela.png -Falha pilha` (ou `codigo`, `dados`, `nulo`). Nesse caso, o esperado é o script terminar com erro e mostrar o pânico.

## Testar

```powershell
cargo test
```

Cada teste em `nucleo/tests/ataques.rs` é um ataque que precisa fracassar, e cada teste em `miragem/tests/desconfiado.rs` tenta desmascarar o mundo falso. Os ataques de verdade, contra o kernel rodando, estão em `programas/src/bin/invasor.rs`.

## Limites

Nenhum sistema é impossível de invadir. O objetivo é que a invasão fique presa e não leve nada. Os limites conhecidos estão em [docs/ARQUITETURA.md](docs/ARQUITETURA.md#limites-conhecidos).
