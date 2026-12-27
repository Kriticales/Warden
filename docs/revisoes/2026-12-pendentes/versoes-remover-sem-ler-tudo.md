<!-- gerado por gera-pendentes.py -->

# A janela de remover um mod abre rápido mesmo com arquivos próprios muito grandes

- **Pacote:** `versoes-remover-sem-ler-tudo`
- **Gravidade mais alta:** baixa · **Achados:** 1 (gravidade: 1 baixa)
- **Trabalho de conferir o conserto:** médio
- **Depende de:** [`versoes-mundos-fora-da-versao-salva`](versoes-mundos-fora-da-versao-salva.md) (pendente)
- **Vem antes de:** [`docs-desempenho`](docs-desempenho.md), [`rust-formatacao`](rust-formatacao.md)

## O que o conserto pode alterar

- `crates/warden-versioning/src/versions.rs`: on_disk e kept_in_versions
- `crates/warden-versioning/tests/versoes.rs`: casos novos, no fim
- `crates/warden-project/benches/pack_grande.rs`: a medida antes e depois

## Notas do planejamento

Escritas por quem planejou, só por leitura. Confira no código antes de confiar.

CUIDADO: responder "está guardado numa versão" sem estar faz o arquivo ser apagado SEM Lixeira. Na dúvida, leia o arquivo inteiro como hoje: tamanho diferente do guardado pula a leitura (seguro); data e tamanho iguais aos do índice só valem com a regra do git para arquivo mexido no mesmo segundo do índice. Meça antes: se só a comparação de tamanho já resolver o caso comum, pare nela e diga isso. A trava de leitura é pega no mesmo lugar; só fica presa por menos tempo. A dependência de versoes-mundos-fora-da-versao-salva é só pelo arquivo de testes versoes.rs.

## Achados

### pa-31: A janela de Remover demora em packs com arquivos próprios muito grandes

- **Gravidade:** baixa · **Esforço:** M · **Categoria:** desempenho
- **Onde:** `crates/warden-versioning/src/versions.rs:243`
- **Também em:** `apps/desktop/src-tauri/src/commands/inventory.rs:241`, `crates/warden-versioning/tests`, `crates/warden-project/benches/pack_grande.rs`

**Resumo.** A janela de remover um mod demora a abrir quando o pack tem arquivos próprios muito grandes, porque o Warden lê todos por inteiro. Passa a ler só o necessário.

**O defeito.** A janela de Remover demora em packs com arquivos próprios muito grandes

COMO ESTÁ HOJE (levantamento de 26/12/2026, sobre a 1.1.3, commit 5037aa18):

read_for_removal pede a situação dos alvos e de TODOS os outros mods; kept_in_versions calcula o hash do arquivo inteiro de cada um que está em alguma versão, com a trava de leitura na mão. Os .pw.toml são pequenos; pesam os jars próprios.

CONFERÊNCIA DO PLANEJADOR (por leitura do código; nada foi executado):

Conferido: on_disk calcula Oid::hash_file do arquivo inteiro.

**Quando acontece.** 20 jars próprios de 100 MB: remover um mod qualquer lê 2 GB antes de a janela abrir.

**Prova.** Leitura do código da 1.1.3, com os trechos citados na descrição. Nada foi executado, salvo onde a descrição diz o contrário (placar da CI, logs, experimento).

**Plano de conserto.** on_disk: antes de ler, comparar o tamanho do disco com o do blob (odb.read_header) e pular o hash se diferem; se iguais, usar a entrada do índice do git quando tamanho e data conferem (o hash já está lá) e só então ler. Medir antes no bench de pack grande.

**Teste que deve falhar antes do conserto.** warden-versioning/tests: contador de leituras (ou arquivo sem permissão de leitura, com a mesma data e tamanho do índice): kept_in_versions responde sem abrir o arquivo. Hoje abre.

**Risco do conserto.** Data igual com conteúdo diferente (regra "racy" do git): na dúvida, ler. Errar para "guardado" faria apagar sem Lixeira: por isso data no mesmo segundo do índice não vale. Encurta o tempo com a trava, não muda como é pega.

**De onde veio.** docs/versoes/1.1.3.md:237 (item notas-64 de pendentes/a/levantamento)
