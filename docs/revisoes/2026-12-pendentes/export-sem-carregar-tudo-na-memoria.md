<!-- gerado por gera-pendentes.py -->

# Exportar um pack com arquivos próprios enormes não enche a memória do computador

- **Pacote:** `export-sem-carregar-tudo-na-memoria`
- **Gravidade mais alta:** baixa · **Achados:** 1 (gravidade: 1 baixa)
- **Trabalho de conferir o conserto:** médio
- **Depende de:** `export-copia-e-indice` (já entrou), `export-zip-e-prism` (já entrou), `servidor-mundo-e-mods-manuais` (já entrou), [`processos-sem-chaves`](processos-sem-chaves.md) (pendente), [`exportar-sem-prender`](exportar-sem-prender.md) (pendente)
- **Vem antes de:** [`rust-formatacao`](rust-formatacao.md), [`testes-rust-firmes`](testes-rust-firmes.md)

## O que o conserto pode alterar

- `crates/warden-export/src/native.rs`: read_source e prepare_stage
- `crates/warden-export/src/prism/mod.rs`: a análise e a montagem do zip
- `crates/warden-export/src/server_pack/mod.rs`: a análise
- `crates/warden-export/src/formats/mod.rs`: a análise e a montagem do zip
- `crates/warden-export/src/formats/plan.rs`: read_contents e plan
- `crates/warden-export/src/prism/plan.rs`: PackPlan (overrides e read)
- `crates/warden-export/src/server_pack/content.rs`: refs
- `crates/warden-export/src/server_pack/overrides.rs`: read
- `crates/warden-export/src/lib.rs`: só o que se exporta, se o tipo de read_source mudar
- `crates/warden-export/tests/exportar_memoria.rs (no tronco; ainda não na main)`: a prova de memória, casos no fim
- `crates/warden-export/tests/formats/main.rs`: o que a assinatura nova pedir e casos no fim
- `crates/warden-export/tests/server_pack/main.rs`: o que a assinatura nova pedir e casos no fim
- `crates/warden-export/tests/native_conformance.rs`: casos novos, no fim
- `crates/warden-export/tests/prism/main.rs`: casos novos, no fim
- `apps/desktop/src-tauri/src/commands/prism.rs`: só a chamada da leitura
- `apps/desktop/src-tauri/src/commands/export_formats.rs`: só a chamada da leitura
- `apps/desktop/src-tauri/src/commands/server_pack.rs`: só a chamada da leitura, se a assinatura mudar
- `docs/DESEMPENHO.md`: a medida

## Notas do planejamento

Escritas por quem planejou, só por leitura. Confira no código antes de confiar.

EM DESTAQUE, A TRAVA DO PACK: read_source roda com a trava de leitura na mão e quem usa o resultado roda depois de soltá-la. NÃO leia da pasta viva do pack depois de soltar a trava: o conteúdo poderia ser de outro momento. O que for lido sob demanda vem da cópia de staging, nunca da pasta do pack. Nada muda em como a trava é pega, segurada ou solta; se o conserto parecer pedir isso, PARE e devolva.

Faça em duas partes, cada uma num commit que se sustenta sozinho: 1) as análises (Prism, servidor, lojas) guardam só o texto dos metadados e o tamanho dos outros arquivos; 2) os zips copiam da staging arquivo por arquivo. Se a primeira parte passar de umas 2 h, entregue só ela e diga o que ficou: o orquestrador abre outro pacote. É o último da onda: pode ficar fora da 1.1.4. O zip gerado tem de sair idêntico byte a byte ao de hoje. A prova de memória vai em crates/warden-export/tests/exportar_memoria.rs, que já existe no tronco: não crie outro alocador. No pacote para servidor, a geração usa os mesmos arquivos de server-overrides/ que a confirmação de licença leu (comentário em server_pack/mod.rs): isso continua valendo. A onda 4 (servidor-mundo-e-mods-manuais, exportar-sem-prender) mexe nos mesmos arquivos: o orquestrador não roda juntos.

