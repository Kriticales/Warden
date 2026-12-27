<!-- gerado por gera-pendentes.py -->

# Remover e limpar usam a Lixeira direito, sem trabalho repetido e sem confundir o OneDrive com atalho

- **Pacote:** `remover-e-lixeira`
- **Gravidade mais alta:** média · **Achados:** 4 (gravidade: 1 média, 3 baixas)
- **Trabalho de conferir o conserto:** grande
- **Depende de:** [`versoes-mundos-fora-da-versao-salva`](versoes-mundos-fora-da-versao-salva.md) (pendente), `configs-pessoais-sem-perda` (já entrou)
- **Vem antes de:** [`importar-cancelar-e-nomes`](importar-cancelar-e-nomes.md), [`rust-formatacao`](rust-formatacao.md), [`trocar-versao-e-previa`](trocar-versao-e-previa.md)

## O que o conserto pode alterar

- `crates/warden-packwiz/src/hygiene.rs`: pb-72: Tirar is_junction e usar só file_type().is_symlink(), que no Rust já vale para link simbólico e junção (pontos de nova análise que trocam o nome). As…
- `crates/warden-project/src/remove.rs`: pb-73: Pular tx.commit quando só há arquivos para a Lixeira (to_trash não vazio e nenhuma exclusão na transação), chamando antes a conferência…
- `crates/warden-project/src/hygiene.rs`: pb-73: Pular tx.commit quando só há arquivos para a Lixeira (to_trash não vazio e nenhuma exclusão na transação), chamando antes a conferência…; pb-74: teste: Em hygiene.rs: subpasta sem permissão e Lixeira simulada; hoje ela não é chamada, depois é.
- `crates/warden-project/src/trash.rs`: pb-75: Remover trash_pack e a reexportação, se houver.
- `crates/warden-project/src/lib.rs`: pb-75: Remover trash_pack e a reexportação, se houver.

## Notas do planejamento

Escritas por quem planejou, só por leitura. Confira no código antes de confiar.

Remover com a Lixeira: se o packwiz falhar depois de o arquivo ter ido, a mensagem tem de dizer onde ele está. Não mexa em commit_inner. O caso do OneDrive só se prova na CI do Windows. A forma de pegar a trava não muda. O mesmo teste errado existe em crates/warden-import/src/archive.rs:612: é o pb-199, do pacote importar-cancelar-e-nomes; não mexa lá.

ARQUIVOS DIVIDIDOS (o que veio antes já está no tronco: releia o arquivo; do que vem depois, não faça a parte): hygiene.rs depois de versoes-mundos-fora-da-versao-salva; remove.rs depois de configs-pessoais-sem-perda; src/lib.rs antes de trocar-versao-e-previa.

## Achados

### pb-72: No Windows, pasta do OneDrive pode ser tratada como atalho na limpeza

- **Gravidade:** média · **Esforço:** P · **Categoria:** dados
- **Onde:** `crates/warden-packwiz/src/hygiene.rs:574 e 601-607; crates/warden-project/src/hygiene.rs:354-356`
- **Também em:** `crates/warden-project/src/hygiene.rs:354-356`

**Resumo.** No Windows, uma pasta guardada pelo OneDrive pode ser tratada como atalho pela limpeza.

**O defeito.** No Windows, pasta do OneDrive pode ser tratada como atalho na limpeza. Onde: crates/warden-packwiz/src/hygiene.rs:574 e 601-607; crates/warden-project/src/hygiene.rs:354-356. Avisos do pacote: Remover com a Lixeira: se o packwiz falhar depois de o arquivo ter ido, a mensagem tem de dizer onde ele está. Não mexa em commit_inner. O caso do OneDrive só se prova na CI do Windows. A forma de pegar a trava não muda. O mesmo teste errado existe em crates/warden-import/src/archive.rs:612: é o pb-199, do pacote importar-cancelar-e-nomes; não mexa lá.

**Quando acontece.** Pack dentro da pasta Documentos sincronizada pelo OneDrive: a pasta é apontada como atalho e vem marcada, o conteúdo dela deixa de ser conferido (mundos, registros, lixo) e o Limpar pula o item sem dizer.

