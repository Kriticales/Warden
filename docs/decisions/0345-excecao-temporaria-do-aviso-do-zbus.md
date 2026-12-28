# ADR-0345: Exceção temporária do `cargo deny` para o RUSTSEC-2026-0724 (`zbus`, só no Linux)

- **Status:** aceita · **Data:** 2026-12-27 · **Origem:** decisão técnica (o aviso, novo, reprovava a CI de todas as branches)

## Contexto

O RUSTSEC-2026-0724 diz que o `zbus` anterior ao 6.9.0 para de ler a conexão do D-Bus quando recebe uma mensagem com um campo de cabeçalho (ou, antes do 6.0, uma marca) que não conhece. Quem pode mandar mensagem ao programa consegue desligá-lo do D-Bus. Só a disponibilidade é afetada: nada é lido nem alterado.

O Warden usa o `zbus` 5.19.0 por três caminhos, todos só no Linux:

| Quem traz | Para quê |
|---|---|
| `warden-secrets` → `zbus-secret-service-keyring-store` → `secret-service` | cofre de chaves (Secret Service) |
| `tauri-plugin-single-instance` | uma cópia do app aberta por vez |
| `tauri-plugin-opener` | "mostrar na pasta" |

Não havia como atualizar em 27/12/2026 (o que mudou no dia seguinte está em "Quando retirar"):

- a correção só tinha sido publicada no 6.9.0; não havia 5.x corrigido;
- o `tauri-plugin-single-instance` e o `tauri-plugin-opener`, inclusive nas versões mais novas e nas prévias 3.0, exigem `zbus ^5.9`. Mesmo que o cofre fosse para o `zbus` 6, o 5 continuaria na árvore.

## Decisão

O `deny.toml` ignora o RUSTSEC-2026-0724, pelo mesmo mecanismo da exceção do RUSTSEC-2026-0706.

O Warden **passa** pelo trecho atingido quando roda no Linux. A exceção se apoia em o risco não alcançar o que o Warden distribui:

1. **O app do Windows não tem `zbus`.** `cargo tree -i zbus --target x86_64-pc-windows-msvc` não encontra nada, e o único instalador gerado é o do Windows (`bundle.targets: ["nsis"]`).
2. **Não há pacote para Linux** (SPEC §9): o Linux serve para desenvolvimento e CI.
3. **Numa cópia de desenvolvimento no Linux, o alcance é pequeno.** Os três caminhos usam só o barramento de sessão (`Connection::session`), nunca o do sistema: quem manda a mensagem é um programa que já roda com a mesma conta, e que, sem caixa de areia, já pode encerrar o Warden e ler o cofre destrancado.

## Risco aceito

Num Linux, um programa da mesma conta pode cortar a conexão. Lendo o código:

- **cofre:** a conexão é aberta uma vez, junto com o app, e não é reaberta; ler e gravar chaves falha até o Warden ser reiniciado. Nada é apagado;
- **instância única:** abrir o Warden de novo deixa de trazer a janela para a frente (a segunda cópia pode ficar esperando a primeira fechar; inferência, não reproduzida);
- **"mostrar na pasta":** cada chamada abre a própria conexão, então só aquela chamada é afetada.

## Quando retirar

O que acontecer primeiro:

- sair um `zbus` 5.x corrigido e o aviso passar a aceitá-lo ([pedido no `zbus`](https://github.com/z-galaxy/zbus/issues/2264), aberto em 27/12/2026): basta `cargo update -p zbus`;
- os dois plugins do Tauri publicarem versão com o `zbus` 6 ([pedido que reúne os plugins](https://github.com/tauri-apps/plugins-workspace/issues/3716), `tauri-apps/plugins-workspace#3716`; [PR do `single-instance`](https://github.com/tauri-apps/plugins-workspace/pull/3759), aberta nesta data), e o cofre ir junto (`secret-service` 6 e `zbus-secret-service-keyring-store` 2 já existem).

**Confira a cada versão** (`docs/ORQUESTRADOR.md` §8, "Ordem para publicar uma versão").

**Conferido em 28/12/2026, para a 1.1.5: a primeira condição foi cumprida, e a exceção fica só nesta versão.** O `zbus` 5.19.1 saiu nesse dia, com a correção, e o pedido no `zbus` foi fechado. Às 10h43 UTC, o aviso passou a aceitá-lo (`patched = ["^5.19.1", ">= 6.9.0"]`). A 1.1.5 sai mesmo assim com o 5.19.0:

- uma biblioteca publicada há horas não entra sem conferência (origem, diferença de código e CI);
- o instalador do Windows, que é o que se publica, não contém o `zbus`.

**Próximo passo, na versão seguinte:** conferir a 5.19.1, rodar `cargo update -p zbus --precise 5.19.1` (ou mais nova) e retirar a exceção do `deny.toml`. Não é preciso esperar os plugins do Tauri; o #3716 e a PR continuam abertos.

Antes da retirada, a exceção deixa de valer, e o aviso tem de ser resolvido, se o Warden passar a distribuir pacote para Linux ou a usar o barramento do sistema.

## Alternativas consideradas

- **Atualizar só o cofre para o `zbus` 6:** troca a versão maior de duas dependências do cofre e não tira o aviso.
- **Cópia própria do `zbus` 5.19.0 com a correção:** passaríamos a manter uma biblioteca de protocolo por um defeito que não chega a quem usa o Windows.
- **Tirar os plugins no Linux:** muda o comportamento do app.

## Consequências

- O `cargo deny` volta a passar.
- A exceção vale para o aviso, não para um caminho: uma dependência nova que use o `zbus` não será apontada por ele. Quando a exceção não for mais necessária, o `cargo deny` avisa que o aviso ignorado não foi encontrado, sem reprovar.
