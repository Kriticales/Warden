<!-- gerado por gera-pendentes.py -->

# O duplo clique da versão de teste volta a achar o instalador, e as ferramentas de conferência não falham à toa

- **Pacote:** `xtask-ci-e-instalador`
- **Gravidade mais alta:** média · **Achados:** 3 (gravidade: 1 média, 2 baixas)
- **Trabalho de conferir o conserto:** leve
- **Depende de:** nada
- **Vem antes de:** [`rust-formatacao`](rust-formatacao.md)

## O que o conserto pode alterar

- `xtask/src/preview.rs`
- `xtask/src/check.rs`
- `xtask/src/tasks/testes_longos.rs`
- `.github/workflows/ci.yml`
- `docs/DEV-WINDOWS.md`
- `docs/QUALITY.md`

## Notas do planejamento

Escritas por quem planejou, só por leitura. Confira no código antes de confiar.

Um commit por achado.

xtask-ci-1: --workflow ci.yml no gh run list e o mesmo filtro em choose_from_ci (workflow_name == "CI"), antes de `latest`, da contagem e de newer_unfinished. O FakeGh e o run_json dos testes já usam workflowName "CI". Se só houver execuções de outros workflows, vale a mensagem de 'ainda não rodou'. Tire o 'à noite' da frase de erro no fim de choose_from_ci. Acrescente teste que confere que ci.yml se chama 'CI', no estilo de os_nomes_existem_nos_workflows (testes_longos.rs).

xtask-ci-2: o xtask é a crate do workspace sem lib.rs. changed_packages já lê o cargo metadata: tire dali quais têm biblioteca (tipos lib, rlib, cdylib, staticlib e proc-macro; a warden-app conta). Função pura para os argumentos. O ramo --workspace (All) não tem o defeito. Prove também rodando `cargo xtask check --fast` nesta própria branch, se ela tiver só xtask e .github mudados; na branch da faixa, com outras crates alteradas, o caso não se reproduz: vale o teste da função pura.

xtask-ci-3: use o SHA no grupo quando a referência é a main; não use queue: max. Pull request e outras branches não mudam. O comentário do ci.yml já promete um instalador por commit na main, e a publicação (ADR-0077) usa o instalador que a CI testou naquele commit, o que reforça o conserto. As execuções da main passam a correr em paralelo: sem custo com o repositório público; gasta mais minutos se voltar a ser privado (dizer no comentário). Teste no xtask que lê o ci.yml.

Não dispare workflows nem publique nada. O actionlint roda na CI (job próprio); se não estiver na máquina, diga no relatório que não foi executado.

## Achados

### xtask-ci-1: preview --from-ci deixa de achar o instalador depois de cerca de 8 dias sem push na main

- **Gravidade:** média · **Esforço:** P · **Categoria:** bug
- **Onde:** `xtask/src/preview.rs:357`

**Resumo.** Depois de pouco mais de uma semana sem mudança na main, o duplo clique em versao-de-teste.cmd diz que não há instalador da CI, embora ele ainda exista no GitHub. Nada é instalado nem estragado, mas o caminho fácil do dono para testar para de funcionar.

**O defeito.** GhCli::run_list não filtra o workflow e choose_from_ci desiste depois de 10 execuções com sucesso. Desde a ADR-0075, as execuções agendadas de "Testes longos" (toda noite, verdes mesmo quando pulam os testes) e de "Kits" ocupam essas 10 vagas e nunca têm o artefato warden-windows-&lt;sha&gt;.

**Quando acontece.** Main sem push por uns 8 dias (7 noturnas + 1 semanal + 1 de Kits dão 9 sucessos por semana; uma execução manual antecipa). O dono dá duplo clique em scripts/versao-de-teste.cmd e recebe "Nenhuma execução da CI terminada com sucesso...", com o artefato ainda válido (30 dias).

**Prova.** xtask/src/preview.rs:48-49 (limites 30 e 10); :357-365 (gh run list só com --branch e --limit); :409-421 (conta toda execução success, sem olhar o workflow); .github/workflows/testes-longos.yml:28-34 (cron diário e semanal) e :44-47, :153, :167 (noite sem código novo pula os jobs e termina verde); .github/workflows/kits.yml:14-17; scripts/versao-de-teste.cmd:10 (entrada real). Consulta de leitura ao GitHub: a execução agendada de 23/12/2026 de "Testes longos" na main terminou success, e a main ficou sem push de 26/10 a 21/12/2026, então pausas assim acontecem. O teste confere_no_maximo_algumas_execucoes (preview.rs:1071) só usa execuções "CI" e não cobre a mistura; não há decisão registrada que justifique contar outros workflows (docs/DEV-WINDOWS.md:114 fala em execução da CI).

**Plano de conserto.** Em GhCli::run_list, acrescentar --workflow ci.yml aos argumentos do gh run list. Para o teste alcançar a regra, também ignorar em choose_from_ci as execuções cujo workflow_name não seja "CI", antes de latest, da contagem e de newer_unfinished. Corrigir a frase de erro (preview.rs:438-446), que ainda diz que o instalador é gerado "à noite".