**Prova.** CONFERIDO PELO PLANEJADOR no código de 5037aa18: Li is_junction (packwiz/hygiene.rs:601: qualquer FILE_ATTRIBUTE_REPARSE_POINT). Que o OneDrive mostre esse atributo ao app é inferência. | LEVANTAMENTO: Sim, por leitura. is_junction aceita qualquer ponto de nova análise (atributo 0x400), e a limpeza só remove o que is_symlink() reconhece. Se o Windows mostra esse atributo ao Warden nos arquivos do OneDrive não foi conferido.

**Plano de conserto.** Tirar is_junction e usar só file_type().is_symlink(), que no Rust já vale para link simbólico e junção (pontos de nova análise que trocam o nome). As duas crates passam a usar a mesma regra.

**Teste que deve falhar antes do conserto.** Teste cfg(windows) em warden-packwiz: junção continua apontada como atalho. Não há jeito simples de criar um ponto do OneDrive no teste; extrair a decisão numa função e testá-la com o atributo sem ser link.

**Risco do conserto.** Só se prova na CI do Windows. Que is_symlink reconhece junção é conhecimento da biblioteca padrão; os testes de junção de hygiene_clean.rs já dependem disso.

**De onde veio.** levantamento dos pendentes de 26/12/2026: s1-4 (&lt;registros da revisão&gt;/pendentes/sobras-2612.md:225 (acab-higiene-links-e-indice))

### pb-73: rc3-4: remover arquivo próprio não salvo roda o packwiz refresh duas vezes

- **Gravidade:** baixa · **Esforço:** P · **Categoria:** dados
- **Onde:** `crates/warden-project/src/remove.rs:285-292; crates/warden-project/src/hygiene.rs:436-455`
- **Também em:** `crates/warden-project/src/hygiene.rs:436-455`

**Resumo.** Remover um arquivo seu que ainda não foi salvo faz o Warden atualizar o índice do pack duas vezes, e demora o dobro.

**O defeito.** rc3-4: remover arquivo próprio não salvo roda o packwiz refresh duas vezes. Onde: crates/warden-project/src/remove.rs:285-292; crates/warden-project/src/hygiene.rs:436-455. Avisos do pacote: Remover com a Lixeira: se o packwiz falhar depois de o arquivo ter ido, a mensagem tem de dizer onde ele está. Não mexa em commit_inner. O caso do OneDrive só se prova na CI do Windows. A forma de pegar a trava não muda. O mesmo teste errado existe em crates/warden-import/src/archive.rs:612: é o pb-199, do pacote importar-cancelar-e-nomes; não mexa lá.

**Quando acontece.** Remover um único mod adicionado do computador e ainda não salvo: o packwiz varre o pack duas vezes; num pack grande a janela demora o dobro.

**Prova.** Do levantamento (leitura do código; o planejador não reconferiu, gravidade baixa): Sim. tx.commit roda um refresh e trash_and_refresh roda outro. | Outra fonte (registro-31): Lido: tx.commit roda mesmo com a transação vazia, e trash_and_refresh roda outro refresh. | Outra fonte (soltos-3): Lido: tx.commit roda sempre; com tudo em to_trash a transação está vazia e trash_and_refresh (hygiene.rs:444-462) roda outro refresh. commit_inner não pula o refresh com changes vazio, de propósito. Mesmo item: pb-73, pb-73.

**Plano de conserto.** Pular tx.commit quando só há arquivos para a Lixeira (to_trash não vazio e nenhuma exclusão na transação), chamando antes a conferência required_block. O ponto de segurança continua sendo criado antes. Não mexer em commit_inner. Fazer o mesmo no Limpar (hygiene::fix), que é o gêmeo.

**Teste que deve falhar antes do conserto.** Com o packwiz falso, contar os refreshes ao remover só um arquivo próprio não salvo: hoje 2, deve ser 1. Outro caso: remoção mista (metafile + arquivo) segue íntegra.

**Risco do conserto.** Hoje o primeiro refresh serve de ensaio: se o packwiz falhar, nada foi à Lixeira. Depois do conserto o arquivo já estaria na Lixeira (recuperável) e o erro precisa dizer isso ou devolver o arquivo.

**De onde veio.** levantamento dos pendentes de 26/12/2026: pdA-5 (&lt;registros da revisão&gt;/para-depois.md:16); registro-31 (docs/revisoes/2026-12-revisao-completa.md:226); soltos-3 (lista.py: rc3-4)

