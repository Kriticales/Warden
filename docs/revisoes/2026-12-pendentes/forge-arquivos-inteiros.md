<!-- gerado por gera-pendentes.py -->

# Um Forge cortado no meio do download é percebido e baixado de novo, e os erros dizem a causa certa

- **Pacote:** `forge-arquivos-inteiros`
- **Gravidade mais alta:** média · **Achados:** 6 (gravidade: 2 médias, 4 baixas)
- **Trabalho de conferir o conserto:** grande
- **Depende de:** [`processos-sem-chaves`](processos-sem-chaves.md) (pendente)
- **Vem antes de:** [`erros-sem-pasta-do-usuario`](erros-sem-pasta-do-usuario.md), [`rust-formatacao`](rust-formatacao.md), [`teste-minecraft-fora-da-tabela`](teste-minecraft-fora-da-tabela.md)

## O que o conserto pode alterar

- `third_party/portablemc/src/forge/mod.rs`: pb-44: Extrair para um nome temporário ao lado, dar flush com o erro repassado e renomear. Mudança marcada como do Warden no portablemc. Junto de pb-46, que…; pb-46: Acrescentar ", to: {destino}" à origem do erro no motor (registrar como patch, regras de third_party e ADR-0057); origin_path (pmc.rs:555) já entende…
- `crates/warden-launcher/src/engine/pmc.rs`: pb-45: teste: Em pmc.rs, biblioteca do Forge sem download e com arquivo truncado: hoje o arquivo fica; deve sair.; pb-46: Acrescentar ", to: {destino}" à origem do erro no motor (registrar como patch, regras de third_party e ADR-0057); origin_path (pmc.rs:555) já entende…; pb-47: teste: Teste em pmc.rs com espaço livre simulado em zero; hoje sai LoaderInstallFailed.; pb-48: teste: Mudar erro_que_nao_e_de_disco_continua_como_era (pmc.rs:1606): o caso spawn passa a esperar JavaUnusable; hoje é Internal.; pb-49: teste: Teste em pmc.rs com essa saída do Java (hoje não é rede) e com erro de certificado (continua não sendo).
- `docs/decisions/0140-download-do-motor-com-nome-provisorio.md`: pb-45: só o trecho deste assunto (Jar principal do Forge sem endereço e truncado nunca é percebido nem recolocado)
- `third_party/portablemc/patches/ (patch novo)`
- `third_party/portablemc/WARDEN.md`: a linha do patch novo
- `crates/warden-core/src/disk_space.rs (novo)`: função pequena de espaço livre, se for o caminho escolhido
- `crates/warden-core/src/lib.rs`: a linha do módulo novo
- `THIRD_PARTY.md`: só se uma crate entrar
- `Cargo.lock`: só se uma crate entrar
- `crates/warden-core/Cargo.toml`: só se uma crate entrar
- `Cargo.toml`: o da raiz, só se uma crate entrar ([workspace.dependencies], uma linha no fim)
- `deny.toml`: só se uma crate entrar e a licença dela não estiver na lista

## Notas do planejamento

Escritas por quem planejou, só por leitura. Confira no código antes de confiar.

Mudança no portablemc entra como patch NOVO em third_party/portablemc/patches/ e no WARDEN.md (a cópia é conferida por hash). Para o espaço livre em disco não há função no projeto nem crate direta: procure primeiro o que o Cargo.lock já traz; crate nova pede registro em THIRD_PARTY.md, a linha no Cargo.toml da raiz (as dependências do workspace ficam lá) e, se a licença for nova, em deny.toml. Já conferido: o Cargo.lock não traz fs4 nem sysinfo, a rustix só dá o espaço livre no Linux e a crate windows pediria unsafe. Nada de unsafe. Só mexa no jar do Forge, nunca em outra biblioteca sem endereço.

ARQUIVOS DIVIDIDOS (o que veio antes já está no tronco: releia o arquivo; do que vem depois, não faça a parte): forge/mod.rs depois de processos-sem-chaves; pmc.rs antes de teste-minecraft-fora-da-tabela, erros-sem-pasta-do-usuario; portablemc/patches depois de processos-sem-chaves; src/lib.rs depois de processos-sem-chaves e antes de erros-sem-pasta-do-usuario.

## Achados

