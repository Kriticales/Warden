<!-- gerado por gera-pendentes.py -->

# Depois de voltar uma versão, os mundos de teste não entram na próxima versão salva

- **Pacote:** `versoes-mundos-fora-da-versao-salva`
- **Gravidade mais alta:** média · **Achados:** 1 (gravidade: 1 média)
- **Trabalho de conferir o conserto:** médio
- **Depende de:** nada
- **Vem antes de:** [`remover-e-lixeira`](remover-e-lixeira.md), [`rust-formatacao`](rust-formatacao.md), [`versoes-remover-sem-ler-tudo`](versoes-remover-sem-ler-tudo.md)

## O que o conserto pode alterar

- `crates/warden-versioning/src/worktree.rs`: unsaved_changes e o corte pelas regras em memória
- `crates/warden-versioning/src/repo.rs`: stage_all (o mesmo corte ao pôr no índice)
- `crates/warden-versioning/tests/restauracao.rs`: casos novos, no fim
- `crates/warden-versioning/tests/versoes.rs`: casos novos, no fim
- `crates/warden-packwiz/src/hygiene.rs`: só expor as linhas do modelo que o corte usa, se preciso
- `docs/ARCHITECTURE.md`: a seção do versionamento
- `docs/decisions/ (novo)`: uma ADR com a regra e as exceções

## Notas do planejamento

Escritas por quem planejou, só por leitura. Confira no código antes de confiar.

O levantamento errou num ponto: Salvar versão usa stage_all (repo.rs), não unsaved_changes. O corte tem de ser UMA função usada nos dois; confira depois de salvar que não sobra nenhuma "alteração não salva". Em stage_all, o corte é feito DENTRO do callback do index.add_all (devolver 1 pula o caminho), antes de o conteúdo ser gravado. Tirar os mundos do índice depois do add_all não serve: o conteúdo já teria ido para dentro do .git, que continuaria crescendo. Teste: depois de salvar, conferir no odb que o blob do mundo não existe, como já fazem dois testes de restauracao.rs ("o mundo foi copiado para dentro do .git"). Só arquivo NOVO nas pastas /saves/, /screenshots/, /logs/ e /crash-reports/ é cortado; o que já está no histórico continua como está. Exceções: caminho que está no index.toml do pack e caminho que o .gitignore da pasta libera com "!". Atenção, a confirmar com teste: na libgit2 as regras em memória (add_ignore_rule) parecem ganhar das do .gitignore, então a exceção do "!" precisa ser conferida à parte. snapshot_tree (ponto de segurança) usa unsaved_changes: rode restauracao.rs inteiro. Meça a lista de alterações num pack grande antes e depois: ela roda a toda hora. A trava do pack não muda.

## Achados

### pa-30: Depois de voltar para uma versão antiga sem a regra dos mundos, Salvar versão inclui os mundos

- **Gravidade:** média · **Esforço:** M · **Categoria:** integridade-de-dados
- **Onde:** `crates/warden-versioning/src/worktree.rs:177`
- **Também em:** `crates/warden-versioning/src/repo.rs:312`, `crates/warden-versioning/src/versions.rs:305`, `crates/warden-versioning/tests/restauracao.rs`, `crates/warden-packwiz/src/hygiene.rs`, `docs/ARCHITECTURE.md`

**Resumo.** Depois de voltar para uma versão antiga do pack, os mundos de teste podem entrar na próxima versão salva e ficar no Histórico para sempre, e ir para o GitHub junto. Deixam de entrar.

**O defeito.** Depois de voltar para uma versão antiga sem a regra dos mundos, Salvar versão inclui os mundos

COMO ESTÁ HOJE (levantamento de 26/12/2026, sobre a 1.1.3, commit 5037aa18):

Só snapshot_tree_for_restore tira o que o .gitignore do HEAD exclui (drop_ignored_by_versions, worktree.rs:201). save_version e a lista de alterações usam unsaved_changes sem esse corte.

CONFERÊNCIA DO PLANEJADOR (por leitura do código; nada foi executado):

CORREÇÃO AO LEVANTAMENTO: save_version NÃO usa unsaved_changes; usa stage_all (crates/warden-versioning/src/repo.rs:312), que faz index.add_all(["*"]). O corte tem de valer nos DOIS lugares, pela mesma função: só em unsaved_changes, os mundos continuariam entrando na versão; só em stage_all, a tela mostraria alterações que nunca somem. stage_all também roda ao criar a primeira versão (repo.rs:207).

**Quando acontece.** Pack importado cuja versão 1.0 não tinha /saves/ no .gitignore. Voltar para ela troca o .gitignore; os mundos aparecem como arquivos novos e o Salvar versão os grava no Histórico para sempre (e o envio ao GitHub os leva).

**Prova.** Leitura do código da 1.1.3, com os trechos citados na descrição. Nada foi executado, salvo onde a descrição diz o contrário (placar da CI, logs, experimento).

**Plano de conserto.** CORRIGIDO PELO PLANEJADOR: aplicar o corte numa função só, usada em unsaved_changes (worktree.rs) E em stage_all (repo.rs), que é por onde Salvar versão grava. Em stage_all, o corte é feito DENTRO do callback do index.add_all (devolver 1 pula o caminho), antes de o conteúdo ser gravado. Tirar os mundos do índice depois do add_all não serve: o conteúdo já teria ido para dentro do .git, que continuaria crescendo. O resto vale como abaixo.

worktree.rs: em unsaved_changes, tirar os arquivos NOVOS que as regras do modelo do Warden para dados do jogo (/saves/, /screenshots/, /logs/, /crash-reports/) excluem, a menos que o caminho esteja no index.toml do pack ou o .gitignore da pasta o libere com "!". Reusar drop_ignored_by, que já trabalha com regras em memória. Só usar as do HEAD não basta: depois do primeiro Salvar, o HEAD passa a ter o .gitignore antigo. Registrar em ADR nova ou nota na de versões.

**Teste que deve falhar antes do conserto.** warden-versioning/tests/restauracao.rs: versão 1 sem .gitignore, versão 2 com ele, mundo em saves/, voltar para a 1, salvar versão: a árvore nova não pode ter saves/. Hoje tem. Depois de salvar, conferir no odb que o blob do mundo não existe, como já fazem dois testes de restauracao.rs ("o mundo foi copiado para dentro do .git").

**Risco do conserto.** Um pack que distribui um mundo de propósito: por isso a exceção do index.toml. Arquivo já no histórico não muda. Conferir o custo em pack grande (o bench de alterações).

**De onde veio.** docs/versoes/1.1.3.md:191 (item notas-13 de pendentes/a/levantamento)
