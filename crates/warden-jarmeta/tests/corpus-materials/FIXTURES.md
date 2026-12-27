# Corpus de materiais (W-09)

Jars reais da leitura de materiais e da análise dos itens repetidos entre mods (SPEC T32, CA-T32-01 a CA-T32-03). Escolhidos em 2026-12-27.

## O que está aqui

- `corpus.json`: um item por jar, no mesmo formato do corpus da P1-06 (`../corpus/FIXTURES.md`): projeto, versão, URL, **sha1**, tamanho, licença declarada e página.
- `leituras/<nome>.json`: o que `warden_jarmeta::materials::read_materials` tira do jar: IDs de itens e de blocos, nomes de tags e caminhos dos arquivos. São fatos sobre o jar, sem texto nem imagem do mod. A `warden-diagnostics` (`tests/duplicates.rs`) usa estas leituras, para testar a análise com o conteúdo real sem baixar nada.
- `jars/<nome>/`: os arquivos do **estanho** (tags, geração de minério, ligação com o bioma, modelos), copiados **sem alteração** dos jars com licença MIT.
- `LICENSE-MIT.txt`: a licença e os autores dos quatro mods de onde vêm esses arquivos.
- `.gitattributes`: os arquivos copiados ficam com os bytes originais.

Os jars **não** são versionados, e dos que não têm licença MIT (Thermal Foundation, Immersive Engineering, AlmostUnified, UniDict) não há nenhum arquivo copiado: o repositório é público.

## Cobertura

| Grupo | Jars | Para quê |
|---|---|---|
| Forge 1.20.1 | Mekanism, Thermal Foundation, Immersive Engineering, AlmostUnified | tags `forge:`, `forge/biome_modifier`, o estanho em dois mods, pack já unificado |
| NeoForge 1.21.1 | Mekanism, Immersive Engineering, AlmostUnified | tags `c:` na pasta `tags/item`, `neoforge/biome_modifier` |
| Fabric 1.20.1 e 1.21.1 | Tech Reborn, Modern Industrialization, Mythic Metals, AlmostUnified | tags `c:<material>_<tipo>s`, minério sem ligação declarada, tag que cita outra tag |
| Forge 1.12.2 e 1.7.10 | Mekanism, Thermal Foundation, UniDict | nomes do dicionário de minérios nos `.lang`, geração da CoFH, ID do UniDict nos dois Minecraft |

## Como atualizar

1. Mude o `corpus.json`.
2. `WARDEN_JARMETA_ATUALIZAR_CORPUS=1 cargo nextest run -p warden-jarmeta --test materials_corpus --run-ignored only` baixa os jars (cache em `target/tmp/jarmeta-corpus`, sha1 conferido) e refaz `leituras/` e `jars/`.
3. Revise o diff antes de commitar.

Sem a variável, `cargo xtask test-network` confere que o que está versionado continua igual ao que sai dos jars reais.