### pb-44: Falha no fim da extração do Forge é ignorada e deixa um jar pela metade

- **Gravidade:** média · **Esforço:** P · **Categoria:** erros
- **Onde:** `third_party/portablemc/src/forge/mod.rs:1351-1379 (usada em 1233, antes de gravar a versão em 1239)`

**Resumo.** Se o disco falha no fim da instalação do Forge, o erro é ignorado e fica um arquivo pela metade.

**O defeito.** Falha no fim da extração do Forge é ignorada e deixa um jar pela metade. Onde: third_party/portablemc/src/forge/mod.rs:1351-1379 (usada em 1233, antes de gravar a versão em 1239). Avisos do pacote: Mudança no portablemc entra como patch NOVO em third_party/portablemc/patches/ e no WARDEN.md (a cópia é conferida por hash). Para o espaço livre em disco não há função no projeto nem crate direta: procure primeiro o que o Cargo.lock já traz; crate nova pede registro em THIRD_PARTY.md. Nada de unsafe. Só mexa no jar do Forge, nunca em outra biblioteca sem endereço.

**Quando acontece.** O disco enche no fim da extração do jar principal do Forge: o erro não aparece, a versão pode ser gravada como instalada e o jar fica truncado. O jogo passa a não abrir sem explicar a causa.

**Prova.** CONFERIDO PELO PLANEJADOR no código de 5037aa18: Li extract_installer_file (forge/mod.rs:1351): BufWriter descartado sem flush, File::create direto no nome final. | LEVANTAMENTO: Sim. O BufWriter é descartado sem flush, e o arquivo é escrito direto no nome final.

**Plano de conserto.** Extrair para um nome temporário ao lado, dar flush com o erro repassado e renomear. Mudança marcada como do Warden no portablemc. Junto de pb-46, que mexe na mesma função.

**Teste que deve falhar antes do conserto.** Separar a cópia numa função que recebe o gravador e testar com um que falha no flush: hoje devolve Ok.

**Risco do conserto.** Código de terceiros: registrar a mudança onde o projeto anota as alterações do portablemc.

**De onde veio.** levantamento dos pendentes de 26/12/2026: s1-6 (&lt;registros da revisão&gt;/pendentes/sobras-2612.md:271 (acab-launcher-arquivos-estragados))

### pb-45: Jar principal do Forge sem endereço e truncado nunca é percebido nem recolocado

- **Gravidade:** média · **Esforço:** P · **Categoria:** erros
- **Onde:** `crates/warden-launcher/src/engine/pmc.rs:300-340; third_party/portablemc/src/base/mod.rs:692-698 e 736`
- **Também em:** `third_party/portablemc/src/base/mod.rs:692-698 e 736`

**Resumo.** Se o arquivo principal do Forge ficou pela metade, o Warden nunca percebe nem baixa de novo: o teste falha toda vez.

**O defeito.** Jar principal do Forge sem endereço e truncado nunca é percebido nem recolocado. Onde: crates/warden-launcher/src/engine/pmc.rs:300-340; third_party/portablemc/src/base/mod.rs:692-698 e 736. Avisos do pacote: Mudança no portablemc entra como patch NOVO em third_party/portablemc/patches/ e no WARDEN.md (a cópia é conferida por hash). Para o espaço livre em disco não há função no projeto nem crate direta: procure primeiro o que o Cargo.lock já traz; crate nova pede registro em THIRD_PARTY.md. Nada de unsafe. Só mexa no jar do Forge, nunca em outra biblioteca sem endereço.

**Quando acontece.** O jar do Forge ficou truncado (queda ou disco cheio). Todo teste falha ao abrir o jogo, e baixar de novo não acontece porque o arquivo existe.

**Prova.** CONFERIDO PELO PLANEJADOR no código de 5037aa18: Li remove_broken_libraries e forget_legacy_forge_download (pmc.rs:301 e 320): as duas pulam a biblioteca sem download. Que o Forge publique o jar assim é inferência. | LEVANTAMENTO: Sim, por leitura: com url vazia o motor zera o download e só confere se o arquivo existe; as duas funções do Warden pulam biblioteca sem download. Que o Forge 1.12.2 recente a 1.16.5 publique o jar assim é de memória, não conferido.