## Achados

### pa-40: Exportar gasta muita memória em pack com arquivos próprios muito grandes

- **Gravidade:** baixa · **Esforço:** M · **Categoria:** desempenho
- **Onde:** `crates/warden-export/src/native.rs:257`
- **Também em:** `crates/warden-export/src/prism/mod.rs`, `crates/warden-export/src/server_pack/mod.rs`, `crates/warden-export/src/formats/mod.rs`, `apps/desktop/src-tauri/src/commands/prism.rs`, `apps/desktop/src-tauri/src/commands/export_formats.rs`, `crates/warden-export/src/formats/plan.rs:79`, `crates/warden-export/src/prism/plan.rs:50`, `crates/warden-export/src/server_pack/content.rs:187`, `crates/warden-export/src/server_pack/overrides.rs:20`, `crates/warden-export/tests/exportar_memoria.rs (no tronco)`

**Resumo.** Exportar um pack com arquivos próprios muito grandes (um mapa de 1 GB, por exemplo) usa muita memória do computador. Passa a copiar o arquivo sem carregá-lo inteiro.

**O defeito.** Exportar gasta muita memória em pack com arquivos próprios muito grandes

COMO ESTÁ HOJE (levantamento de 26/12/2026, sobre a 1.1.3, commit 5037aa18):

O pacote export-copia-e-indice tira a segunda cópia da exportação e as leituras da prévia (f-versoes-exportar-5 e export-8), e export-zip-e-prism tira os jars do pacote para servidor. Sobram, por escrito nas notas do pacote, as análises do Prism e do servidor e, no Prism e nos zips das lojas, staged.files inteiro na memória.

CONFERÊNCIA DO PLANEJADOR (por leitura do código; nada foi executado):

Conferido na 1.1.3: indexed_files e Staged.files levam os bytes de todos os arquivos. export-copia-e-indice já entrou no tronco (26/12, commits d7c142fc e b0e6af19) e mudou native.rs: a prévia lê só os tamanhos e a exportação não guarda mais o pack duas vezes. O que sobra só se sabe relendo depois de export-zip-e-prism.

SEGUNDA PASSADA DO PLANEJADOR (depois da crítica; por leitura, no tronco aa6cc159):

Quem monta e recebe o mapa com o conteúdo inteiro também está em formats/plan.rs (read_contents e plan), prism/plan.rs (overrides e PackPlan::read), server_pack/content.rs (refs) e server_pack/overrides.rs (read): entraram na posse, com os testes que os usam. O teste de memória já existe no tronco (veio com export-copia-e-indice).

**Quando acontece.** Pack com um mapa ou resource pack próprio de 1 GB: abrir a aba do Prism ou gerar a instância ainda carrega 1 GB.

**Prova.** Leitura do código da 1.1.3, com os trechos citados na descrição. Nada foi executado, salvo onde a descrição diz o contrário (placar da CI, logs, experimento).

**Plano de conserto.** Depois dos dois pacotes: read_source devolve caminho + tamanho e lê sob demanda; analyze_prism_files, analyze_server_pack_files e analyze_format_files pedem só o texto dos metadados; os build_zip do Prism e dos formatos copiam do staging arquivo por arquivo.

**Teste que deve falhar antes do conserto.** Em crates/warden-export/tests/exportar_memoria.rs (já no tronco, com o alocador que conta os bytes vivos): a análise do Prism, a do servidor e a das lojas sobre o pack de 32 MiB próprios têm pico bem menor que o conteúdo. Hoje carregam o pack inteiro. Na segunda parte, o mesmo para os zips.

**Risco do conserto.** Mexe na leitura feita com a trava (read_source roda com ela): os bytes lidos sob demanda depois de soltá-la podem ser de outro momento. DESTACAR: ler do staging, nunca da pasta viva. Se não houver folga para a 1.1.4, pode esperar.

**De onde veio.** docs/versoes/1.1.3.md:218 (item notas-43 de pendentes/a/levantamento)
