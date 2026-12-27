<!-- gerado por gera-pendentes.py -->

# Fechar o Warden espera a criação de um pack terminar, mostra o aviso na tela, e downloads cortados não ficam no disco

- **Pacote:** `app-fechar-espera-criar-pack`
- **Gravidade mais alta:** média · **Achados:** 3 (gravidade: 1 média, 2 baixas)
- **Trabalho de conferir o conserto:** médio
- **Depende de:** `packs-janela-nao-trava` (já entrou), `app-abre-e-limpa-sobras` (já entrou), [`curseforge-chave-e-cliente`](curseforge-chave-e-cliente.md) (pendente)
- **Vem antes de:** [`apagar-e-recriar-pack`](apagar-e-recriar-pack.md), [`fechar-espera-a-janela`](fechar-espera-a-janela.md), [`importar-tela`](importar-tela.md), [`java-escolha-e-download`](java-escolha-e-download.md), [`rust-formatacao`](rust-formatacao.md)

## Nota de 27/12/2026, depois da 1.1.4

O pacote `app-abre-e-limpa-sobras` entrou na 1.1.4 e mudou dois pontos do que está escrito abaixo. Primeiro: a limpeza da abertura ficou em `apps/desktop/src-tauri/src/startup_cleanup.rs`, não em `state.rs`; é lá que `cache/links` teria de entrar. Segundo: ele fez a parte opcional. Uma pasta `.warden-creating-<id>` com mais de 24 horas, na pasta padrão dos packs, é apagada na abertura; as de fora da pasta padrão continuam no disco. O relatório citado (`consertos2/app-abre-e-limpa-sobras.md`) ficou fora do repositório: o que importa dele está nas notas da 1.1.4 e na §5 do registro da revisão.

## O que o conserto pode alterar

- `apps/desktop/src-tauri/src/commands/quit.rs`: o guarda de gravação sem pack e trazer a janela de volta; testes no fim
- `apps/desktop/src-tauri/src/commands/packs.rs`: só o corpo de pack_create e de pack_import
- `apps/desktop/src-tauri/src/lib.rs`: só extrair a função que traz a janela para a frente
- `apps/desktop/src-tauri/src/state.rs`: só incluir cache/links na limpeza da abertura; testes no fim
- `apps/desktop/src-tauri/src/commands/add_link.rs`: tirar o Once de link_staging
- `docs/decisions/0122-fechar-espera-a-gravacao.md`: uma nota

## Notas do planejamento

Escritas por quem planejou, só por leitura. Confira no código antes de confiar.

Três commits, um por achado. EM DESTAQUE, A TRAVA DO PACK: nada muda nela; o guarda novo é um contador do fechamento, não uma trava, e pack_create e pack_import continuam sem pegar trava (Rule::NoLock). Segure o guarda só em volta da gravação, nunca durante as consultas à internet, e solte-o também quando der erro (Drop). Veja se há outros comandos que gravam sem operação nem trava (por exemplo, localizar a pasta de um pack) e diga no relatório; não os inclua sem precisar. A volta da janela minimizada só se vê de verdade no Windows. Em state.rs, reaproveite a limpeza que app-abre-e-limpa-sobras criou para cache/staging. O que sobra: este pacote evita que o X corte a criação, mas não apaga a pasta .warden-creating-&lt;id&gt; deixada por "Fechar mesmo assim", por falta de energia ou por versão antiga. Ela só some se app-abre-e-limpa-sobras tiver feito a parte opcional dele (t-arquivos-windows-7). Leia o relatório daquele pacote (consertos2/app-abre-e-limpa-sobras.md) e diga no seu, em "Para as notas da versão", se a frase da 1.1.3 sobre a pasta provisória pela metade ainda vale.

## Achados

### pa-32: Fechar o Warden durante a criação de um pack, ou ao abrir uma pasta de pack pela primeira vez, corta a gravação

- **Gravidade:** média · **Esforço:** P · **Categoria:** integridade-de-dados
- **Onde:** `apps/desktop/src-tauri/src/commands/packs.rs:143`
- **Também em:** `apps/desktop/src-tauri/src/commands/quit.rs`, `docs/decisions/0122-fechar-espera-a-gravacao.md`

**Resumo.** Fechar o Warden enquanto um pack é criado, ou quando uma pasta é aberta como pack pela primeira vez, corta a gravação no meio. O Warden passa a esperar terminar.

**O defeito.** Fechar o Warden durante a criação de um pack, ou ao abrir uma pasta de pack pela primeira vez, corta a gravação

COMO ESTÁ HOJE (levantamento de 26/12/2026, sobre a 1.1.3, commit 5037aa18):

pack_create e pack_import não abrem operação nem pegam trava; quit.rs:77 (unfinished_work) só olha operations.list() e locks.writing().

CONFERÊNCIA DO PLANEJADOR (por leitura do código; nada foi executado):

Conferido: pack_create e pack_import não abrem operação nem pegam trava, e unfinished_work só olha essas duas coisas.

**Quando acontece.** Clicar em Criar e no X em seguida: o app fecha no meio de create::create e deixa a pasta .warden-creating-&lt;id&gt; pela metade. Ao importar com os arquivos de controle, a pasta da pessoa pode ficar só com parte deles.

**Prova.** Leitura do código da 1.1.3, com os trechos citados na descrição. Nada foi executado, salvo onde a descrição diz o contrário (placar da CI, logs, experimento).

