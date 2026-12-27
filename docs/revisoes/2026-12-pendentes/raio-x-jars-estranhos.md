<!-- gerado por gera-pendentes.py -->

# Um arquivo de mod malfeito não gasta a memória do computador, e "1.8-1.12.x" é entendido

- **Pacote:** `raio-x-jars-estranhos`
- **Gravidade mais alta:** média · **Achados:** 3 (gravidade: 2 médias, 1 baixa)
- **Trabalho de conferir o conserto:** grande
- **Depende de:** nada
- **Vem antes de:** [`rust-formatacao`](rust-formatacao.md)

## O que o conserto pode alterar

- `crates/warden-jarmeta/src/range.rs`: pb-69: Em interval_covers, tirar ".x" e ".*" do fim de cada ponta antes de ler a versão.
- `crates/warden-mixin/src/depth.rs`: pb-70: Em depth.rs, que já percorre tudo antes do cafebabe, somar o tamanho a cada referência e recusar acima do teto; em class.rs, somar antes de clonar e…
- `crates/warden-mixin/src/class.rs`: pb-70: Em depth.rs, que já percorre tudo antes do cafebabe, somar o tamanho a cada referência e recusar acima do teto; em class.rs, somar antes de clonar e…
- `crates/warden-mixin/src/scan.rs`: pb-70: Orçamento de bytes de texto por classe. Em depth.rs, que já percorre tudo antes do cafebabe, somar o tamanho a cada referência e recusar acima do…
- `crates/warden-jarmeta/src/read.rs`: pb-71: Trocar a lista `seen` por um HashSet, mantendo a ordem de saída e contando repetidos uma vez só.

## Notas do planejamento

Escritas por quem planejou, só por leitura. Confira no código antes de confiar.

Entrada não confiável: o teto de bytes tem de recusar sem crescer a memória. Meça a maior classe do corpus antes de escolher o teto. O prazo do teste de 100 mil caminhos precisa de folga larga.

## Achados

### pb-69: Mod com mcversion "1.8-1.12.x" é acusado de não servir ao Minecraft do pack

- **Gravidade:** média · **Esforço:** P · **Categoria:** diagnostico
- **Onde:** `crates/warden-jarmeta/src/range.rs:268-280`

**Resumo.** Um mod que se diz compatível com "1.8-1.12.x" é acusado de não servir ao Minecraft do pack.

**O defeito.** Mod com mcversion "1.8-1.12.x" é acusado de não servir ao Minecraft do pack. Onde: crates/warden-jarmeta/src/range.rs:268-280. Avisos do pacote: Entrada não confiável: o teto de bytes tem de recusar sem crescer a memória. Meça a maior classe do corpus antes de escolher o teto. O prazo do teste de 100 mil caminhos precisa de folga larga.

**Quando acontece.** Pack 1.10.2 com um mod que declara 1.8-1.12.x: a verificação dá erro E_MCVERSION e barra o teste, embora o mod sirva.

**Prova.** CONFERIDO PELO PLANEJADOR no código de 5037aa18: Li interval_covers (range.rs:268): "1.12.x" é cortado em "1.12." e não vira versão. | LEVANTAMENTO: Sim. A ponta "1.12.x" é cortada em "1.12." e não é lida; a esquerda "1.8.x" fica vazia.

**Plano de conserto.** Em interval_covers, tirar ".x" e ".*" do fim de cada ponta antes de ler a versão.

**Teste que deve falhar antes do conserto.** No teste mcversion_vale_para_a_linha_e_aceita_texto_livre: ("1.8-1.12.x","1.10.2") e ("1.8.x-1.12.x","1.10.2") devem aceitar; ("1.8-1.12.x","1.13") deve recusar.

**Risco do conserto.** Baixo.

**De onde veio.** levantamento dos pendentes de 26/12/2026: s1-5 (&lt;registros da revisão&gt;/pendentes/sobras-2612.md:379 (acab-pretest-tolerancia-e-mcversion))

### pb-70: Jar hostil com textos muito repetidos pode pedir gigabytes de memória ao raio-x

- **Gravidade:** média · **Esforço:** M · **Categoria:** diagnostico
- **Onde:** `crates/warden-mixin/src/depth.rs; crates/warden-mixin/src/class.rs:57-67, 137-255; crates/warden-mixin/src/scan.rs:35`
- **Também em:** `crates/warden-mixin/src/class.rs:57-67, 137-255`, `crates/warden-mixin/src/scan.rs:35`

