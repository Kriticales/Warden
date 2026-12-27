<!-- gerado por gera-pendentes.py -->

# Um mod em .zip não impede mais a verificação completa do pack

- **Pacote:** `diagnostico-mod-em-zip`
- **Gravidade mais alta:** média · **Achados:** 2 (gravidade: 1 média, 1 baixa)
- **Trabalho de conferir o conserto:** grande
- **Depende de:** [`curseforge-chave-e-cliente`](curseforge-chave-e-cliente.md) (pendente), `diag-aviso-ignorado-que-vira-erro` (já entrou), [`diag-fabric-api-com-o-connector`](diag-fabric-api-com-o-connector.md) (pendente), [`diag-dependencia-num-cartao-so`](diag-dependencia-num-cartao-so.md) (pendente), [`diagnostico-dependencias-certas`](diagnostico-dependencias-certas.md) (pendente)
- **Vem antes de:** [`diagnostico-desligado-ou-sem-loja`](diagnostico-desligado-ou-sem-loja.md), [`diagnostico-relatorio-por-modo`](diagnostico-relatorio-por-modo.md), [`fim-do-teste-sem-espera`](fim-do-teste-sem-espera.md), [`rust-formatacao`](rust-formatacao.md), [`travou-causa-certa`](travou-causa-certa.md)

## O que o conserto pode alterar

- `apps/desktop/src-tauri/src/commands/graph.rs`: pb-20: 1) graph.rs: jar_locations aceita .zip quando item.kind é Mod (warden_jarmeta::read_jar_file abre qualquer zip), o que também serve ao grafo e ao…; pb-21: teste: commands/graph.rs, tests: gravar um arquivo de inferidas ilegível (uma pasta com esse nome), montar o grafo com todos os jars antigos e…
- `apps/desktop/src-tauri/src/commands/diagnostics/input.rs`: pb-20: 2) input.rs: separar "não baixado" (mantém a rápida) de "presente mas ilegível" (segue a completa sem os metadados daquele mod e sem acusar faltas…
- `apps/desktop/src-tauri/src/commands/diagnostics/tests.rs`: pb-20: teste: diagnostics/tests.rs: pack Forge 1.7.10 com um mod .zip e dois .jar presentes e um id duplicado; hoje a passagem sai Quick, depois Complete…
- `crates/warden-diagnostics/src/pretest/rules.rs`: pb-20: 1) graph.rs: jar_locations aceita .zip quando item.kind é Mod (warden_jarmeta::read_jar_file abre qualquer zip), o que também serve ao grafo e ao…

## Notas do planejamento

Escritas por quem planejou, só por leitura. Confira no código antes de confiar.

Comum em packs 1.7.10 e 1.12.2. Zip em mods/ que não é mod fica sem metadados e não pode virar erro. O teste de is_jar em commands/graph.rs (perto da linha 755) muda de propósito. DE CARONA (só comentário, no mesmo commit do achado mais próximo): commands/graph.rs:428: o comentário manda usar a leitura com a trava na mão, contra a ADR-0078.

ARQUIVOS DIVIDIDOS (o que veio antes já está no tronco: releia o arquivo; do que vem depois, não faça a parte): input.rs depois de curseforge-chave-e-cliente e antes de diagnostico-desligado-ou-sem-loja, fim-do-teste-sem-espera; diagnostics/tests.rs depois de curseforge-chave-e-cliente, diag-aviso-ignorado-que-vira-erro, diag-fabric-api-com-o-connector, diag-dependencia-num-cartao-so, diagnostico-dependencias-certas e antes de diagnostico-desligado-ou-sem-loja, travou-causa-certa, diagnostico-relatorio-por-modo; rules.rs depois de diag-fabric-api-com-o-connector, diag-dependencia-num-cartao-so, diagnostico-dependencias-certas e antes de diagnostico-desligado-ou-sem-loja.

## Achados

### pb-20: Um único mod em .zip (comum no 1.7.10 e 1.12.2) impede a verificação completa do pack inteiro, para sempre

- **Gravidade:** média · **Esforço:** M · **Categoria:** diagnostico
- **Onde:** `apps/desktop/src-tauri/src/commands/graph.rs:174`

**Resumo.** Basta um mod em .zip, comum no Minecraft antigo, para o Warden nunca fazer a verificação completa do pack: ele fica para sempre na rápida, que vê menos problemas.

