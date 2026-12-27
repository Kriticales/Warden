<!-- gerado por gera-pendentes.py -->

# Na maioria dos casos, uma dependência que falta aparece uma vez só e desconta pontos uma vez só

- **Pacote:** `diag-dependencia-num-cartao-so`
- **Gravidade mais alta:** média · **Achados:** 1 (gravidade: 1 média)
- **Trabalho de conferir o conserto:** médio
- **Depende de:** `diag-aviso-ignorado-que-vira-erro` (já entrou), [`diag-fabric-api-com-o-connector`](diag-fabric-api-com-o-connector.md) (pendente)
- **Vem antes de:** [`diagnostico-dependencias-certas`](diagnostico-dependencias-certas.md), [`diagnostico-desligado-ou-sem-loja`](diagnostico-desligado-ou-sem-loja.md), [`diagnostico-mod-em-zip`](diagnostico-mod-em-zip.md), [`diagnostico-relatorio-por-modo`](diagnostico-relatorio-por-modo.md), [`rust-formatacao`](rust-formatacao.md), [`travou-causa-certa`](travou-causa-certa.md)

## O que o conserto pode alterar

- `apps/desktop/src-tauri/src/commands/diagnostics/report.rs`: a função pura que junta os dois achados
- `apps/desktop/src-tauri/src/commands/diagnostics/mod.rs`: dependency_names (também o slug) e a chamada em check_snapshot
- `apps/desktop/src-tauri/src/commands/diagnostics/tests.rs`: casos novos, no fim
- `crates/warden-diagnostics/src/pretest/rules.rs`: o comentário de repeated_problem (e expor `united`, se for usada)

## Notas do planejamento

Escritas por quem planejou, só por leitura. Confira no código antes de confiar.

Faça SÓ a regra (a): o nome ou o slug do projeto na loja, normalizado, igual ao id do mod que o jar pede, no mesmo item. A regra (b) do plano (sobrou um de cada lado) fica de fora: ela pode esconder uma falta diferente. O achado que fica é o da LOJA, com o id dele, para o Ignorar da verificação completa valer na rápida; ele leva as evidências e a faixa de versão do jar. Se a loja só suspeita (aviso) e o jar confirma (erro), fica o erro do jar. Se o novo formato da lista de ignorados (pacote anterior desta faixa) mudar algo aqui, vale o de lá. CurseForge: use só o nome que já vier; nenhuma consulta nova. O QUE SOBRA: quando nem o nome nem o slug do projeto na loja batem com o id do mod, os dois cartões e o desconto em dobro continuam. É mais provável na CurseForge, que não dá slug. Diga isso no relatório, em "Para as notas da versão", e não prometa "sempre uma vez só".

## Achados

### pa-21: Uma dependência que falta aparece em dois cartões e tira pontos em dobro

- **Gravidade:** média · **Esforço:** M · **Categoria:** bug
- **Onde:** `crates/warden-diagnostics/src/pretest/rules.rs:808`
- **Também em:** `apps/desktop/src-tauri/src/commands/diagnostics/mod.rs:318`, `apps/desktop/src-tauri/src/commands/diagnostics/report.rs`, `apps/desktop/src-tauri/src/commands/diagnostics/tests.rs`

**Resumo.** Uma dependência que falta pode aparecer em dois cartões e descontar pontos duas vezes da saúde do pack. Na maioria dos casos, passa a aparecer uma vez só; quando o nome na loja não bate com o id do mod, continua em dois cartões.

**O defeito.** Uma dependência que falta aparece em dois cartões e tira pontos em dobro

COMO ESTÁ HOJE (levantamento de 26/12/2026, sobre a 1.1.3, commit 5037aa18):

repeated_problem deixa E_MISSING_DEP de fora de propósito: a loja diz o id do projeto, e o jar, o id do mod; a rápida só conhece o primeiro, e uma união com o id do jar barraria na rápida quem ignorou na completa. O problema é real; o motivo some se a união ficar com o id da LOJA.

CONFERÊNCIA DO PLANEJADOR (por leitura do código; nada foi executado):

Conferido: repeated_problem deixa E_MISSING_DEP de fora de propósito. DECISÃO DO PLANEJADOR: faça só a regra (a) do plano (nome ou slug do projeto igual ao id do mod, normalizados). A regra (b), juntar por sobrar um de cada lado, pode esconder uma falta diferente: fica fora. Se os nomes não casam, os dois cartões continuam.

**Quando acontece.** Verificar agora com o Waystones sem o Balm: dois erros, 30 pontos em vez de 15, dois Ignorar.

**Prova.** Leitura do código da 1.1.3, com os trechos citados na descrição. Nada foi executado, salvo onde a descrição diz o contrário (placar da CI, logs, experimento).

**Plano de conserto.** CORRIGIDO PELO PLANEJADOR: só a regra (a); a regra (b) fica fora.

Unir depois da análise, em check_snapshot, onde a rede já deu os nomes dos projetos (dependency_names passa a devolver também o slug). Para cada item, casar o E_MISSING_DEP da loja com o do jar quando: (a) o slug ou o nome do projeto, normalizado (só letras e números), é igual ao id do mod; ou (b) falta exatamente um por cada lado naquele item. Função pura e testada em report.rs. Resultado: o achado da LOJA, com o id dele, mais a evidência e a faixa de versão do jar (united já faz a soma). Assim o Ignorar da completa vale na rápida. Loja não confirmada (aviso) + jar (erro): fica o do jar, e o aviso sai (with_quick já descarta o aviso não confirmado que não está no completo). Dois casos ambíguos continuam em dois cartões. A CurseForge não dá slug hoje: vale só a regra (b), ou buscar o nome em lote com o cliente que já existe.

**Teste que deve falhar antes do conserto.** diagnostics/tests.rs: mod do Modrinth que exige o projeto P7 (slug balm) e cujo jar exige "balm", passagem completa: exigir 1 achado E_MISSING_DEP com mod:P7 no id e 2 evidências, e nota 85; ignorá-lo e rodar a rápida: não barra. Hoje são 2 achados e 70.

**Risco do conserto.** A regra (b) pode unir duas faltas diferentes (a loja declara A e o jar, B): adicionar A não resolve B, mas a verificação seguinte mostra B. Se for incômodo, ficar só com a (a). Sem internet na completa só há o do jar, com o id do jar: quem ignorou o unido o vê de novo. Quem só tinha ignorado o do jar vê o cartão uma vez.

**De onde veio.** docs/versoes/1.1.3.md:227 (item notas-54 de pendentes/a/levantamento)
