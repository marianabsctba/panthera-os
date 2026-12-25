# Panthera OS

**Powered by Mariana BS**

Sistema operacional experimental, escrito do zero em Rust, em que quem invade não leva nada. Não usa código do Linux nem segue o modelo do Unix.

> **Estado atual:** só o núcleo de segurança existe e está testado. O sistema ainda não dá boot. O que está planejado aparece como planejado em [docs/ARQUITETURA.md](docs/ARQUITETURA.md).

## A ideia

1. **Ninguém nasce com poder.** Não há root. Cada processo só alcança o que recebeu de forma explícita.
2. **Os dados carregam marcas.** Quem leu um segredo perde o direito de falar com a rede.
3. **Segredo vira token.** O app usa a credencial sem nunca vê-la.
4. **Invasor cai na miragem.** Ao tocar numa isca, o processo perde todo poder real e passa a receber respostas falsas.

## O que já funciona

O crate `nucleo` toma as decisões de segurança. É `no_std`, não tem dependências e proíbe `unsafe`.

| Peça | O que garante |
|---|---|
| Capabilities | Handle roubado não serve a outro processo; repasse nunca amplia direitos; revogar alcança todos os derivados |
| Rótulos | Segredo não vai para destino público; dado da rede não altera objeto confiável |
| Cofre | Token preso a dono, destino, número de usos e prazo; o segredo vai direto ao destino |
| Miragem | Tocar numa isca destrói capabilities e tokens do processo antes da primeira resposta falsa |

## Testar

```powershell
cargo test
```

Cada teste em `nucleo/tests/ataques.rs` é um ataque que precisa fracassar.

## Limites

Nenhum sistema é impossível de invadir. O objetivo é que a invasão fique presa e não leve nada. Os limites conhecidos estão em [docs/ARQUITETURA.md](docs/ARQUITETURA.md#limites-conhecidos).
