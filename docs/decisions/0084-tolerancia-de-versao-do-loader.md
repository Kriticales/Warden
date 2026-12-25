# ADR-0084: a análise das versões segue a tolerância do próprio loader

- **Status:** aceita · **Data:** 2026-12-24 · **Origem:** decisão técnica (revisão completa de 24/12/2026, achado diag-pretest-grafo-2)

## Contexto

Mods feitos para o NeoForge 1.21.1, como JEI, Iris e XaeroPlus, declaram `[1.21,1.21.1)` para o Minecraft. Comparada só com a versão exata, a faixa recusa a 1.21.1, e o Warden barrava o teste (`E_MCVERSION`) de mods que o jogo carrega. O Forge e o NeoForge têm uma tabela para isso, a `VersionSupportMatrix`: quando a faixa recusa a versão instalada, eles ainda aceitam o mod se ela contiver uma das versões da tabela.

## Decisão

- `warden_jarmeta::LoaderTolerance` repete a tabela. Fonte: `VersionSupportMatrix.java` de `neoforged/FancyModLoader` (branches `1.21.1` e `main`) e de `MinecraftForge/MinecraftForge` (branches `1.16.x`, `1.19.2`, `1.20.1` e `1.21.1`), lidas em 24/12/2026.

| Loader e Minecraft | A partir de | Também aceita do Minecraft | Também aceita do loader |
|---|---|---|---|
| NeoForge 1.21.1 | todas as publicadas (21.1.1) | 1.21 | 21.0.166 |
| NeoForge 1.21.8 | todas as publicadas (21.8.0-beta) | 1.21.7 | 21.7.26-beta |
| Forge 1.16.4 | 35.0.5 | 1.16.3 | 34.1.42 |
| Forge 1.16.5 | 36.0.0 (todas) | 1.16.3, 1.16.4 | 34.1.42, 35.1.37 |
| Forge 1.19.2 | 43.0.3 | 1.19.1 | 42.0.9 |
| Forge 1.20.1 | 47.2.16 | nenhuma | 47.1.79 |
| Forge 1.21.1 | 52.0.1 | 1.21 | 51.0.33 |

- Cada linha vale só a partir da versão do loader que a trouxe: o Forge 47.2.0 recusa um mod `[47.1,47.2)` que o 47.2.16 aceita. A prova da coluna "A partir de" é o código compilado dos jars publicados no Maven de cada loader: a classe `VersionSupportMatrix` tem a linha na versão indicada e não tem na publicada antes dela (no Forge 1.20.1, a 47.2.14: a 47.2.15 não foi publicada). O changelog do Forge só confirmou a 47.2.16 (#9805); para atualizar a tabela, confira os jars.
- Vale para as faixas Maven (`mods.toml` e `neoforge.mods.toml`), nas regras `E_MCVERSION` e `E_LOADERVERSION` e na versão do Minecraft ao adicionar um arquivo do computador. As faixas do Fabric não mudam: a tabela é só do Forge e do NeoForge.
- Vale também para a etiqueta da loja (`game_versions` do Modrinth e da CurseForge), quando o arquivo está marcado para o loader do pack: muitos autores marcam só 1.21 num mod que roda na 1.21.1. A faixa do jar é conferida à parte, e o jar que o loader recusa continua acusado. Resource packs, shaders e a busca da página Adicionar não usam a tabela.
- Um mod aceito pela tabela não gera achado nenhum, nem aviso: para o jogo, ele é compatível.

## Alternativas consideradas

- **Rebaixar para aviso qualquer diferença só na correção (1.21 e 1.21.1):** esconderia mods que o loader recusa de verdade, como um `[1.21.4]` num pack 1.21.5.
- **Ler a tabela do loader instalado:** ela está no código compilado, não num arquivo de dados.

## Consequências

- Uma versão nova do loader com tolerância pede uma linha nova na tabela, com a versão em que ela começou. Sem ela, o Warden volta a acusar os mods dessa versão, mas não deixa passar nenhum problema.
- A tolerância da linguagem do loader (`javafml`, no Forge) ficou de fora: o app não informa a versão da linguagem, e a regra não roda sem ela.