**Teste que deve falhar antes do conserto.** Em xtask/src/preview.rs (mod tests): 12 execuções success com workflowName "Testes longos"/"Kits" sem artefato, seguidas de uma "CI" success com warden-windows-&lt;sha&gt;. choose_from_ci deve devolver a da CI. Hoje devolve erro.

**Risco do conserto.** Baixo. Renomear o ci.yml ou o nome "CI" quebraria o filtro; um teste como o os_nomes_existem_nos_workflows (testes_longos.rs) evita isso.

### xtask-ci-2: check --fast falha quando a única crate alterada é o xtask

- **Gravidade:** baixa · **Esforço:** P · **Categoria:** bug
- **Onde:** `xtask/src/check.rs:122`

**Resumo.** Não afeta quem usa o app. Quem altera só as ferramentas internas do projeto recebe uma falha falsa na conferência rápida, e os testes dessas ferramentas não rodam nela.

**O defeito.** O --fast passa --lib --bins com -p xtask, mas o xtask não tem biblioteca. O cargo recusa um --lib explícito quando nenhum dos pacotes escolhidos tem alvo de biblioteca; --no-tests=warn só vale depois da compilação.

**Quando acontece.** Numa branch que só mexe em xtask/ (e em arquivos fora das crates), cargo xtask check --fast mostra FALHOU em "testes unitários" com "no library targets found in package `xtask`". Se outra crate com biblioteca também mudou, o erro não ocorre.

**Prova.** xtask/src/check.rs:121-128 (argumentos fixos); :162-181 (packages_for devolve só {xtask}); xtask/Cargo.toml sem [lib] e xtask/src sem lib.rs; Cargo.toml da raiz:8 (o xtask é membro do workspace). No código-fonte do cargo (tag 0.98.0, src/cargo/ops/cargo_compile/unit_generator.rs:445-458), LibRule::True com a lista de bibliotecas vazia faz bail "no library targets found in package". Nenhum teste cobre a montagem dos argumentos: os de check.rs:253 em diante só testam packages_for. Não executei o cargo (proibido nesta revisão). O check completo e a CI (--workspace) não são afetados.

**Plano de conserto.** Em xtask/src/check.rs, extrair a montagem dos argumentos do nextest para uma função pura que receba as crates e se alguma tem biblioteca (pelos targets do cargo metadata já lido em changed_packages), e só incluir --lib quando houver. Manter --bins sempre.

**Teste que deve falhar antes do conserto.** Em xtask/src/check.rs (mod tests): para {xtask}, os argumentos não contêm --lib e contêm --bins; para {xtask, warden-core}, contêm os dois. Hoje, com a função extraída sem mudar o comportamento, a primeira afirmação falha.

**Risco do conserto.** Muito baixo: só muda a seleção no modo --fast. Cuidado para a warden-app contar como crate com biblioteca, qualquer que seja o crate-type.

### xtask-ci-3: Na main, um push novo cancela a CI que ainda esperava na fila

- **Gravidade:** baixa · **Esforço:** P · **Categoria:** concorrencia
- **Onde:** `.github/workflows/ci.yml:39`

**Resumo.** Não afeta o app instalado. Com três envios seguidos à main em cerca de uma hora, o do meio fica sem teste e sem instalador próprio; o último sempre roda, e o do meio pode ser rodado de novo à mão.

**O defeito.** Todos os pushes da main usam o grupo ci-refs/heads/main. cancel-in-progress: false protege só a execução em andamento; o GitHub guarda uma única pendente por grupo e cancela a anterior quando chega outra. Isso contraria o comentário do arquivo, que promete um instalador por commit enviado à main.

**Quando acontece.** Push A em andamento, push B na fila, push C chega: a CI de B é cancelada sem rodar. Publicar exatamente o commit B é recusado com "A CI do commit não passou (cancelled)" até alguém repetir a execução.

**Prova.** .github/workflows/ci.yml:36-44 (comentário e grupo sem o SHA); documentação do GitHub sobre concurrency: no modo padrão (queue: single), a pendente existente é cancelada e substituída; .github/workflows/testes-longos.yml:38-39 registra a mesma regra; .github/workflows/release.yml:102-117 e pre-versao.yml:103-118 só aceitam success. Ressalva: as execuções canceladas da main que conferi em detalhe (d82b1640 e ff1b5330, 22/12/2026) já estavam rodando, então não são exemplos deste caso; não achei ocorrência dele no histórico recente.

**Plano de conserto.** Em ci.yml, pôr o SHA no grupo quando a referência é a main: || github.ref == 'refs/heads/main' &amp;&amp; format('main-{0}', github.sha) || github.ref. Alternativa: queue: max só na main, que mantém uma execução por vez, mas o actionlint fixado pode ainda não conhecer a chave e ela não pode ser combinada com cancel-in-progress: true, usado nas outras branches.

**Teste que deve falhar antes do conserto.** Teste no xtask, no estilo de os_nomes_existem_nos_workflows (xtask/src/tasks/testes_longos.rs:761), que lê ci.yml e exige github.sha no grupo da main. Hoje falha.

**Risco do conserto.** Execuções da main passam a rodar em paralelo: mais máquinas ao mesmo tempo e, se o repositório voltar a ser privado, mais minutos gastos. Eventos de pull request e outras branches devem manter o grupo atual.
