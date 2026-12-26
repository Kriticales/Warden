# ADR-0091: ignorar pelo cartão da saúde o que tirou pontos

- **Status:** aceita · **Data:** 2026-12-26 · **Origem:** pedido do dono (achado dono-2612-4, decisão D41) + decisão técnica · complementa a ADR-0034

## Contexto

O cartão Saúde do pack diz o que tirou pontos, mas não deixava fazer nada ali. Os achados só se ignoravam na lista "Achados antes do teste", e "sem versão nova há N meses" não se ignorava em lugar nenhum: não é achado, vem do último "Verificar atualizações". O dono pediu para ignorar no próprio cartão, com a nota subindo, porque um mod parado pode já estar na melhor versão dele.

## Decisão

- **O que dá para ignorar pelo cartão:** aviso permanente sobre o pack, que não some ao testar de novo. São os achados com gravidade aviso ou informação, em qualquer categoria, e "sem versão nova". A regra fica em `features/diagnostics/health/ignore.ts`.
- **O que não dá:** erro (ignorá-lo destrava o teste, então fica só na linha dele, com a explicação e as correções) e o que vem dos testes ("Último teste", "Travamentos recentes", "Desempenho"). Voltar a contar vale para qualquer ignorado, erro inclusive.
- **Mesmo comando e mesma lista:** `diagnostics_ignore` grava o id em `[diagnostics] ignored` de `.warden/project.toml`. O formato do arquivo não muda (a marca `|~aviso` veio depois: ver a nota no fim).
- **Id de "sem versão nova":** `H_NO_NEW_VERSION|<caminho do item>`, formado em `health::no_new_version_id`. Os códigos de regra começam com `E_`, `W_` ou `I_`, então ele nunca se confunde com o id de um achado. Só o caminho conta: a escolha não vence a cada mês que passa. Se o item sair do pack, o id fica na lista sem efeito, como já acontece com os achados.
- **Nada some:** o ignorado sai da lista e vai para "Ignorados por você", com os pontos que tiraria.
- **A nota nova vem do Rust:** a interface relê a nota depois do comando e mostra a de antes e a de depois; nunca faz a conta.

## Alternativas consideradas

- **Transformar "sem versão nova" em achado do pré-teste:** ele apareceria na lista de problemas e no contador do menu, e o pré-teste passaria a depender da verificação de atualizações.
- **Ignorar a categoria inteira:** esconderia também os avisos que ainda vão aparecer.
- **Ignorar até sair uma versão nova:** quando a versão sai, o motivo deixa de existir sozinho; guardar a data só criaria um aviso que volta sem nada ter mudado.
- **Ignorar erro pelo cartão:** destravaria o teste num clique dado só para subir a nota.

## Consequências

- `HealthReason::NoNewVersion` ganha `ignoreId`, e a entrada da nota ganha os ids ignorados do pack.
- Uma categoria nova da nota (W-11) precisa dizer, em `ignore.ts`, se os motivos dela se ignoram.

## Nota (26/12/2026): o aviso ignorado que vira erro volta a contar

A mesma regra `E_` pode sair como aviso ou como erro ("pode estar faltando" e "está faltando"), com o mesmo id. Ignorado o aviso, o erro já nascia ignorado: o Testar não barrava e a nota não caía.

- **O que se grava:** o achado de regra `E_` que ainda não é erro entra na lista como `<id>|~aviso` e deixa de estar ignorado quando vira erro. O erro, as outras regras e "sem versão nova" continuam com o id puro, que vale para qualquer gravidade. A gravidade é a do último relatório gravado; o comando não muda.
- **O que já estava ignorado** continua valendo para tudo: o arquivo não diz a gravidade da época.
- **Voltar a contar** tira as duas formas.
- **Um Warden anterior a esta nota** não conhece a marca e mostra o aviso de novo; nada se perde.
