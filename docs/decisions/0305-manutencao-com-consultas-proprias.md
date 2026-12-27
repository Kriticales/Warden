# ADR-0305: a manutenção dos mods faz as próprias consultas, fora do relatório do pré-teste

- **Status:** aceita · **Data:** 2026-12-27 · **Origem:** decisão técnica (tarefa W-04); detalha a [0042](0042-manutencao-e-substitutos.md) e muda o primeiro item da ARCHITECTURE §21.2

## Contexto

A ARCHITECTURE §21.2 previa a manutenção dentro do produtor de atualizações (P1-12), com um `GET /projects?ids=` servindo aos dois. Na prática, as duas verificações têm regras diferentes. A de atualizações segue o intervalo escolhido nas Configurações e pode ficar desligada. A da manutenção tem frequência própria (T29): uma vez a cada 24 h no Modrinth, uma vez por execução na CurseForge. As duas começam ao mesmo tempo quando o pack abre, então uma não encontra pronta a resposta da outra. E o relatório do pré-teste vai para o disco, onde nenhum dado da CurseForge pode ir.

## Decisão

1. **Comando próprio, `maintenance_check`,** pedido pela interface ao abrir o pack, junto com a verificação de atualizações, e por **Verificar agora**.
2. **Lotes próprios.** No Modrinth, os projetos em lotes de 300 e os hashes em lotes de 1000, um por tipo de hash: no máximo três consultas para 300 mods, a meta da SPEC §8.
3. **Resultado fora do relatório do pré-teste.** O do Modrinth fica no cache de metadados (`maintenance-v1/{pack}`); o da CurseForge, só na memória. As regras `*_MAINT_*` usam o mesmo formato de achado, com o mesmo "Ignorar neste pack".
4. **Data do "sem atualização" no Modrinth:** a `updated` do projeto, que já vem no lote de projetos (ARCHITECTURE §21.2).

## Alternativas consideradas

- Compartilhar as respostas com a verificação de atualizações: economizaria até duas consultas por dia e exigiria fazer uma esperar pela outra, inclusive quando a de atualizações está desligada.
- Pedir as versões de cada projeto para saber a data da versão mais recente: uma consulta por mod, contra a meta de consultas em lote.

## Consequências

- Ao abrir o pack saem os lotes das duas verificações.
- A `updated` do Modrinth também muda quando o autor edita a página. Um mod parado cuja página foi editada há pouco não aparece como "sem atualização"; o contrário não acontece.
- O Publicar (W-03) e o painel "Verificações do pack" (W-11) chamam a mesma verificação.
