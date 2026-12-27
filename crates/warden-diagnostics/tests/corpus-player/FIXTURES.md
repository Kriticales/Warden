# Logs de jogadores (T30, tarefa W-06)

A leitura da lista de mods e a identificação da versão são provadas com **logs reais inteiros**, que
o repositório já guardava em `tests/corpus/` e `tests/corpus-assinatura/`, sem copiá-los para cá. A
origem de cada um (id no mclo.gs ou projeto) e a anonimização estão no `FIXTURES.md` da pasta dele.

`esperado.toml` diz quantos mods cada log lista. A contagem saiu de um script à parte, que não usa
nada do Warden, e cobre todos os logs com lista das duas pastas.

`mods/*.tsv` traz a lista inteira dos sete logs que montam o pack de teste (arquivo, id, versão e se
veio embutido), lida pelo mesmo script, `gabarito.py`. O pack de 5 versões sai daqui, e não do que o
Warden leu. Para conferir: `python3 gabarito.py contar`. Alguns logs do Forge
já traziam versões de quatro números escritas como `203.0.113.1`; elas estão assim no gabarito.

| Formato | Log real usado | Origem |
|---|---|---|
| Crash report do Forge 1.7.10 (`UCHIJAAAA id{versão} [Nome] (arquivo.jar)`) | `corpus-assinatura/forge-1.7.10-ticking-block-entity-thaumic` | mclo.gs `9hcOqf4` |
| Crash report do Forge 1.12.2 (tabela de estados) | `corpus-assinatura/forge-1.12.2-jei-rendering-ingredient` | mclo.gs `tjYM599` |
| Crash report do Forge 1.20.1 (`Mod List:`) | `corpus-assinatura/forge-1.20.1-servidor-fastutil` | mclo.gs `LbdgIHL` |
| Crash report do NeoForge 1.21.1 (`Mod List:`) | `corpus-assinatura/neoforge-1.21.1-zume-indice` | mclo.gs `vYTqUGR` |
| `latest.log` do Fabric (`Loading N mods:`) | `corpus-assinatura/fabric-1.21.1-log-mixin-flywheel` | mclo.gs `DtBbqUB` |
| Crash report do Fabric (`Fabric Mods:`) | `corpus-assinatura/fabric-1.21.1-entrypoint-beachparty` | mclo.gs `LbWLdZK` |
| Log do Prism (`Mods:`) | `corpus/codex-fabric-26-2-client` | codex-minecraft (`corpus/FIXTURES.md`) |
| `Found mod file` do Forge e do NeoForge | `corpus/spike-forge-mixin`, `corpus/spike-neo-mixin` | testes do Warden (spike S-R5-3), sem jogador |

Sintéticos, escritos para o teste (nenhum dado é de alguém):

- `dados-pessoais.log`: todos os dados que a CA-T30-04 manda esconder, nas frases do jogo. "Maria",
  "Fulano_123" e os outros nomes são inventados; os endereços são os reservados para documentação
  (RFC 5737).
- `packwiz.json`: o formato que o packwiz-installer grava (`packFileHash`, `cachedFiles`), com o
  hash e os arquivos inventados. O teste da identificação exata troca o hash pelo do pack de teste.
- `Mod List:` do Forge 1.14 (`{id@versão DONE}`), a lista de uma linha do Fabric Loader 0.11 e as
  listas cortadas ou mascaradas são trechos montados dentro dos testes.