**Plano de conserto.** Para net.minecraftforge:forge sem download, apagar o jar que não abre como zip (com remove_if_broken), respeitando library.path; o motor já devolve LibraryNotFound e reinstala. Corrigir o comentário da linha 319.

**Teste que deve falhar antes do conserto.** Em pmc.rs, biblioteca do Forge sem download e com arquivo truncado: hoje o arquivo fica; deve sair. Com jar bom, fica.

**Risco do conserto.** Só agir no jar do Forge. Se não der para apagar, nada muda.

**De onde veio.** levantamento dos pendentes de 26/12/2026: s1-7 (&lt;registros da revisão&gt;/pendentes/sobras-2612.md:266 (acab-launcher-arquivos-estragados))

### pb-46: Erro de disco ao extrair do instalador do Forge mostra o arquivo errado

- **Gravidade:** baixa · **Esforço:** P · **Categoria:** erros
- **Onde:** `third_party/portablemc/src/forge/mod.rs:1373-1376`

**Resumo.** Um erro de disco ao instalar o Forge aponta o arquivo errado.

**O defeito.** Erro de disco ao extrair do instalador do Forge mostra o arquivo errado. Onde: third_party/portablemc/src/forge/mod.rs:1373-1376. Avisos do pacote: Mudança no portablemc entra como patch NOVO em third_party/portablemc/patches/ e no WARDEN.md (a cópia é conferida por hash). Para o espaço livre em disco não há função no projeto nem crate direta: procure primeiro o que o Cargo.lock já traz; crate nova pede registro em THIRD_PARTY.md. Nada de unsafe. Só mexa no jar do Forge, nunca em outra biblioteca sem endereço.

**Quando acontece.** Falta permissão na pasta de bibliotecas; a mensagem aponta o instalador, que está bom.

**Prova.** Do levantamento (leitura do código; o planejador não reconferiu, gravidade baixa): Sim, conferido por leitura na 1.1.3 (5037aa18).

**Plano de conserto.** Acrescentar ", to: {destino}" à origem do erro no motor (registrar como patch, regras de third_party e ADR-0057); origin_path (pmc.rs:555) já entende esse formato.

**Teste que deve falhar antes do conserto.** Teste em pmc.rs: destino que não pode ser criado; hoje aponta o instalador, depois o destino.

**Risco do conserto.** Mais uma diferença a manter no motor copiado.

**De onde veio.** levantamento dos pendentes de 26/12/2026: pdB-51 (&lt;registros da revisão&gt;/para-depois.md:173); s4-28 (&lt;registros da revisão&gt;/pendentes/sobras-2612.md:1729)

### pb-47: Disco cheio ao instalar o Forge aparece como falha do instalador

- **Gravidade:** baixa · **Esforço:** M · **Categoria:** erros
- **Onde:** `crates/warden-launcher/src/engine/pmc.rs:611-625,901`

**Resumo.** Disco cheio durante a instalação do Forge aparece como falha do instalador.

**O defeito.** Disco cheio ao instalar o Forge aparece como falha do instalador. Onde: crates/warden-launcher/src/engine/pmc.rs:611-625,901. Avisos do pacote: Mudança no portablemc entra como patch NOVO em third_party/portablemc/patches/ e no WARDEN.md (a cópia é conferida por hash). Para o espaço livre em disco não há função no projeto nem crate direta: procure primeiro o que o Cargo.lock já traz; crate nova pede registro em THIRD_PARTY.md. Nada de unsafe. Só mexa no jar do Forge, nunca em outra biblioteca sem endereço.

**Quando acontece.** O disco enche durante um processor do Forge: a tela diz que o loader não instalou, sem falar em espaço.

**Prova.** Do levantamento (leitura do código; o planejador não reconferiu, gravidade baixa): Sim, conferido por leitura na 1.1.3 (5037aa18).

**Plano de conserto.** Depois da falha, conferir o espaço livre da pasta de destino e os códigos de disco cheio na saída; se for o caso, devolver erro de disco. Não há no projeto função de espaço livre (procurei): criar uma pequena. Se uma crate entrar, a linha dela vai também no Cargo.toml da raiz e, se a licença for nova, em deny.toml.

**Teste que deve falhar antes do conserto.** Teste em pmc.rs com espaço livre simulado em zero; hoje sai LoaderInstallFailed.