**Plano de conserto.** quit.rs: um guarda de gravação sem pack (contador no QuitHub, hold_writing()) que unfinished_work conta como Writing. packs.rs: segurar o guarda só em volta de create::create (depois das consultas do catálogo) e de open::import. Não abre entrada em Tarefas nem pega trava. Nota na ADR-0122.

**Teste que deve falhar antes do conserto.** Em quit.rs: com o guarda na mão, answer_close devolve Wait{Saving}; solto, Close. E um teste que chama o corpo de pack_create com um packwiz lento e confere que unfinished_work é Writing durante a gravação.

**Risco do conserto.** create usa um CancellationToken que ninguém cancela: se o packwiz prender, vale a pergunta "Fechar mesmo assim" de 30 s, que já existe. Não muda a trava do pack. O que sobra: este pacote evita que o X corte a criação, mas não apaga a pasta .warden-creating-&lt;id&gt; deixada por "Fechar mesmo assim", por falta de energia ou por versão antiga. Ela só some se app-abre-e-limpa-sobras tiver feito a parte opcional dele (t-arquivos-windows-7).

**De onde veio.** docs/versoes/1.1.3.md:186 (item notas-8 de pendentes/a/levantamento)

### pa-33: Fechar pela barra de tarefas com a janela minimizada esconde o aviso

- **Gravidade:** baixa · **Esforço:** P · **Categoria:** ui
- **Onde:** `apps/desktop/src-tauri/src/commands/quit.rs:265`
- **Também em:** `apps/desktop/src-tauri/src/lib.rs`

**Resumo.** Se a janela está minimizada e a pessoa fecha pela barra de tarefas, o aviso "esperando terminar" fica escondido e parece que nada aconteceu. A janela volta para mostrar o aviso.

**O defeito.** Fechar pela barra de tarefas com a janela minimizada esconde o aviso

COMO ESTÁ HOJE (levantamento de 26/12/2026, sobre a 1.1.3, commit 5037aa18):

on_window_event chama prevent_close e emite o evento, sem trazer a janela de volta. O unminimize só existe em lib.rs:217 (segunda cópia do app).

CONFERÊNCIA DO PLANEJADOR (por leitura do código; nada foi executado):

Conferido: on_window_event não traz a janela de volta; focus_main_window (lib.rs) já faz isso para a segunda cópia.

**Quando acontece.** Janela minimizada, gravação em curso, "Fechar janela" na barra de tarefas: nada aparece e o Warden parece não fechar. O mesmo vale para a pergunta do jogo aberto.

**Prova.** Leitura do código da 1.1.3, com os trechos citados na descrição. Nada foi executado, salvo onde a descrição diz o contrário (placar da CI, logs, experimento).

**Plano de conserto.** quit.rs: nos ramos AskGame e Wait, se a janela está minimizada, unminimize + show + set_focus antes de emitir. Extrair de lib.rs a função que já faz isso e usá-la nos dois lugares.

**Teste que deve falhar antes do conserto.** Extrair a decisão para uma função que recebe um trait pequeno da janela; teste com janela falsa minimizada exige a chamada de restaurar em AskGame e Wait e nenhuma em Close. Hoje não há chamada.

**Risco do conserto.** A janela volta a aparecer quando a pessoa pediu para fechar; é o esperado. Só se vê de verdade no Windows.

**De onde veio.** docs/versoes/1.1.3.md:188 (item notas-10 de pendentes/a/levantamento)

### pa-34: Download por link cortado fica no disco até o próximo download por link

- **Gravidade:** baixa · **Esforço:** P · **Categoria:** recursos
- **Onde:** `apps/desktop/src-tauri/src/commands/add_link.rs:99`
- **Também em:** `apps/desktop/src-tauri/src/state.rs`

**Resumo.** Um download por link interrompido fica ocupando espaço até o próximo download por link. Passa a ser apagado ao abrir o Warden.

**O defeito.** Download por link cortado fica no disco até o próximo download por link

COMO ESTÁ HOJE (levantamento de 26/12/2026, sobre a 1.1.3, commit 5037aa18):

Vale em parte: cache/links é apagada antes do primeiro download por link de cada sessão (Once em link_staging), não ao abrir. O pacote app-abre-e-limpa-sobras limpa só cache/staging.

CONFERÊNCIA DO PLANEJADOR (por leitura do código; nada foi executado):

Conferido: link_staging apaga a pasta só no primeiro download da sessão (Once).

**Quando acontece.** Fechar no meio de um download de 200 MB e nunca mais adicionar por link: os 200 MB ficam até Limpar cache.

**Prova.** Leitura do código da 1.1.3, com os trechos citados na descrição. Nada foi executado, salvo onde a descrição diz o contrário (placar da CI, logs, experimento).

**Plano de conserto.** Depois do pacote: incluir cache/links na mesma limpeza da abertura (renomear para descarte e apagar numa thread) e tirar o Once de link_staging.

**Teste que deve falhar antes do conserto.** state.rs: criar cache/links/01J/x.jar, abrir o AppState e esperar a pasta sumir. Hoje fica.

**Risco do conserto.** Só apagar na abertura, antes de qualquer comando; a instância única garante que não há outro Warden usando a pasta.

**De onde veio.** docs/versoes/1.1.3.md:212 (item notas-30 de pendentes/a/levantamento)
