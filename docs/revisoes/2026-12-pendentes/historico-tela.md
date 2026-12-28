<!-- gerado por gera-pendentes.py na 1.1.4; reduzido à mão na 1.1.5 -->

# Salvar como versão final avisa quando só a marca de final falhou

- **Pacote:** `historico-tela`
- **Gravidade mais alta:** baixa · **Achados:** 1 (gravidade: 1 baixa)
- **Trabalho de conferir o conserto:** pequeno
- **Depende de:** nada; espera uma tela do dono (abaixo)
- **Vem antes de:** [`rust-formatacao`](rust-formatacao.md)

## Nota de 28/12/2026, depois da 1.1.5

Quatro dos cinco achados deste pacote entraram na 1.1.5 (`pb-62` a `pb-65`: as notas digitadas, as maiúsculas das pastas, a pasta do pack ao salvar e o Histórico sem internet). Falta o `pb-66`.

**O que falta para começar:** o diálogo **Versão salva** não tem, no protótipo aprovado, o estado "a versão foi salva, mas não ficou marcada como final". Pela regra das telas (`AGENTS.md`), quem o desenha é o dono. A sugestão do plano é um aviso que manda usar **Marcar como versão final** no Histórico.

## O que o conserto pode alterar

- `apps/desktop/src/features/versioning/components/SaveVersionDialog.tsx`: em `SaveVersionFlow`, guardar se foi pedida final (as variáveis da mutation) e, com `isFinal` falso, mostrar em `SavedNotice` um aviso.
- `apps/desktop/src/features/versioning/versioning.test.tsx`: `version_save` pedido com `markFinal` e resposta `isFinal` falsa mostra o aviso; hoje não há nada.
- `apps/desktop/src/i18n/pt-BR/versoes.ts`: só as frases deste achado.

## Achados

### pb-66: Salvar como versão final não avisa quando só a marca de final falhou

- **Gravidade:** baixa · **Esforço:** P · **Categoria:** ui
- **Onde:** `crates/warden-versioning/src/versions.rs:338-346; apps/desktop/src/features/versioning/components/SaveVersionDialog.tsx:385-425`
- **Também em:** `apps/desktop/src/features/versioning/components/SaveVersionDialog.tsx:385-425`

**Resumo.** Se a versão foi salva, mas a marca de "versão final" falhou, ninguém avisa.

**O defeito.** Salvar como versão final não avisa quando só a marca de final falhou. Onde: crates/warden-versioning/src/versions.rs:338-346; apps/desktop/src/features/versioning/components/SaveVersionDialog.tsx:385-425.

**Quando acontece.** A pessoa marca "versão final" para publicar; a marca falha (arquivo do .git preso). O aviso diz que salvou, sem o botão Publicar, e ela não sabe por quê.

**Prova.** Do levantamento (leitura do código; o planejador não reconferiu, gravidade baixa): Lido: o Rust devolve is_final: false e só registra no log. A tela mostra "Versão X salva", igual a quem não pediu final.

**Plano de conserto.** Em SaveVersionFlow, guardar se foi pedida final (as variáveis da mutation) e, com isFinal falso, mostrar em SavedNotice um Alert de aviso: a versão foi salva, mas não ficou marcada como final; use Marcar como versão final no Histórico. Sem mudar o contrato.

**Teste que deve falhar antes do conserto.** versioning.test.tsx: version_save pedido com markFinal e resposta isFinal false mostra o aviso; hoje não há nada.

**Risco do conserto.** Mínimo.

**De onde veio.** levantamento dos pendentes de 26/12/2026: s6-106 (&lt;registros da revisão&gt;/pendentes/sobras-2612.md:3214,3219)
