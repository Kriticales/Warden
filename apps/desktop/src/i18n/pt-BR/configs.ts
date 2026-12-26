/**
 * Seção Configs do pack (SPEC T12; protótipo `configs`): árvore de arquivos à esquerda, editor
 * de texto à direita. As frases da busca em todas as configs, do formulário e dos padrões
 * entram com a C-05, a C-04 e a C-06.
 */
export const configs = {
  titulo: 'Configs',
  sub: 'Arquivos de ajuste e scripts do pack. Comentários e formatação são preservados.',
  carregando: 'Lendo os arquivos…',
  erroArvore: 'Não foi possível ler os arquivos.',
  recarregar: 'Reler os arquivos',
  origem: {
    rotulo: 'Quais configs mostrar',
    pack: 'Do pack',
    test: 'Do teste local',
    compare: 'Comparar',
    legendaPack: 'Vão para os jogadores',
    legendaPackTexto: 'na próxima versão publicada.',
    legendaTeste: 'Só neste computador.',
    legendaTesteTexto: 'Valem nos seus testes; os jogadores não recebem.',
    legendaComparar: 'Comparar:',
    legendaCompararTexto: 'o teste local ao lado do pack.',
    semTeste: 'O teste local aparece depois do primeiro teste do pack.',
  },
  filtros: {
    rotulo: 'Filtros',
    mudouCurto: 'Mudou do padrão',
    difere: 'Só o que difere do pack',
    difereCurto: 'Diferente do pack',
    difereDica: 'Só arquivos em que o teste local está diferente do pack',
    nenhum: 'Nenhum arquivo com esses filtros.',
    mudouErro: 'Não foi possível listar o que mudou do padrão.',
  },
  grupos: {
    pack: 'No pack',
    packArvore: 'Configs que estão no pack',
    teste: 'Só no teste',
    testeArvore: 'Configs que estão só no teste',
    testeNota: 'O jogo criou ao abrir. Os jogadores não recebem.',
    pessoal: 'Só neste computador',
    pessoalArvore: 'Preferências pessoais',
    pessoalNota: 'Preferências pessoais. Voltam em todo teste.',
    vazio: 'Nenhuma com esses filtros.',
    soTesteAviso_one: '{{count}} config está só no teste.',
    soTesteAviso_other: '{{count}} configs estão só no teste.',
    soTesteAvisoTexto:
      'O jogo criou esses arquivos ao abrir. Os jogadores só recebem o que você trouxer para o pack.',
    verNoTeste: 'Ver no teste local',
    rodapePack: 'options.txt e o minimapa são preferências pessoais: ficam só neste computador.',
  },
  pessoal: {
    marca: 'Preferência pessoal: só neste computador',
    nomes: {
      opcoes: 'Opções do jogo',
      optifine: 'Opções do OptiFine',
      shaders: 'Opções dos shaders',
      minimapa: 'Minimapa',
      mapa: 'Mapa do mundo',
    },
    marcar: 'Marcar como pessoal',
    marcarTitulo: 'Marcar {{arquivo}} como pessoal?',
    marcarTexto:
      'O arquivo passa a ficar só neste computador: volta igual em todo teste e nunca vai para o pack.',
    marcarTextoPack:
      'Ele sai do pack: os jogadores deixam de receber este arquivo na próxima versão. A sua cópia fica guardada neste computador.',
    marcarConfirmar: 'Marcar como pessoal',
    salveAntes: 'Salve as alterações antes de marcar como pessoal.',
    marcadoToast: '{{arquivo}} agora fica só neste computador.',
    desmarcar: 'Deixar de ser pessoal…',
    desmarcarTitulo: '{{arquivo}} deixa de ser pessoal?',
    desmarcarTexto:
      'O arquivo continua no teste local, mas deixa de voltar igual em todo teste. Para os jogadores receberem, traga para o pack depois.',
    desmarcarTextoGuardado:
      'A cópia guardada vai para o teste local, e o arquivo deixa de voltar igual em todo teste. Para os jogadores receberem, traga para o pack depois.',
    desmarcarTextoPack: 'O arquivo volta a ser do pack: os jogadores o recebem na próxima versão.',
    desmarcarConfirmar: 'Deixar de ser pessoal',
    desmarcadoToast: '{{arquivo}} deixou de ser pessoal.',
  },
  tirar: {
    acao: 'Tirar do pack…',
    acaoPasta: 'Tirar a pasta do pack…',
    titulo: 'Tirar {{arquivo}} do pack?',
    tituloPasta_one: 'Tirar {{count}} arquivo de {{pasta}} do pack?',
    tituloPasta_other: 'Tirar {{count}} arquivos de {{pasta}} do pack?',
    texto_one:
      'Os jogadores deixam de receber este arquivo na próxima versão. Ele continua no seu teste local.',
    texto_other:
      'Os jogadores deixam de receber estes arquivos na próxima versão. Eles continuam no seu teste local.',
    difere: 'Onde o teste está diferente do pack, fica a versão do teste.',
    semTeste_one:
      'Este pack ainda não tem teste local para ficar com uma cópia: o arquivo será apagado do pack, e os jogadores deixam de receber na próxima versão.',
    semTeste_other:
      'Este pack ainda não tem teste local para ficar com uma cópia: os arquivos serão apagados do pack, e os jogadores deixam de receber na próxima versão.',
    volta_one: 'Dá para recuperar pelo Histórico: uma versão salva guarda o arquivo como está.',
    volta_other:
      'Dá para recuperar pelo Histórico: as versões salvas guardam os arquivos como estão.',
    naoVolta_one:
      'Nenhuma versão salva guarda o arquivo como está agora: não vai dar para recuperar.',
    naoVolta_other:
      'Nenhuma versão salva guarda os arquivos como estão agora: não vai dar para recuperar.',
    naoVoltaParte_one:
      '{{count}} deles não está em nenhuma versão salva como está agora e não vai dar para recuperar. Os outros voltam pelo Histórico.',
    naoVoltaParte_other:
      '{{count}} deles não estão em nenhuma versão salva como estão agora e não vai dar para recuperar. Os outros voltam pelo Histórico.',
    confirmar: 'Tirar do pack',
    confirmarApagar: 'Apagar do pack',
    salveAntes: 'Salve as alterações de {{arquivo}} antes de tirar do pack.',
    toast: '{{arquivo}} saiu do pack e continua no teste local.',
    toastVarios_one: '{{count}} arquivo saiu do pack e continua no teste local.',
    toastVarios_other: '{{count}} arquivos saíram do pack e continuam no teste local.',
    toastApagado_one: '{{count}} arquivo foi apagado do pack.',
    toastApagado_other: '{{count}} arquivos foram apagados do pack.',
  },
  trazer: {
    acaoPasta: 'Trazer a pasta para o pack…',
    acaoGrupo: 'Trazer todas para o pack…',
    tituloPasta_one: 'Trazer {{count}} arquivo de {{pasta}} para o pack?',
    tituloPasta_other: 'Trazer {{count}} arquivos de {{pasta}} para o pack?',
    tituloGrupo_one: 'Trazer {{count}} config só do teste para o pack?',
    tituloGrupo_other: 'Trazer {{count}} configs só do teste para o pack?',
    texto_one: 'Os jogadores passam a receber este arquivo na próxima versão.',
    texto_other: 'Os jogadores passam a receber estes arquivos na próxima versão.',
    deFora_one:
      '{{count}} fica só no teste: o pack não leva configs de mundo nem o que o .packwizignore exclui.',
    deFora_other:
      '{{count}} ficam só no teste: o pack não leva configs de mundo nem o que o .packwizignore exclui.',
    confirmar: 'Trazer para o pack',
    toast_one: '{{count}} arquivo foi para o pack.',
    toast_other: '{{count}} arquivos foram para o pack.',
  },
  migracao: {
    titulo_one: 'O {{arquivos}} agora fica só neste computador',
    titulo_other: 'Estes arquivos agora ficam só neste computador',
    texto:
      'Preferências como vídeo, som, teclas e minimapa são de cada jogador. O Warden guarda as suas aqui, devolve em todo teste e não manda mais para os jogadores. Este pack ainda leva',
    nada: 'Nada é apagado sem você escolher. A sua cópia fica guardada antes de sair do pack.',
    tirar: 'Tirar do pack e guardar aqui',
    manter: 'Manter no pack',
    depois: 'Agora não',
    feitoToast_one: '{{count}} arquivo saiu do pack e ficou guardado neste computador.',
    feitoToast_other: '{{count}} arquivos saíram do pack e ficaram guardados neste computador.',
  },
  faixa: {
    pessoal: 'Preferência pessoal.',
    pessoalTexto: 'Fica só neste computador, volta igual em todo teste e nunca vai para o pack.',
    pessoalNoPack:
      'Preferência pessoal que ainda está no pack. Tire do pack para os jogadores pararem de receber.',
    pack: 'Config do pack.',
    packTexto: 'Vai para os jogadores na próxima versão publicada.',
    packTesteDifere_one: 'O seu teste local tem {{count}} diferença.',
    packTesteDifere_other: 'O seu teste local tem {{count}} diferenças.',
    soTeste: 'Só no teste local.',
    soTesteTexto: 'O jogo criou este arquivo ao abrir. Os jogadores não recebem.',
    teste: 'Teste local.',
    testeDifere_one: '{{count}} chave está diferente do pack. Os jogadores recebem a do pack.',
    testeDifere_other: '{{count}} chaves estão diferentes do pack. Os jogadores recebem a do pack.',
    testeDifereLinhas_one:
      '{{count}} linha está diferente do pack. Os jogadores recebem a do pack.',
    testeDifereLinhas_other:
      '{{count}} linhas estão diferentes do pack. Os jogadores recebem a do pack.',
    testeIgual: 'Igual ao pack.',
    naoNoTeste: 'Ainda não está no teste local.',
    naoNoTesteTexto: 'O próximo teste copia este arquivo do pack.',
    trazerTudo_one: 'Trazer a diferença para o pack',
    trazerTudo_other: 'Trazer as {{count}} para o pack',
    trazerArquivo: 'Trazer para o pack',
    voltar: 'Voltar ao do pack',
    trazidoToast: '{{arquivo}} foi para o pack.',
    voltouToast: '{{arquivo}} voltou ao do pack no teste local.',
  },
  chave: {
    noPack: 'no pack',
    noTeste: 'no teste',
    trazer: 'Trazer para o pack',
    trazerDica: 'Grava {{valor}} no pack',
    trazerChave: 'Trazer {{chave}} para o pack',
    voltarChave: 'Voltar {{chave}} ao do pack',
    ausente: 'não existe',
  },
  detalhes: {
    botao: 'Detalhes',
    titulo: 'Detalhes',
    arquivo: 'Arquivo',
    formato: 'Formato',
    tamanho: 'Tamanho',
    alterado: 'Alterado',
    ondeEsta: 'Onde está',
    pack: 'Pack',
    packRecebe: 'Os jogadores recebem esta versão.',
    packNao: 'Não está. Os jogadores não recebem.',
    packNunca: 'Nunca vai. Os jogadores usam as próprias preferências.',
    teste: 'Teste local',
    testeIgual: 'Igual ao pack.',
    testeDifere_one: '{{count}} diferença do pack',
    testeDifere_other: '{{count}} diferenças do pack',
    testeCriado: 'Criado pelo jogo ao abrir.',
    testeAusente: 'Ainda não está no teste local.',
    computador: 'Este computador',
    computadorTexto: 'Guardado pelo Warden e copiado para a instância em todo teste.',
    diferencas: 'Diferenças com o pack',
    diferencasNoTeste: 'Diferente no teste local',
    linhasDiferentes_one: '{{count}} linha diferente entre o teste e o pack.',
    linhasDiferentes_other: '{{count}} linhas diferentes entre o teste e o pack.',
    acoes: 'Mais ações',
  },
  comparar: {
    area: 'Comparar o teste local com o pack',
    resumo_one: '{{count}} diferença entre o seu teste local e o pack.',
    resumo_other: '{{count}} diferenças entre o seu teste local e o pack.',
    resumoDica:
      'À direita, o que os jogadores recebem; a seta → traz o valor do teste para o pack.',
    resumoLinhas_one: '{{count}} linha diferente entre o teste local e o pack.',
    resumoLinhas_other: '{{count}} linhas diferentes entre o teste local e o pack.',
    igual: 'Igual ao pack.',
    igualTexto: 'Nada para trazer.',
    opcao: 'Opção',
    teste: 'Teste local',
    testeSub: 'só neste computador',
    pack: 'Pack',
    packSub: 'o que os jogadores recebem',
    soVale: 'Comparar só vale para configs que estão no pack e no teste. Mostrando o arquivo.',
  },
  arvore: {
    rotulo: 'Arquivos',
    naoSalvo: 'alterações não salvas',
    maisAcoes: 'Mais ações',
    maisAcoesDe: 'Mais ações para {{nome}}',
    binario: 'binário, sem edição',
    cortada: 'A lista passou do limite de {{max}} arquivos e foi cortada. Use a busca.',
    nenhumNoPack: 'Nenhum arquivo do pack com esses filtros.',
    difereDoPack_one: '{{count}} chave diferente do pack',
    difereDoPack_other: '{{count}} chaves diferentes do pack',
    testeDifere_one: 'O teste local tem {{count}} diferença',
    testeDifere_other: 'O teste local tem {{count}} diferenças',
  },
  vazio: {
    titulo: 'Este pack ainda não tem configs',
    texto:
      'Os mods criam os arquivos de config na primeira vez que o jogo abre. Teste o pack uma vez e eles aparecem aqui.',
    instanciaTitulo: 'Ainda não existe uma instância de teste',
    instanciaTexto:
      'A instância é criada no primeiro teste do pack. Depois dele, as configs do teste aparecem aqui.',
    semArquivoTitulo: 'Escolha um arquivo',
    semArquivoTexto: 'Selecione um arquivo na lista para ver e editar o conteúdo.',
    pessoalTitulo: '{{arquivo}} não está no pack',
    pessoalTexto:
      'É uma preferência pessoal: fica só neste computador, e os jogadores não recebem. Para ver ou editar a sua, abra no teste local.',
    guardadaTitulo: '{{arquivo}} está guardado neste computador',
    guardadaTexto:
      'É uma preferência pessoal: os jogadores não recebem. O arquivo entra no teste local no próximo teste do pack; depois dele, dá para ver e editar aqui.',
    guardadaTextoPack:
      'É uma preferência pessoal: os jogadores não recebem. O Warden não mostra este arquivo aqui enquanto ele for pessoal.',
  },
  instancia: {
    etiqueta: 'Instância de teste',
  },
  pack: {
    etiqueta: 'Config do pack',
  },
  editor: {
    area: 'Editor',
    rotuloTexto: 'Conteúdo de {{arquivo}}',
    salvar: 'Salvar',
    salvando: 'Salvando…',
    buscar: 'Buscar e substituir',
    carregandoArquivo: 'Abrindo o arquivo…',
    erroArquivo: 'Não foi possível abrir {{arquivo}}.',
    naoSalvo_one: '{{count}} linha alterada, ainda não salva',
    naoSalvo_other: '{{count}} linhas alteradas, ainda não salvas',
    naoSalvoSemLinhas: 'Alterações não salvas neste arquivo',
    salvo: 'Sem alterações',
    rodape: '{{formato}} · UTF-8 · {{fimDeLinha}} · linha {{linha}}, coluna {{coluna}}',
    descartar: 'Desfazer as alterações',
    erroGravar: 'Não foi possível salvar {{arquivo}}.',
    salvoToast: '{{arquivo}} salvo.',
    semMudanca: '{{arquivo}} já estava igual; nada foi gravado.',
  },
  formato: {
    toml: 'TOML',
    json: 'JSON',
    yaml: 'YAML',
    properties: 'Propriedades',
    javascript: 'JavaScript',
    texto: 'Texto',
  },
  fimDeLinha: {
    lf: 'LF',
    crlf: 'CRLF',
    mixed: 'Fins de linha mistos',
  },
  somenteLeitura: {
    tooLarge:
      'Arquivo acima de 2 MB: abre só para leitura. Edite-o em outro programa e recarregue aqui.',
    tooLargeSemTexto:
      'Arquivo grande demais para mostrar aqui ({{tamanho}}). Abra-o em outro programa.',
    notUtf8:
      'Este arquivo não está em UTF-8. Ele abre só para leitura, e letras fora do padrão aparecem trocadas por �.',
    binary: 'Arquivo binário (como servers.dat): o Warden não mostra nem edita.',
  },
  avisos: {
    rotulo: 'Avisos sobre este arquivo',
    serverconfig:
      'Este tipo de config vale por mundo. Para valer em mundos novos, ele precisa estar em defaultconfigs/.',
    reescrita: 'O jogo pode reescrever este arquivo e apagar comentários que você adicionar.',
    neoforge:
      'Valores fora da faixa voltam ao padrão e chaves que o mod não conhece são apagadas quando o jogo abre.',
    options: 'Este arquivo substitui as preferências de quem já joga o pack.',
  },
  salvarDialogo: {
    titulo: 'Salvar {{arquivo}}?',
    sub: 'Só o que você mudou é gravado. O resto do arquivo fica igual, inclusive os comentários.',
    desligar: 'Dá para desligar esta confirmação em Configurações.',
    continuar: 'Continuar editando',
    confirmar: 'Salvar',
  },
  conflito: {
    titulo: 'Este arquivo foi alterado fora do Warden.',
    texto:
      'Outro programa mudou {{arquivo}} depois que você o abriu. Nada foi gravado. Escolha o que fazer antes de salvar.',
    textoSemEdicao:
      'Outro programa mudou {{arquivo}}, e o Warden não consegue mais gravar nele. Copie o que você escreveu antes de recarregar.',
    recarregar: 'Recarregar',
    ver: 'Ver diferenças',
    sobrescrever: 'Sobrescrever',
    verTitulo: 'Diferenças com o arquivo no disco',
    verSub:
      'Vermelho é o que está no disco agora; verde é o que você escreveu. Sobrescrever grava o seu texto.',
    voltar: 'Voltar',
    recarregarConfirmarTitulo: 'Recarregar {{arquivo}}?',
    recarregarConfirmarTexto: 'As suas alterações neste arquivo serão descartadas.',
    recarregarConfirmar: 'Recarregar e descartar',
    sobrescreverTitulo: 'Sobrescrever {{arquivo}}?',
    sobrescreverTexto:
      'O seu texto substitui o que mudou fora do Warden. O que esse outro programa gravou será perdido.',
    sobrescreverConfirmar: 'Sobrescrever o arquivo',
  },
  descartarDialogo: {
    titulo: 'Desfazer as alterações de {{arquivo}}?',
    texto: 'O arquivo volta ao texto que está salvo. O que você escreveu desde então se perde.',
    confirmar: 'Desfazer as alterações',
  },
  releitura: {
    arquivo:
      'Não foi possível reler este arquivo no disco. O que você digitou continua aqui, sem salvar.',
    lista:
      'Não foi possível reler a lista de configs. O que você digitou continua aqui, sem salvar.',
  },
  sair: {
    titulo: 'Sair sem salvar?',
    texto: '{{arquivo}} tem alterações que ainda não foram salvas.',
    salvar: 'Salvar e continuar',
    salvarFechar: 'Salvar e fechar',
    descartar: 'Descartar alterações',
    ficar: 'Continuar editando',
    valorRecusado: 'Corrija o valor de “{{campo}}” antes de salvar.',
  },
} as const;

// Registro do namespace (veja ../catalogo.ts).
declare module '../catalogo' {
  interface Catalogo {
    configs: typeof configs;
  }
}