**O defeito.** Um único mod em .zip (comum no 1.7.10 e 1.12.2) impede a verificação completa do pack inteiro, para sempre. Onde: apps/desktop/src-tauri/src/commands/graph.rs:174. Avisos do pacote: Comum em packs 1.7.10 e 1.12.2. Zip em mods/ que não é mod fica sem metadados e não pode virar erro. O teste de is_jar em commands/graph.rs (perto da linha 755) muda de propósito. DE CARONA (só comentário, no mesmo commit do achado mais próximo): commands/graph.rs:428: o comentário manda usar a leitura com a trava na mão, contra a ADR-0078.

**Quando acontece.** Pack 1.7.10 com um mod distribuído em .zip em mods/. Conflitos, Java e dependências lidos dos jars nunca são conferidos em nenhum mod, e a tela promete que serão.

**Prova.** CONFERIDO PELO PLANEJADOR no código de 5037aa18: Li jar_locations (graph.rs:174: devolve vazio se não é .jar) e input.rs:335-349 (faltou um jar, a passagem vira Quick). | LEVANTAMENTO: Vale: jar_locations (graph.rs:174) devolve lista vazia para o que não é .jar; build_input (input.rs:349-366) troca a passagem completa pela rápida se falta o jar de qualquer mod. O inventário aceita .zip como mod (inventory.rs:334). O texto da tela (diagnostico.ts:37) diz que a completa "roda ao clicar em Testar", o que nunca acontece nesses packs.

**Plano de conserto.** 1) graph.rs: jar_locations aceita .zip quando item.kind é Mod (warden_jarmeta::read_jar_file abre qualquer zip), o que também serve ao grafo e ao raio-x. 2) input.rs: separar "não baixado" (mantém a rápida) de "presente mas ilegível" (segue a completa sem os metadados daquele mod e sem acusar faltas que ele poderia atender: rebaixar as faltas a "não confirmada", como as regras já fazem).

**Teste que deve falhar antes do conserto.** diagnostics/tests.rs: pack Forge 1.7.10 com um mod .zip e dois .jar presentes e um id duplicado; hoje a passagem sai Quick, depois Complete com E_DUPLICATE_ID. Outro caso com um jar corrompido.

**Risco do conserto.** Zip em mods/ que não é mod fica sem metadados: não pode virar erro. O teste graph.rs:755 (is_jar de a.zip) precisa mudar. Medir o ganho em pack grande.

**De onde veio.** levantamento dos pendentes de 26/12/2026: s2-44 (&lt;registros da revisão&gt;/pendentes/sobras-2612.md:719)

### pb-21: O grafo sem as ligações descobertas nos testes fica guardado até o app reabrir

- **Gravidade:** baixa · **Esforço:** P · **Categoria:** diagnostico
- **Onde:** `apps/desktop/src-tauri/src/commands/graph.rs:475-499`

**Resumo.** Se o arquivo das ligações descobertas nos testes não puder ser lido uma vez, o grafo fica incompleto até você reabrir o app.

**O defeito.** O grafo sem as ligações descobertas nos testes fica guardado até o app reabrir. Onde: apps/desktop/src-tauri/src/commands/graph.rs:475-499. Avisos do pacote: Comum em packs 1.7.10 e 1.12.2. Zip em mods/ que não é mod fica sem metadados e não pode virar erro. O teste de is_jar em commands/graph.rs (perto da linha 755) muda de propósito. DE CARONA (só comentário, no mesmo commit do achado mais próximo): commands/graph.rs:428: o comentário manda usar a leitura com a trava na mão, contra a ADR-0078.

**Quando acontece.** No Windows o antivírus segura por um instante o arquivo das ligações inferidas quando o grafo é montado. Se os jars estão todos lidos, o grafo incompleto vira duradouro: "quem depende deste mod" e o aviso ao Remover ficam sem essas ligações até um arquivo mudar ou o app reabrir.

**Prova.** Do levantamento (leitura do código; o planejador não reconferiu, gravidade baixa): Lido: lasting é calculado antes do match de InferredStore::load, e o ramo Err só avisa no log. O tropeço de leitura em si não foi reproduzido.

**Plano de conserto.** Em graph_parts_from, calcular lasting depois do match e torná-lo falso no ramo Err. Assim vale o prazo CACHE_TTL que já existe.

**Teste que deve falhar antes do conserto.** commands/graph.rs, tests: gravar um arquivo de inferidas ilegível (uma pasta com esse nome), montar o grafo com todos os jars antigos e conferir que a entrada do cache tem lasting falso; hoje sai verdadeiro.

**Risco do conserto.** Mínimo: no erro, o grafo é refeito a cada 5 minutos. Trava do pack não muda.

**De onde veio.** levantamento dos pendentes de 26/12/2026: s3-1 (pendentes/sobras-2612.md:1075-1076)
