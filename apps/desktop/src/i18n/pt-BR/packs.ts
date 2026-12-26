/**
 * Textos de Meus packs (T02), Criar pack (T03) e Abrir pack (T04). Termos do glossário
 * (QUALITY §8.2) e do protótipo aprovado (`design/prototipo-final/screens-app.js`).
 */
export const packs = {
  lista: {
    titulo: 'Meus packs',
    contagem_one: '{{count}} pack',
    contagem_other: '{{count}} packs',
    lendo: 'Lendo a lista de packs…',
    erro: 'Não foi possível ler a lista de packs.',
    abrirOuImportar: 'Abrir ou importar…',
    abrirOuImportarDica: 'Pack packwiz, .mrpack, zip da CurseForge ou instância do Prism',
    escolhendoPasta: 'Escolhendo a pasta…',
    escolhendoArquivo: 'Escolhendo o arquivo…',
    escolherPasta: 'Escolher pasta…',
    escolherPastaDica: 'Pack packwiz ou instância do Prism, do MultiMC ou do app da CurseForge',
    escolherArquivo: 'Escolher arquivo…',
    escolherArquivoDica: '.mrpack, zip da CurseForge ou zip de instância do Prism',
    criar: 'Criar pack',
    buscar: 'Buscar pack',
    ordenar: 'Ordenar',
    ordem: {
      alterados: 'Ordenar: alterados recentemente',
      nome: 'Ordenar: nome',
      teste: 'Ordenar: último teste',
    },
    legenda: 'Packs registrados neste computador',
    coluna: {
      pack: 'Pack',
      versao: 'Versão',
      ultimoTeste: 'Último teste',
      naoSalvas: 'Não salvas',
      alterado: 'Alterado',
      acoes: 'Ações',
    },
    naoSalvas_zero: 'Nenhuma alteração não salva',
    naoSalvas_one: '{{count}} alteração não salva',
    naoSalvas_other: '{{count}} alterações não salvas',
    minecraft: 'Minecraft {{version}}',
    loader: '{{loader}} {{version}}',
    vanilla: 'vanilla',
    soLeitura: 'Só leitura',
    soLeituraDica: 'O repositório git do pack está num estado que só permite leitura: {{motivo}}',
    abrir: 'Abrir',
    abrirNome: 'Abrir {{name}}',
    maisAcoes: 'Mais ações para {{name}}',
    semData: '—',
    hoje: 'hoje, {{time}}',
    ontem: 'ontem, {{time}}',
    vazio: {
      titulo: 'Você ainda não tem packs',
      texto:
        'Crie um pack do zero, abra um pack packwiz que já está no computador ou importe um modpack de outro app (.mrpack, zip da CurseForge, instância do Prism).',
    },
    semResultado: {
      titulo: 'Nenhum pack com “{{busca}}”',
      texto: 'Confira o nome ou limpe a busca para ver todos os packs.',
      limpar: 'Limpar busca',
    },
    ilegiveis_one: 'Não foi possível ler {{count}} pack.',
    ilegiveis_other: 'Não foi possível ler {{count}} packs.',
    ilegiveisTexto: 'Os outros packs não são afetados.',
    recuperada: {
      inteira: {
        titulo: 'A lista de packs foi reiniciada',
        texto:
          'O arquivo da lista estava estragado e não deu para ler. As pastas dos packs continuam no lugar: para trazer cada pack de volta, use Abrir ou importar… e escolha a pasta dele.',
      },
      parcial: {
        titulo: 'Uma parte da lista de packs não pôde ser lida',
        texto:
          'O arquivo da lista estava estragado, e o que deu para ler continua aqui. Se faltar algum pack, a pasta dele continua no lugar: use Abrir ou importar… e escolha essa pasta.',
      },
      copia: 'Cópia do arquivo estragado:',
    },
  },
  linha: {
    pastaSumiu: 'Pasta não encontrada',
    pastaSumiuMotivo: 'Foi movida ou apagada fora do Warden.',
    ilegivel: 'Não foi possível ler este pack',
    ilegivelMotivo: 'O pack.toml tem um erro ou não pôde ser lido.',
    localizar: 'Localizar…',
    localizando: 'Localizando…',
    verDetalhes: 'Ver detalhes',
    mostrarNaPasta: 'Mostrar na pasta',
    removerDaLista: 'Remover da lista',
  },
  teste: {
    nunca: 'Nunca testado',
    abriu: 'Abriu normalmente',
    travou: 'Travou',
    desconhecido: 'Resultado desconhecido',
  },
  menu: {
    mostrarNaPasta: 'Mostrar na pasta',
    removerDaLista: 'Remover da lista',
    removerDaListaDesc: 'Não apaga nenhum arquivo',
    apagar: 'Apagar pack…',
    apagarDesc: 'Vai para a Lixeira, com o histórico junto',
  },
  remover: {
    titulo: 'Remover “{{name}}” da lista?',
    texto:
      'A pasta e os arquivos do pack continuam no computador, sem nenhuma mudança. Para ver o pack aqui de novo, use Abrir ou importar… e escolha a pasta dele.',
    confirmar: 'Remover da lista',
    confirmando: 'Removendo…',
    feito: '“{{name}}” saiu da lista. Nenhum arquivo foi apagado.',
  },
  apagar: {
    titulo: 'Apagar “{{name}}”?',
    texto:
      'A pasta do pack vai para a Lixeira do Windows, com o histórico de versões junto. Dá para restaurar por lá. Se não houver Lixeira ali (pendrive, pasta de rede) ou o pack não couber nela, a pasta pode ser apagada de vez.',
    confirmar: 'Apagar pack',
    confirmando: 'Apagando…',
    feito: '“{{name}}” foi para a Lixeira.',
  },
  detalhes: {
    titulo: 'Por que “{{name}}” não abre',
    texto: 'O Warden não conseguiu ler o pack.toml desta pasta. O erro técnico está abaixo.',
    pasta: 'Pasta',
    erro: 'Erro',
    copiar: 'Copiar detalhes',
  },
  localizar: {
    feito: 'Pasta de “{{name}}” encontrada.',
    outroPack:
      'Esta pasta é de outro pack: o identificador em .warden/project.toml não é o de “{{name}}”.',
  },
  mostrar: {
    falhou: 'Não foi possível mostrar a pasta.',
  },
  criar: {
    titulo: 'Criar pack',
    etapas: 'Etapas de criar pack',
    etapa: {
      nome: 'Nome e pasta',
      minecraft: 'Versão do Minecraft',
      loader: 'Loader',
      mods: 'Mods iniciais',
      resumo: 'Resumo',
    },
    cancelar: 'Cancelar',
    voltar: 'Voltar',
    proximo: 'Próximo',
    conferindo: 'Conferindo…',
    criar: 'Criar pack',
    criando: 'Criando pack…',
    feito: '“{{name}}” criado.',
    descartar: {
      titulo: 'Descartar o pack novo?',
      texto: 'O que você preencheu no assistente se perde. Nada foi gravado no disco ainda.',
      confirmar: 'Descartar pack novo',
      continuar: 'Continuar criando',
    },
    nome: {
      rotulo: 'Nome do pack',
      dica: 'De 1 a 64 caracteres. Vira o nome da pasta.',
      vazio: 'Dê um nome ao pack.',
      longo: 'Use no máximo 64 caracteres.',
      invalido: 'Este nome não gera uma pasta válida. Use letras ou números.',
    },
    autor: {
      rotulo: 'Autor',
      dica: 'Em branco, fica “{{padrao}}”, o nome do jogador configurado.',
    },
    descricao: {
      rotulo: 'Descrição',
      opcional: '(opcional)',
      placeholder: 'Uma frase sobre o pack',
    },
    pasta: {
      rotulo: 'Pasta',
      escolher: 'Escolher…',
      dica: 'Criada agora, vazia. O Warden não grava nada fora dela.',
      cheia: 'Esta pasta já tem arquivos. Escolha uma pasta vazia ou mude o nome do pack.',
      registrada:
        'Esta pasta já é do pack “{{pack}}”, que está em Meus packs. Escolha outra pasta ou remova esse pack da lista.',
      relativa: 'Use o caminho completo da pasta (por exemplo, C:\\Packs\\meu-pack).',
      padrao: 'Usar a pasta padrão',
    },
    minecraft: {
      buscar: 'Buscar versão (ex.: 1.20)',
      legenda: 'Versão do Minecraft',
      carregando: 'Carregando a lista de versões do Minecraft',
      erroTitulo: 'Não foi possível carregar as versões do Minecraft',
      erroSemInternet:
        'Sem internet e sem uma cópia guardada da lista. Verifique a conexão e tente de novo.',
      cache: 'Lista de versões de {{data}}',
      cacheTexto: 'O servidor não respondeu agora; o Warden usou a lista guardada.',
      melhorEsforco: 'Melhor esforço: versões anteriores a 1.7.10 podem não abrir.',
      nenhuma: 'Nenhuma versão com “{{busca}}”.',
      dica: 'Ordem de lançamento, da mais nova para a mais antiga. Mudar a versão do Minecraft depois é criar outro pack.',
      antigas: 'Versões anteriores a 1.7.10 aparecem com “melhor esforço”: podem não abrir.',
    },
    loader: {
      legenda: 'Loader',
      disponiveis:
        'Só aparecem os loaders que existem para o Minecraft {{mc}}. O recomendado é o melhor deles nesta versão: NeoForge, depois Forge, depois Fabric.',
      carregando: 'Consultando os loaders para o Minecraft {{mc}}…',
      recomendado: 'Recomendado',
      indicadaPeloForge: 'indicada pelo Forge',
      instavel: 'instável',
      outraVersao: 'Escolher outra versão do {{loader}}',
      versaoRotulo: 'Versão do {{loader}}',
      forge: 'Loader mais antigo, com a maior parte dos mods das versões antigas.',
      neoforge: 'Continuação do Forge. Existe a partir do Minecraft 1.20.1.',
      fabric: 'Leve, com mods diferentes dos do Forge.',
      vanilla: 'Nenhum (vanilla)',
      vanillaDesc: 'Só resource packs e shaders.',
      quilt: 'Quilt',
      quiltDesc: 'O Warden ainda não suporta o Quilt.',
      erro: 'Não foi possível consultar as versões do {{loader}}.',
      nenhum: 'Nenhum loader existe para o Minecraft {{mc}}. O pack pode ser vanilla.',
    },
    resumo: {
      meta: 'Minecraft {{mc}} · {{loader}} · por {{autor}}',
      versaoInicial: 'Versão inicial',
      pasta: 'Pasta',
      arquivos: 'Arquivos que o Warden vai criar',
      itens: {
        pack: 'pack.toml e index.toml (o pack em si, no formato packwiz)',
        gitattributes:
          '.gitattributes (impede o Windows de mudar finais de linha e quebrar o pack)',
        ignore: '.packwizignore e .gitignore (só entra no pack o que é conteúdo)',
        changelog: 'CHANGELOG.md, com o cabeçalho do histórico de versões',
        historico: 'Ponto inicial “Pack criado” no histórico (ainda não é uma versão salva)',
      },
    },
  },
  abrir: {
    titulo: 'Abrir pack',
    sub: 'Pasta packwiz em {{path}}',
    escolherOutra: 'Escolher outra pasta',
    lendo: 'Lendo o pack',
    lendoMeta: 'pack.toml, index.toml e os arquivos da pasta',
    quilt: 'Este pack usa {{loader}}, que o Warden ainda não suporta.',
    variosLoaders: 'Este pack declara mais de um loader e não pode ser aberto.',
    loaderDesconhecido: 'Este pack usa um loader que o Warden não conhece.',
    naoMudou: 'Nada foi alterado na pasta. Packs Forge, NeoForge e Fabric abrem normalmente.',
    semPackToml: 'Esta pasta não tem um pack packwiz que o Warden consiga ler.',
    semPackTomlTexto:
      'Escolha a pasta que contém o pack.toml, ou a pasta de uma instância do Prism, do MultiMC ou do app da CurseForge. Para .mrpack e zip da CurseForge, use Abrir ou importar… e Escolher arquivo… em Meus packs.',
    loaderSuportado: 'suportado',
    fatoLoader: 'Loader',
    fatoPasta: 'Pasta',
    soLeituraTitulo: 'Este pack abre só para leitura.',
    soLeituraTexto:
      'O repositório git dele está no meio de outra operação ou sem branch ativa. O Warden não muda nada até isso ser resolvido fora dele.',
    higiene: {
      titulo_one: '{{count}} arquivo não deveria ir para quem joga o pack',
      titulo_other: '{{count}} arquivos não deveriam ir para quem joga o pack',
      limpar: 'Limpar',
      limparArquivo: 'Limpar {{path}}',
      arquivo: 'Arquivo',
      tamanho: 'Tamanho',
      motivo: 'Motivo',
      pasta: 'pasta',
      noIndice: 'vai para os jogadores',
      pessoais:
        'Mundos (saves) e capturas de tela (screenshots) vêm desmarcados, porque são arquivos seus. Marque se quiser limpar também.',
      seguranca:
        'Antes de limpar, o Warden guarda um ponto de segurança. O que o histórico do pack não guarda, como mundos e capturas de tela, vai para a Lixeira do sistema, se este disco tiver uma e o arquivo couber nela.',
      agoraNao: 'Agora não',
      limparEAbrir_one: 'Limpar {{count}} arquivo e abrir',
      limparEAbrir_other: 'Limpar {{count}} arquivos e abrir',
      limpando: 'Limpando e abrindo…',
      nenhumMarcado: 'Nenhum arquivo marcado: “Agora não” abre o pack sem limpar.',
    },
    controles: {
      titulo: 'Arquivos de controle',
      texto:
        'Estes arquivos protegem o pack: um impede o Windows de mudar finais de linha, os outros evitam que lixo vá para os jogadores.',
      falta: 'falta',
      diferente: 'diferente do padrão',
      adicionar: 'Adicionar os arquivos de controle do Warden',
      verDiferenca: 'Ver a diferença em {{path}}',
      obrigatorio:
        'De qualquer jeito, o Warden acrescenta ao .packwizignore as linhas que impedem .warden/ e CHANGELOG.md de entrarem no pack.',
    },
    cancelar: 'Cancelar',
    abrir: 'Abrir pack',
    abrindo: 'Abrindo…',
    abrirLeitura: 'Abrir só para leitura',
    copia:
      'Este pack é uma cópia de outro da lista e ganhou um identificador novo. Os dois têm testes separados.',
    movido:
      'Este pack já estava na lista e mudou de lugar: a pasta antiga não tem mais este pack. O Warden passou a usar esta pasta. Se este pack era publicado no GitHub, a pasta nova continua ligada ao mesmo repositório.',
    obrigatorias: 'Linhas acrescentadas ao .packwizignore: {{linhas}}',
    limpos_one:
      '{{count}} arquivo limpo. Para recuperar, veja os pontos de segurança no Histórico ou a Lixeira do sistema.',
    limpos_other:
      '{{count}} arquivos limpos. Para recuperar, veja os pontos de segurança no Histórico ou a Lixeira do sistema.',
    limpezaFalhou: 'O pack foi aberto, mas a limpeza não terminou.',
    abrirMesmoAssim: 'Abrir o pack',
    feito: '“{{name}}” está em Meus packs.',
  },
  motivo: {
    padrao: {
      required: 'arquivo do próprio Warden',
      runtime: 'dados do jogo ou do launcher',
      secretsAndTools: 'segredo ou arquivo de ferramenta',
      serverOnly: 'arquivo de servidor ou do instalador',
      anyDepth: 'arquivo temporário',
    },
    copia: 'cópia de segurança',
    log: 'registro (log)',
    instalador: 'ferramenta, não conteúdo',
    outroPrograma: 'arquivo de outro programa',
    desativado: 'mod desativado',
    raizDesconhecida: 'item desconhecido na raiz do pack',
    grande: 'arquivo grande que não é mod',
    cache_one: 'pasta com {{count}} arquivo, parece cache',
    cache_other: 'pasta com {{count}} arquivos, parece cache',
    link: 'link simbólico (o packwiz não segue)',
  },
  pack: {
    sub: 'Minecraft {{mc}} · {{loader}}',
    limpar_one: 'Limpar {{count}} arquivo',
    limpar_other: 'Limpar {{count}} arquivos',
    limpando: 'Limpando…',
  },
} as const;

// Registro do namespace (veja ../catalogo.ts).
declare module '../catalogo' {
  interface Catalogo {
    packs: typeof packs;
  }
}
