<!-- gerado por gera-pendentes.py -->

# O teste do instalador do Forge travado não reprova mais em máquina lenta

- **Pacote:** `launcher-teste-do-processor-lento`
- **Gravidade mais alta:** baixa · **Achados:** 1 (gravidade: 1 baixa)
- **Trabalho de conferir o conserto:** pequeno
- **Depende de:** nada
- **Vem antes de:** [`processos-sem-chaves`](processos-sem-chaves.md), [`rust-formatacao`](rust-formatacao.md)

## O que o conserto pode alterar

- `crates/warden-launcher/tests/processor_do_motor.rs`: processor_travado_e_encerrado_no_limite
- `crates/warden-launcher/src/bin/java_fake.rs`: o atraso opcional do modo `travar`

## Notas do planejamento

Escritas por quem planejou, só por leitura. Confira no código antes de confiar.

PEDIDO DO DONO (testes instáveis). NÃO é repetir até passar: só a rodada em que o processo conectou conta, e a exigência (o processo morreu) é a mesma. Prove as duas pontas: com o atraso, o teste de hoje reprova e o novo passa; sem o kill em third_party/portablemc/src/process.rs (mudança só na sua cópia, desfeita depois), o novo reprova. Não altere nada em third_party/.

## Achados

### pa-11: Teste do processor do Forge travado depende de o Java falso conectar em 5 s

- **Gravidade:** baixa · **Esforço:** P · **Categoria:** teste-instavel
- **Onde:** `crates/warden-launcher/tests/processor_do_motor.rs:35`
- **Também em:** `crates/warden-launcher/src/bin/java_fake.rs`

**Resumo.** Um teste do instalador do Forge pode reprovar numa máquina lenta sem haver defeito. Passa a distinguir "o Java nem chegou a abrir" de "o Java não foi encerrado".

**O defeito.** Teste do processor do Forge travado depende de o Java falso conectar em 5 s

COMO ESTÁ HOJE (levantamento de 26/12/2026, sobre a 1.1.3, commit 5037aa18):

VALE, por leitura; nunca falhou na CI (nenhuma ocorrência no placar). O limite de 5 s conta desde antes de abrir o processo (third_party/portablemc/src/process.rs:15). Se ele for morto antes de conectar, listener.accept() não volta e o teste reprova depois de 1 minuto dizendo 'o processor continua vivo', com o app certo.

CONFERÊNCIA DO PLANEJADOR (por leitura do código; nada foi executado):

Conferido: limite de 5 s em processor_do_motor.rs e accept() sem prazo.

**Quando acontece.** Windows da CI lento ou antivírus examinando o java-fake.exe recém-compilado: a partida passa de 5 s.

**Prova.** Leitura do código da 1.1.3, com os trechos citados na descrição. Nada foi executado, salvo onde a descrição diz o contrário (placar da CI, logs, experimento).

**Plano de conserto.** Avisar por um segundo canal quando o accept() voltar. Depois de run() devolver None: se houve conexão, conferir como hoje que ela caiu. Se não houve, a rodada não provou nada: rodar outra vez com limite de 30 s, e reprovar com 'o Java falso não chegou a conectar' se ainda assim não conectar. Não é repetir até passar: só a rodada em que o processo conectou conta, e a exigência (o processo morreu) é a mesma.

**Teste que deve falhar antes do conserto.** Atraso de 6 s antes do connect no modo `travar` do java-fake, só na primeira execução (por variável de ambiente do teste): hoje reprova após 1 minuto, depois passa. E, sem o child.kill() em process.rs, o teste tem de continuar reprovando.

**Risco do conserto.** Nenhum para o app. Não toca em E2E.

**De onde veio.** docs/revisoes/2026-12-revisao-completa.md:278 (rc3-6) (item instaveis-6 de pendentes/a/levantamento)