**Risco do conserto.** Falso positivo se o disco estiver quase cheio por outro motivo: manter o detalhe original.

**De onde veio.** levantamento dos pendentes de 26/12/2026: pdB-49 (&lt;registros da revisão&gt;/para-depois.md:171); s4-26 (&lt;registros da revisão&gt;/pendentes/sobras-2612.md:1727)

### pb-48: Java bloqueado durante a instalação do Forge aparece como erro interno

- **Gravidade:** baixa · **Esforço:** P · **Categoria:** erros
- **Onde:** `crates/warden-launcher/src/engine/pmc.rs:500-505,918`

**Resumo.** Quando o antivírus bloqueia o Java na instalação do Forge, aparece um erro interno sem explicação.

**O defeito.** Java bloqueado durante a instalação do Forge aparece como erro interno. Onde: crates/warden-launcher/src/engine/pmc.rs:500-505,918. Avisos do pacote: Mudança no portablemc entra como patch NOVO em third_party/portablemc/patches/ e no WARDEN.md (a cópia é conferida por hash). Para o espaço livre em disco não há função no projeto nem crate direta: procure primeiro o que o Cargo.lock já traz; crate nova pede registro em THIRD_PARTY.md. Nada de unsafe. Só mexa no jar do Forge, nunca em outra biblioteca sem endereço.

**Quando acontece.** O antivírus bloqueia o Java que roda o processor; o usuário vê erro interno em vez de saber que o Java não abriu.

**Prova.** Do levantamento (leitura do código; o planejador não reconferiu, gravidade baixa): Sim, conferido por leitura na 1.1.3 (5037aa18).

**Plano de conserto.** Reconhecer a origem "spawn: " e devolver a falha de Java (JavaUnusable).

**Teste que deve falhar antes do conserto.** Mudar erro_que_nao_e_de_disco_continua_como_era (pmc.rs:1606): o caso spawn passa a esperar JavaUnusable; hoje é Internal.

**Risco do conserto.** Baixo; o teste atual fixa o comportamento antigo e muda de propósito.

**De onde veio.** levantamento dos pendentes de 26/12/2026: pdB-50 (&lt;registros da revisão&gt;/para-depois.md:172); s4-27 (&lt;registros da revisão&gt;/pendentes/sobras-2612.md:1728)

### pb-49: Queda da internet durante a conexão segura não é reconhecida como falta de internet

- **Gravidade:** baixa · **Esforço:** P · **Categoria:** erros
- **Onde:** `crates/warden-launcher/src/engine/pmc.rs:676-697`

**Resumo.** Se a internet cai em certo momento da instalação do Forge, o Warden não diz que é falta de internet.

**O defeito.** Queda da internet durante a conexão segura não é reconhecida como falta de internet. Onde: crates/warden-launcher/src/engine/pmc.rs:676-697. Avisos do pacote: Mudança no portablemc entra como patch NOVO em third_party/portablemc/patches/ e no WARDEN.md (a cópia é conferida por hash). Para o espaço livre em disco não há função no projeto nem crate direta: procure primeiro o que o Cargo.lock já traz; crate nova pede registro em THIRD_PARTY.md. Nada de unsafe. Só mexa no jar do Forge, nunca em outra biblioteca sem endereço.

**Quando acontece.** A conexão cai no meio do TLS durante o instalador do Forge; o usuário vê falha do loader em vez de falta de internet.

**Prova.** Do levantamento (leitura do código; o planejador não reconferiu, gravidade baixa): Sim, conferido por leitura na 1.1.3 (5037aa18).

**Plano de conserto.** Contar SSLHandshakeException e SSLException como falta de internet só quando a causa for EOFException ou "Remote host terminated the handshake". EOFException sozinha não conta.

**Teste que deve falhar antes do conserto.** Teste em pmc.rs com essa saída do Java (hoje não é rede) e com erro de certificado (continua não sendo).

**Risco do conserto.** Certificado inválido não pode virar "sem internet": coberto no teste.

**De onde veio.** levantamento dos pendentes de 26/12/2026: pdB-53 (&lt;registros da revisão&gt;/para-depois.md:175); s4-24 (&lt;registros da revisão&gt;/pendentes/sobras-2612.md:1721-1722)