**Resumo.** Um arquivo de mod feito de propósito pode fazer o raio-x pedir gigabytes de memória.

**O defeito.** Jar hostil com textos muito repetidos pode pedir gigabytes de memória ao raio-x. Onde: crates/warden-mixin/src/depth.rs; crates/warden-mixin/src/class.rs:57-67, 137-255; crates/warden-mixin/src/scan.rs:35. Avisos do pacote: Entrada não confiável: o teto de bytes tem de recusar sem crescer a memória. Meça a maior classe do corpus antes de escolher o teto. O prazo do teste de 100 mil caminhos precisa de folga larga.

**Quando acontece.** Uma classe de menos de 4 MB aponta milhares de vezes para o mesmo texto de 64 KB: cada referência é copiada, e o Warden pode cair por falta de memória ao abrir o raio-x.

**Prova.** CONFERIDO PELO PLANEJADOR no código de 5037aa18: Li class.rs:19 (MAX_CHANGES conta itens) e depth.rs (confere só aninhamento e tipo): nenhum teto de bytes de texto. | LEVANTAMENTO: Sim, por leitura. O limite de 50.000 mudanças conta itens, não bytes; cada texto pode ter 64 KB. | Outra fonte (registro-30): Lido: há teto de 4 MiB por entrada (scan.rs:35), 50 mil alterações (class.rs:22) e 60 classes de texto, mas nenhum de bytes: cada Change clona alvo, método, at e seletor, que podem ter 64 KB cada.

**Plano de conserto.** Orçamento de bytes de texto por classe. Em depth.rs, que já percorre tudo antes do cafebabe, somar o tamanho a cada referência e recusar acima do teto; em class.rs, somar antes de clonar e devolver TooLarge.

**Teste que deve falhar antes do conserto.** Classe gerada no teste com um texto de 64 KB referenciado milhares de vezes: deve ser recusada sem crescer a memória. Uma classe normal grande continua aceita.

**Risco do conserto.** Teto baixo demais recusaria mods reais: medir a maior classe do corpus antes de escolher.

**De onde veio.** levantamento dos pendentes de 26/12/2026: pdA-71 (&lt;registros da revisão&gt;/para-depois.md:110); registro-30 (docs/revisoes/2026-12-revisao-completa.md:222); s4-51 (&lt;registros da revisão&gt;/pendentes/sobras-2612.md:1809,1813)

### pb-71: Jar hostil com dezenas de milhares de jars embutidos trava a leitura por tempo quadrático

- **Gravidade:** baixa · **Esforço:** P · **Categoria:** diagnostico
- **Onde:** `crates/warden-jarmeta/src/read.rs:301-307`

**Resumo.** Um mod que declara dezenas de milhares de arquivos dentro dele trava a leitura por muito tempo.

**O defeito.** Jar hostil com dezenas de milhares de jars embutidos trava a leitura por tempo quadrático. Onde: crates/warden-jarmeta/src/read.rs:301-307. Avisos do pacote: Entrada não confiável: o teto de bytes tem de recusar sem crescer a memória. Meça a maior classe do corpus antes de escolher o teto. O prazo do teste de 100 mil caminhos precisa de folga larga.

**Quando acontece.** Um jar hostil traz um descritor de até 4 MB com cerca de 100 mil caminhos distintos em jars[]: cada um é comparado com todos os anteriores, e a leitura dos mods (raio-x, verificação) fica presa por segundos ou mais. O tempo é estimativa, não foi medido.

**Prova.** Do levantamento (leitura do código; o planejador não reconferiu, gravidade baixa): Sim, conferido no código de 5037aa18.

**Plano de conserto.** Trocar a lista `seen` por um HashSet, mantendo a ordem de saída e contando repetidos uma vez só.

**Teste que deve falhar antes do conserto.** Descritor com cerca de 100 mil caminhos distintos termina dentro de um prazo folgado (hoje estoura); outro com repetidos prova que cada um continua contado uma vez.

**Risco do conserto.** Baixo. O prazo do teste precisa de folga larga, para não falhar numa máquina carregada.

**De onde veio.** levantamento dos pendentes de 26/12/2026: s4-1 (&lt;registros da revisão&gt;/pendentes/sobras-2612.md:1631,1635)
