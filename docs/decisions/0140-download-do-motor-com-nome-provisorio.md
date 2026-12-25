# ADR-0140: o download do motor só dá o nome final ao arquivo inteiro

- **Status:** aceita · **Data:** 2026-12-24 · **Origem:** decisão técnica (revisão completa de 24/12/2026, achado launcher-1) · **Complementa:** [ADR-0057](0057-motor-do-launcher-portablemc.md) e [ADR-0062](0062-emenda-do-portablemc-java-sem-janela.md)

## Contexto

O `portablemc` 5.0.5 grava cada download direto no nome final. O cancelamento do Warden responde na hora e deixa a thread do motor terminar o lote; se o app fecha nesse meio-tempo, o arquivo em curso fica pela metade.

Quando o motor sabe o tamanho, ele percebe e baixa de novo. As bibliotecas do Fabric e do Forge antigo só têm o endereço do repositório: sem tamanho nem SHA-1, existir basta. A truncada valia para sempre, em todos os packs que a usam, e nenhum botão do app a consertava. A ARCHITECTURE §7.1 já exigia "cancelamento sem deixar arquivos incompletos com nome final".

## Decisão

No motor, pelo patch `third_party/portablemc/patches/0003-download-com-nome-provisorio.patch`:

- **O download grava em `<arquivo>.part`,** na mesma pasta, e só renomeia depois de conferir tamanho e SHA-1 e de esvaziar o buffer. Qualquer erro apaga o `.part`, inclusive o da última escrita (disco cheio), que antes também deixava o arquivo truncado.
- **O nome `.part` é fixo.** A sobra de um processo morto é truncada pelo download seguinte do mesmo arquivo, sem faxina à parte. Só no cache do motor, que é do usuário e pode ser usado por mais de um processo, o nome leva o PID.
- **`sync_all` só para arquivo sem tamanho esperado,** o caso em que o nome é a única garantia depois de uma queda de energia.
- **No Windows, a renomeação tenta de novo por cerca de 600 ms** se outro programa segura o arquivo, a mesma política do `warden_core::rename_with_retry`.

No adaptador (`crates/warden-launcher/src/engine/pmc.rs`), para quem já tem uma biblioteca truncada: antes da conferência do motor, as que não têm tamanho e não abrem como zip são apagadas, e o motor as baixa de novo. O jar principal do Forge antigo (`net.minecraftforge:forge` sem tamanho) é o caso à parte: ele sai de dentro do instalador, e o endereço que o motor anota não o serve (conclusão da leitura do motor, sem teste de rede). Quando ele falta ou está truncado, o adaptador tira esse endereço, e o motor reinstala o Forge em vez de tentar um download que falharia sempre.

## Alternativas consideradas

- **Esperar a thread do motor antes de fechar o app:** não cobre queda de energia nem processo morto, e fechar poderia demorar minutos.
- **Só a conferência do adaptador, sem emendar o motor:** cobriria os jars, mas não o que o motor baixa sem tamanho e não é zip, nem a regra da ARCHITECTURE.
- **Conferir o SHA-1 publicado pelo Maven (`.jar.sha1`):** um pedido a mais por biblioteca, e abrir o jogo já instalado passaria a depender da rede.
- **`sync_all` em tudo:** encareceria a primeira instalação, que baixa milhares de assets que o motor já confere pelo tamanho.

## Consequências

- Uma instalação interrompida pode deixar arquivos `.part` em `shared/`. O motor os ignora, e o download seguinte do mesmo arquivo os reaproveita.
- Cada instalação abre as bibliotecas sem tamanho para ler o índice do zip. São poucas dezenas de jars, e nada é descompactado.
- Um jar truncado que estava em uso por um jogo aberto não é apagado no Windows; o Warden registra o aviso e tenta na instalação seguinte.
- No Minecraft 1.7.2 ou mais antigo, cada asset também aparece em `assets/virtual`, como link físico do mesmo arquivo. Renomear por cima troca só o de `assets/objects`: um asset estragado que é baixado de novo continua estragado em `assets/virtual`. Fica sem conserto porque o Warden começa na 1.7.10, que não usa essa pasta.
- Quando o autor do portablemc corrigir o download, o patch 0003 sai na atualização (`third_party/portablemc/WARDEN.md`).
