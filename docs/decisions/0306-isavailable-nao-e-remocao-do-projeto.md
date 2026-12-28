# ADR-0306: `isAvailable` falso não quer dizer que o projeto da CurseForge foi removido

- **Status:** aceita · **Data:** 2026-12-27 · **Origem:** revisão da tarefa W-04; muda parte de uma decisão do dono (o sinal de remoção do projeto na [0042](0042-manutencao-e-substitutos.md)), e ele será avisado

## Contexto

A ADR-0042 e a SPEC T29 contavam o projeto "indisponível" (`isAvailable = false`) como removido da CurseForge. Na API real esse campo só diz se o projeto aparece na busca (pesquisa 03). Numa amostra de 27/12/2026, todos os projetos no estado 8 (abandonado) e cerca de 11% dos aprovados (estado 4) vieram com `isAvailable` falso, quase todos com arquivo aprovado no ar. O Warden acusava de removido um mod que os jogadores baixam normalmente, e "Marcado como abandonado" nunca aparecia.

## Decisão

1. **O projeto só é "Removido da CurseForge"** quando falta no lote `POST /v1/mods` ou está no estado 9 (Deleted).
2. **Os estados 7 e 8** são "Arquivado pelo autor" e "Marcado como abandonado", com qualquer `isAvailable`.
3. **O `isAvailable` do arquivo continua valendo:** falso é "Arquivo removido".

## Alternativas consideradas

- Contar `isAvailable` falso só quando o estado não é 4, 7 nem 8: não há caso conhecido de projeto removido que a regra pegaria, e o arquivo que sumiu já é apontado pelo lote de arquivos.

## Consequências

- Um projeto que a CurseForge tirou da busca, sem marcar como deletado e com o arquivo no ar, não é apontado.
