/**
 * Textos de notas e grupos dos mods (SPEC T31; protótipo `mods-grupos`, `mods-nota` e `grupos`;
 * seletor vazio do DESIGN-SYSTEM).
 */
export const notasEGrupos = {
  linha: {
    nota: 'Nota',
    grupos: 'Grupos',
    mais_one: ' outro grupo: {{nomes}}',
    mais_other: ' outros grupos: {{nomes}}',
  },
  barra: {
    buscar: 'Buscar no pack e nas notas',
    agrupar: 'Agrupar por',
    agruparTipo: 'Agrupar por: tipo',
    agruparGrupo: 'Agrupar por: grupo',
    agruparNenhum: 'Agrupar por: nenhum',
    grupo: 'Grupo',
    grupoTodos: 'Grupo: todos',
    grupoNome: 'Grupo: {{nome}}',
    grupoNenhum: 'Grupo: sem grupo',
    gruposDoPack: 'Grupos do pack…',
  },
  lista: {
    semGrupo: 'Sem grupo',
    subtitulo: 'Agrupados pelos seus grupos; um mod em dois grupos aparece nos dois.',
    vazioTitulo: 'Nenhum grupo ainda',
    vazioTexto: 'Crie grupos para juntar mods pelo assunto, como Performance ou Geração de mundo.',
    novo: 'Novo grupo',
    filtroTitulo: 'Nenhum mod no grupo {{nome}}.',
    filtroTexto:
      'O grupo foi criado, mas nenhum mod foi posto nele ainda. Selecione mods na lista e use “Pôr no grupo”.',
    limparFiltro: 'Limpar filtro',
  },
  seletor: {
    botao: 'Pôr no grupo',
    titulo: 'Pôr no grupo',
    tituloUm: 'Pôr {{nome}} no grupo',
    // Em português, o zero cairia no singular.
    mods_zero: '{{count}} mods',
    mods_one: '{{count}} mod',
    mods_other: '{{count}} mods',
    vazioTitulo: 'Nenhum grupo ainda.',
    vazio: 'Crie um para juntar mods por assunto, como Desempenho ou Geração de mundo.',
    novo: 'Novo grupo…',
  },
  dialogo: {
    titulo: 'Grupos do pack',
    descricao:
      'Grupos juntam mods pelo assunto. Um mod pode estar em vários grupos. Os grupos e as notas são só seus: ficam no pack, mas não vão para os jogadores.',
    vazioTitulo: 'Nenhum grupo ainda.',
    vazio: 'Crie grupos para juntar mods pelo assunto, como Performance ou Geração de mundo.',
    campo: 'Novo grupo',
    exemplo: 'Ex.: Magia',
    criar: 'Criar grupo',
    dica: 'Até 32 caracteres, sem repetir o nome de outro grupo.',
    fechar: 'Fechar',
  },
  bloco: {
    titulo: 'Nota e grupos',
    rotulo: 'Por que este mod está no pack?',
    exemplo: 'Ex.: deixa o jogo mais leve em PCs fracos',
    contador: '{{n}} de {{max}}',
    caracteres: ' caracteres',
    dica: 'Aparece na lista de Mods. Fica guardada no pack, só para você: não vai para os jogadores, a menos que você inclua as notas no resumo da versão.',
    salvo: 'Salvo no pack',
    grupos: 'Grupos',
    nenhum: 'Nenhum grupo',
    tirar: 'Tirar do grupo {{nome}}',
    porque: 'Por que está no pack:',
  },
  ilegivel: {
    titulo: 'Não foi possível ler as notas e os grupos do pack.',
    lista: 'A lista funciona sem eles.',
    detalhe:
      'O arquivo .warden/mods.toml tem um erro. A lista e os detalhes funcionam sem as notas e os grupos até o arquivo ser corrigido.',
    detalheLinha:
      'O arquivo .warden/mods.toml tem um erro na linha {{linha}}. A lista e os detalhes funcionam sem as notas e os grupos até o arquivo ser corrigido.',
    ver: 'Ver detalhes',
  },
  resumo: {
    salvar: 'Incluir as notas dos mods no resumo',
    publicar: 'Incluir as notas dos mods',
    descricao:
      'Acrescenta a nota de cada mod adicionado ou removido. As notas são suas: marque só se puderem ir para os jogadores.',
  },
  historico: {
    titulo: 'Notas e grupos',
    notas_one: '{{count}} nota',
    notas_other: '{{count}} notas',
    grupos_one: '{{count}} grupo novo',
    grupos_other: '{{count}} grupos novos',
    ambos: '{{notas}} e {{grupos}}',
  },
} as const;

// Registro do namespace (veja ../catalogo.ts).
declare module '../catalogo' {
  interface Catalogo {
    notasEGrupos: typeof notasEGrupos;
  }
}
