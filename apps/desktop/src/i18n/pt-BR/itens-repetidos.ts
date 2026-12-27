/**
 * Textos da página "Itens repetidos entre mods" (SPEC T32; ADR-0046; W-09). Protótipo aprovado:
 * `design/prototipo-final/screens-pro-problemas.js` (`repetidos`). É sempre um conselho: nada
 * daqui usa "erro", "aviso" ou "problema".
 *
 * As frases que falam do tipo de item (`lingote`, `placa`) usam `tipos`: `proprio` depois de
 * "têm", `um` depois de "usarem" e `outro` depois de "esconde".
 */
export const itensRepetidos = {
  titulo: 'Itens repetidos entre mods',
  descricao:
    'Materiais que mais de um mod adiciona. É um conselho: nada vai travar por causa disso.',
  voltar: 'Problemas',
  porQue:
    'Com itens repetidos, o jogador acaba com lingotes que parecem iguais mas não empilham, e com veios de minério demais no mundo. Minério em dobro é difícil de desfazer depois que o mundo foi gerado.',
  verificarAgora: 'Verificar agora',
  verificando: 'Verificando…',
  testar: 'Testar',
  lido: {
    test: 'Lido dos arquivos dos mods no último teste, {{quando}}',
    check: 'Lido dos arquivos dos mods {{quando}}',
  },
  quando: {
    today: 'hoje às {{hora}}',
    yesterday: 'ontem às {{hora}}',
    other: '{{data}}',
  },
  lendo: 'Lendo os arquivos dos mods',
  lendoTags_one: 'Lendo as tags de material de {{count}} mod',
  lendoTags_other: 'Lendo as tags de material de {{count}} mods',
  lendoNota: 'Só os arquivos dos mods são lidos. O jogo não é aberto.',
  erroLer: 'Não foi possível ler os itens repetidos.',
  erroVerificar: 'Não foi possível verificar os itens repetidos.',
  semDados: {
    titulo: 'Ainda não verificado.',
    texto: 'A verificação lê os arquivos dos mods. Faça um teste ou clique em Verificar agora.',
  },
  vazio: {
    titulo: 'Nenhum material repetido entre os mods do pack.',
    texto_one:
      'Lingotes, pepitas, pós, placas, minérios e blocos de material foram conferidos no {{count}} mod.',
    texto_other:
      'Lingotes, pepitas, pós, placas, minérios e blocos de material foram conferidos nos {{count}} mods.',
  },
  aproximada: {
    titulo: 'No Minecraft {{minecraft}} a leitura é aproximada.',
    texto:
      'Nesta versão os mods registram os materiais em código. O Warden lê os nomes do dicionário de minérios nos arquivos de idioma e os arquivos de geração de minério conhecidos. O que é feito só em código ou por scripts do CraftTweaker fica de fora.',
  },
  solucao: {
    titulo: 'Solução para {{alvo}}',
    almostunified:
      '<b>AlmostUnified</b> faz os mods usarem um item só: reescreve as receitas e esconde os repetidos no JEI.',
    unidict:
      '<b>UniDict</b> faz as receitas e as máquinas usarem um item só, pelo dicionário de minérios.',
    semMinerio:
      'Nesta versão ele não unifica a geração de minério. Para não ter veios em dobro, desligue o minério repetido na config de um dos mods.',
    parado: 'Está sem atualização desde {{ano}} e não mexe na geração de minério.',
    adicionar: 'Adicionar {{nome}}',
    adicionado: '{{nome}} adicionado ao pack',
  },
  instalado: {
    titulo: 'O {{nome}} {{versao}} está no pack.',
    tituloSemVersao: 'O {{nome}} está no pack.',
    faz: 'Ele faz os mods usarem um item só.',
    fazPara_one: 'Ele faz os mods usarem um item só para o {{count}} material abaixo.',
    fazPara_other: 'Ele faz os mods usarem um item só para os {{count}} materiais abaixo.',
    config: 'A config fica em {{pasta}}/.',
    semMinerio: 'Nesta versão ele não unifica a geração de minério.',
    abrirConfig: 'Abrir a config',
  },
  lista: 'Materiais repetidos',
  conselho: 'Conselho',
  unificadoPor: 'Unificado pelo {{nome}}',
  resumo: {
    itens_one: '{{count}} mod tem {{proprio}}',
    itens_other: '{{count}} mods têm {{proprio}}',
    soMinerio: '{{count}} mods geram minério',
    soMinerioProvavel: '{{count}} mods provavelmente geram minério',
    minerio_zero: 'nenhum gera minério',
    minerio_one: 'só {{count}} gera minério',
    minerio_other: '{{count}} geram minério',
    minerioProvavel_one: 'só {{count}} provavelmente gera minério',
    minerioProvavel_other: '{{count}} provavelmente geram minério',
    provavel: 'leitura provável',
  },
  verMods_one: 'Ver o {{count}} mod',
  verMods_other: 'Ver os {{count}} mods',
  geraMinerio: 'gera minério',
  geraMinerioProvavel: 'provavelmente gera minério',
  soItem: 'só item',
  comoSabemos: 'Como sabemos:',
  evidencia: {
    tag_one: 'tag <c>{{tags}}</c> no jar de {{count}} mod',
    tag_other: 'tag <c>{{tags}}</c> nos jars de {{count}} mods',
    nome_one: 'nome <c>{{nome}}</c> nos arquivos de {{count}} mod',
    nome_other: 'nome <c>{{nome}}</c> nos arquivos de {{count}} mods',
    nomeIdioma_one: 'nome <c>{{nome}}</c> nos arquivos de idioma de {{count}} mod',
    nomeIdioma_other: 'nome <c>{{nome}}</c> nos arquivos de idioma de {{count}} mods',
    minerio: 'minério em <c>{{pasta}}</c> {{mods}}',
    minerioMuitos: 'minério em <c>{{pasta}}</c> de {{total}} mods',
    doMod: 'do {{nome}}',
    certain: 'confiança: certa',
    probable: 'confiança: provável',
  },
  sugestao: 'Sugestão:',
  sugestaoAntiga: 'Sugestão para Minecraft {{minecraft}}:',
  conserto: {
    minerio:
      'o {{nome}} faz as receitas usarem {{um}} só. Nesta versão, os {{minerios}} minérios continuam aparecendo: desligue um deles na config do mod.',
    item: 'o {{nome}} faz as receitas usarem {{um}} só e esconde {{outro}} no JEI.',
    antiga: 'o {{nome}} faz o mesmo papel nesta versão.',
    feitoMinerio:
      'As receitas usam {{um}} só. Os {{minerios}} minérios continuam aparecendo no mundo: desligue um na config do mod.',
    feitoItem_one: 'As receitas usam {{um}} só e {{outro}} fica escondido no JEI.',
    feitoItem_other: 'As receitas usam {{um}} só e {{outro}} ficam escondidos no JEI.',
    feitoItemF_one: 'As receitas usam {{um}} só e {{outro}} fica escondida no JEI.',
    feitoItemF_other: 'As receitas usam {{um}} só e {{outro}} ficam escondidas no JEI.',
    feito: 'As receitas usam {{um}} só.',
  },
  tipos: {
    ingot: { proprio: 'o próprio lingote', um: 'um lingote' },
    ore: { proprio: 'o próprio minério', um: 'um minério' },
    raw: { proprio: 'o próprio minério bruto', um: 'um minério bruto' },
    dust: { proprio: 'o próprio pó', um: 'um pó' },
    plate: { proprio: 'a própria placa', um: 'uma placa' },
    nugget: { proprio: 'a própria pepita', um: 'uma pepita' },
    block: { proprio: 'o próprio bloco', um: 'um bloco' },
  },
  outro: {
    masculino_one: 'o outro',
    masculino_other: 'os outros',
    feminino_one: 'a outra',
    feminino_other: 'as outras',
  },
} as const;

// Registro do namespace (veja ../catalogo.ts).
declare module '../catalogo' {
  interface Catalogo {
    itensRepetidos: typeof itensRepetidos;
  }
}