### pb-74: Um arquivo que some durante a limpeza impede apagar pela Lixeira

- **Gravidade:** baixa · **Esforço:** P · **Categoria:** dados
- **Onde:** `crates/warden-project/src/hygiene.rs:180-210`

**Resumo.** Se um arquivo some durante a limpeza, o pack não consegue ir para a Lixeira.

**O defeito.** Um arquivo que some durante a limpeza impede apagar pela Lixeira. Onde: crates/warden-project/src/hygiene.rs:180-210. Avisos do pacote: Remover com a Lixeira: se o packwiz falhar depois de o arquivo ter ido, a mensagem tem de dizer onde ele está. Não mexa em commit_inner. O caso do OneDrive só se prova na CI do Windows. A forma de pegar a trava não muda. O mesmo teste errado existe em crates/warden-import/src/archive.rs:612: é o pb-199, do pacote importar-cancelar-e-nomes; não mexa lá.

**Quando acontece.** Ao remover uma pasta, um arquivo some entre listar e ler, ou uma subpasta está sem permissão: clear_read_only devolve erro e a Lixeira nem é tentada, mesmo sem arquivo somente leitura.

**Prova.** Do levantamento (leitura do código; o planejador não reconferiu, gravidade baixa): Sim, conferido por leitura na 1.1.3 (5037aa18). | Outra fonte (registro-15): Lido: system_trash devolve erro se clear_read_only falha em qualquer entrada, inclusive num arquivo que sumiu entre a listagem e a leitura. | Outra fonte (s2-77): Vale: clear_read_only (hygiene.rs:192) para no primeiro erro e system_trash (hygiene.rs:182) nem tenta a Lixeira. | Outra fonte (soltos-29): Lido: clear_read_only sai no primeiro erro. Mesmo item: pb-74, pb-74 (não duplicar).

**Plano de conserto.** Tolerar o erro por arquivo, registrar no log e tentar a Lixeira assim mesmo; se ela recusar, vale o erro dela.

**Teste que deve falhar antes do conserto.** Em hygiene.rs: subpasta sem permissão e Lixeira simulada; hoje ela não é chamada, depois é.

**Risco do conserto.** Baixo.

**De onde veio.** levantamento dos pendentes de 26/12/2026: pdB-36 (&lt;registros da revisão&gt;/para-depois.md:148); registro-15 (docs/revisoes/2026-12-revisao-completa.md:203); s2-77 (&lt;registros da revisão&gt;/pendentes/sobras-2612.md:852); soltos-29 (acabamento/revisao-de-liberacao-113-resultado.json: cobertura (crates-do-pack, Lixeira))

### pb-75: Função trash_pack ficou sem uso

- **Gravidade:** baixa · **Esforço:** P · **Categoria:** dados
- **Onde:** `crates/warden-project/src/trash.rs:12`

**Resumo.** Sobrou no código uma função que ninguém usa.

**O defeito.** Função trash_pack ficou sem uso. Onde: crates/warden-project/src/trash.rs:12. Avisos do pacote: Remover com a Lixeira: se o packwiz falhar depois de o arquivo ter ido, a mensagem tem de dizer onde ele está. Não mexa em commit_inner. O caso do OneDrive só se prova na CI do Windows. A forma de pegar a trava não muda. O mesmo teste errado existe em crates/warden-import/src/archive.rs:612: é o pb-199, do pacote importar-cancelar-e-nomes; não mexa lá.

**Quando acontece.** Código público sem chamador; o app usa trash_pack_with (packs.rs:296).

**Prova.** Do levantamento (leitura do código; o planejador não reconferiu, gravidade baixa): Sim, conferido por leitura na 1.1.3 (5037aa18).

**Plano de conserto.** Remover trash_pack e a reexportação, se houver.

**Teste que deve falhar antes do conserto.** Sem teste próprio: compilação e clippy.

**Risco do conserto.** Nenhum.

**De onde veio.** levantamento dos pendentes de 26/12/2026: pdB-37 (&lt;registros da revisão&gt;/para-depois.md:148); s2-76 (&lt;registros da revisão&gt;/pendentes/sobras-2612.md:850)
