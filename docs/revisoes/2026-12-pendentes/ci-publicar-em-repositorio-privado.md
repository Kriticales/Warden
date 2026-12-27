<!-- gerado por gera-pendentes.py -->

# Publicar uma versão continua funcionando se o repositório voltar a ser privado

- **Pacote:** `ci-publicar-em-repositorio-privado`
- **Gravidade mais alta:** baixa · **Achados:** 1 (gravidade: 1 baixa)
- **Trabalho de conferir o conserto:** leve
- **Depende de:** nada
- **Vem antes de:** [`rust-formatacao`](rust-formatacao.md)

## O que o conserto pode alterar

- `xtask/src/tasks/pre_versao.rs`
- `xtask/src/tasks/release.rs`
- `.github/workflows/release.yml`
- `.github/workflows/pre-versao.yml`
- `docs/QUALITY.md`

## Notas do planejamento

Escritas por quem planejou, só por leitura. Confira no código antes de confiar.

Sozinho e por último, para o orquestrador poder deixá-lo de fora: é PROVÁVEL (só acontece com o repositório privado; hoje é público, e a ADR-0076 prevê a volta) e mexe no caminho de publicação, que só se prova publicando.

Mudança mínima: em `conferir`, um passo separado com GH_TOKEN, sem compilação, que consulta matching-refs pela API, compara o nome EXATO (a API casa por prefixo: v1.1.1 também acha v1.1.10) e falha se a consulta falhar; em `publicar`, uma opção explícita do xtask que pula conferir_tag_livre. Conferido: hoje o ls-remote está dentro de um `if` no job conferir (erro 128 passa como 'tag não existe'), e o job publicar chama o xtask sem --dry-run, que roda o ls-remote de novo e para com erro. `entregar` tem dois chamadores (release.rs e pre_versao.rs); os argumentos dos dois comandos moram nesses mesmos arquivos. O uso local continua conferindo com ls-remote (teste existente em pre_versao.rs). A criação da tag pela API é atômica e continua sendo a garantia final. O token nunca entra num passo que compila. A consulta gh api é só leitura e pode ser ensaiada à mão com uma tag que existe (v1.1.1) e uma que não existe.

Não dispare workflows nem publique nada. O actionlint roda na CI; se não estiver na máquina, diga no relatório que não foi executado.

## Achados

### xtask-ci-4: Com o repositório privado, a Release e a pré-versão devem parar no git ls-remote sem credencial

- **Gravidade:** baixa · **Esforço:** P · **Categoria:** robustez
- **Onde:** `.github/workflows/release.yml:225`

**Resumo.** Hoje não acontece, porque o repositório é público. Se o dono o tornar privado de novo, a publicação de uma versão nova deve parar com erro antes de criar qualquer coisa.

**O defeito.** Os checkouts usam persist-credentials: false e a consulta da tag usa git ls-remote contra o origin, sem token. Em conferir, a falha de autenticação cai no ramo "a tag não existe"; em publicar, conferir_tag_livre do xtask propaga o erro e o job para.

**Quando acontece.** Repositório privado e Release disparada: conferir passa (sem ter conferido a tag de verdade) e publicar falha em "Montar a tag e as notas" com "could not read Username for 'https://github.com'". Nenhuma tag nem Release é criada ou sobrescrita.

**Prova.** .github/workflows/release.yml:74-77 e :189-199 (persist-credentials: false), :156 (ls-remote dentro do if), :225-226 (xtask sem --dry-run e passo sem token); xtask/src/tasks/pre_versao.rs:133-137 e :398-404 (ls-remote com ?); xtask/src/util.rs:144-157 (código de saída diferente de 0 vira erro); .github/workflows/pre-versao.yml:145, :178-188 e :215-216. Experimento local: git ls-remote --exit-code sem credencial num repositório inacessível do GitHub sai com 128. A criação da tag pela API é atômica (release.yml:238-251), por isso não há risco de sobrescrever. Situação atual: público (docs/ORQUESTRADOR.md:179), e a ADR-0076 prevê a volta ao privado.

**Plano de conserto.** Nos passos "conferir" de release.yml e pre-versao.yml, trocar o ls-remote por gh api repos/$GITHUB_REPOSITORY/git/matching-refs/tags/$tag com GH_TOKEN, comparando o nome exato e falhando se a consulta falhar. No xtask, acrescentar a entregar() uma opção explícita (por exemplo --tag-ja-conferida), usada só no job publicar, que pula conferir_tag_livre; a criação atômica pela API continua sendo a garantia final. Fazer a consulta com token num passo separado da compilação, para manter a regra de não expor o token a ela.

**Teste que deve falhar antes do conserto.** Teste no xtask que lê release.yml e pre-versao.yml e exige que não haja git ls-remote e que a chamada do xtask em publicar use a opção nova. Hoje falha. A prova de verdade é um disparo num repositório privado de teste.

**Risco do conserto.** Mexe no caminho de publicação, que só se prova publicando. matching-refs casa por prefixo (v1.1.1 também acha v1.1.10), então a comparação exata é obrigatória. Manter tag_existente_no_origin_e_recusada para o uso local.
