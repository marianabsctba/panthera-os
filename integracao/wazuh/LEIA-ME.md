# Alertas do Panthera OS no Wazuh

O Vigia grava cada alerta em `Panthera OS\alertas.json`, na sua pasta de usuário, com um JSON por linha. O agente do Wazuh só precisa ler esse arquivo.

1. No computador, acrescente [agente.xml](agente.xml) ao `ossec.conf` e reinicie o agente.
2. No servidor, copie [regras.xml](regras.xml) para `/var/ossec/etc/rules/panthera.xml` e reinicie o gerenciador.

| Campo | Significado |
|---|---|
| `panthera.gravidade` | de 0 a 15, na escala do Wazuh |
| `panthera.mitre` | técnica do MITRE ATT&CK |
| `panthera.teste` | `sim` quando o ataque foi solto por você; fica no nível 3 |
| `panthera.sinais` | quantos sinais o alerta reúne |
| `panthera.reacao` | o que o Vigia fez |

**Ainda não foi testado em um servidor Wazuh.** Antes de usar, confira com o `wazuh-logtest`.

Quem invadir o Panthera OS pode escrever alertas falsos neste arquivo, mas não apagar os que já saíram.
