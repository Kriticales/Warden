# ADR-0077: a publicação usa o instalador que a CI já testou

- **Status:** aceita · **Data:** 2026-12-23 · **Origem:** pedido do dono · **Muda:** na [ADR-0075](0075-testes-longos-por-necessidade.md), só a repetição do Windows no `release.yml`; vale também para o `pre-versao.yml`

## Contexto

A Release exigia a CI verde no commit e, mesmo assim, repetia o `windows.yml` inteiro (check, cofre real, instalador e a instalação de prova) no mesmo commit. São de 50 a 75 minutos a mais por versão, sem nada novo testado. Na 1.1.1, a máquina do GitHub caiu aos 97 minutos dessa repetição, e a versão saiu 1h40 depois do que poderia.

## Decisão

- A Release e a pré-versão publicam o artefato `warden-windows-<sha>` da **execução da CI que elas já conferem**: push no `main`, exatamente aquele commit, terminada e verde.
- **O artefato existir é a prova de que o Windows passou.** O `comum.yml` só o publica depois do `cargo xtask check`, do cofre real, do build e do `verify-installer`.
- **Se a CI não guarda mais o instalador** (o GitHub o apaga depois de 30 dias), o job do Windows roda como antes: monta e testa tudo de novo no commit pedido.
- O resto não muda: commit no `main`, CI verde, completo verde (só na Release), tag que não existe e nada sobrescrito. O `download-artifact` confere o SHA-256 do artefato, e as notas levam o do `.exe`.

## Alternativas consideradas

- **Só montar de novo, sem repetir os testes:** o arquivo publicado não seria o que foi testado, e a compilação ainda levaria cerca de 20 minutos.
- **Guardar o instalador por mais de 30 dias:** a versão sai horas depois da CI; o caminho de reserva cobre o resto.

## O que se perde

- A repetição podia pegar, por acaso, um teste que falha às vezes. Isso continua com os testes longos, que rodam no mesmo commit antes da versão.
