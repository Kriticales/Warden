/** Manutenção dos mods (SPEC T29; protótipo aprovado "manutencao"). */
export const manutencao = {
  titulo: 'Manutenção dos mods',
  descricao:
    'Mods removidos, arquivados ou que pararam de ser atualizados no Modrinth e na CurseForge.',
  voltar: 'Problemas',
  apoio:
    'Um mod sem atualização não está necessariamente quebrado. Muitos mods antigos continuam funcionando.',
  /** Opção do seletor "Mostrar" da lista de Mods. */
  filtro: 'Sem manutenção ({{count}})',
  fontes: {
    modrinth: 'Modrinth',
    curseforge: 'CurseForge',
    oModrinth: 'o Modrinth',
    aCurseforge: 'a CurseForge',
    e: ' e ',
  },
  quando: {
    hoje: 'hoje, às {{hora}}',
    ontem: 'ontem, às {{hora}}',
    outro: 'em {{data}}, às {{hora}}',
  },
  meta: {
    aoAbrir: 'Verificado ao abrir o pack, {{quando}} · {{fontes}}',
    manual: 'Verificado {{quando}} · {{fontes}}',
    fonte: '{{fonte}}: verificado {{quando}}',
    fonteNaoVerificada: '{{fonte}}: não verificado agora',
    semChave: 'CurseForge: sem chave',
    verificando: 'Verificando agora · {{fontes}}',
  },
  verificar: 'Verificar agora',
  verificando: 'Verificando…',
  carregando: {
    titulo_one: 'Consultando {{fontes}} sobre {{count}} mod',
    titulo_other: 'Consultando {{fontes}} sobre {{count}} mods',
    texto: 'Poucas consultas, em lotes. Os arquivos não saem do computador.',
  },
  vazio: {
    titulo: 'Nenhum mod com problema de manutenção.',
    texto_one: 'O mod continua na plataforma e foi atualizado nos últimos 18 meses.',
    texto_other:
      'Os {{count}} mods continuam nas plataformas e foram atualizados nos últimos 18 meses.',
  },
  grupo: {
    fileRemoved: 'Arquivo removido',
    projectRemoved: 'Removido da plataforma',
    archived: 'Arquivado pelo autor',
    stale: 'Sem atualização há mais de 18 meses',
    noLatestMinecraft: 'Sem versão para o Minecraft mais novo',
    naoVerificadoAgora: 'Não verificado agora',
    naoVerificado: 'Não verificado',
  },
  sobreGrupo: {
    erro: 'erro: impede publicar',
    aviso: 'aviso',
    informacao: 'informação',
    informacaoAntiga: 'informação · resultado do Modrinth de {{quando}}',
    semPontos: 'informação, não tira pontos',
    modsCurseforge: 'mods da CurseForge',
    modsModrinth: 'mods do Modrinth',
  },
  marca: {
    fileRemovedModrinth: 'Arquivo removido do Modrinth',
    fileRemovedCurseforge: 'Arquivo removido da CurseForge',
    fileRemovedCurto: 'Arquivo removido',
    projectRemovedModrinth: 'Removido do Modrinth',
    projectRemovedCurseforge: 'Removido da CurseForge',
    projectRemovedCurto: 'Removido',
    archived: 'Arquivado pelo autor',
    archivedCurto: 'Arquivado',
    abandoned: 'Marcado como abandonado',
    stale: 'Sem atualização há {{tempo}}',
    staleCurto: 'Sem atualização',
    noLatestMinecraft: 'Vai até o {{versao}}',
  },
  tempo: {
    ano_one: '{{count}} ano',
    ano_other: '{{count}} anos',
    mes_one: '{{count}} mês',
    mes_other: '{{count}} meses',
    e: ' e ',
  },
  linha: {
    ultimoArquivo: 'Último arquivo: {{data}}',
    ultimaAtualizacao: 'Última atualização do projeto: {{data}}',
    ultimoDoProjeto: 'Último arquivo do projeto: {{versao}}, de {{data}}',
    semConexaoModrinth: 'Sem conexão com o Modrinth',
    semConexaoCurseforge: 'Sem conexão com a CurseForge',
    faltaChave: 'Falta a chave da CurseForge',
  },
  nota: {
    semBaixar: 'Os jogadores não vão conseguir baixar este mod.',
    saiuVersaoModrinth: 'O arquivo da versão {{versao}} saiu do Modrinth.',
    saiuVersaoCurseforge: 'O arquivo da versão {{versao}} saiu da CurseForge.',
    saiuArquivoModrinth: 'O arquivo {{arquivo}} saiu do Modrinth.',
    saiuArquivoCurseforge: 'O arquivo {{arquivo}} saiu da CurseForge.',
    projetoComVersaoNova: 'O projeto continua no ar, com uma versão mais nova.',
    projeto: 'O projeto continua no ar.',
    archived:
      'O autor parou de publicar versões novas. O arquivo do pack continua disponível para baixar.',
  },
  comoSabemos: 'Como sabemos',
  consultado: 'Consultado {{quando}}.',
  evidencia: {
    arquivoAusenteModrinth:
      'O Modrinth não devolveu o arquivo {{arquivo}} no lote de arquivos pedido {{quando}}.',
    arquivoAusenteCurseforge:
      'A CurseForge não devolveu o arquivo {{arquivo}} no lote de arquivos pedido {{quando}}.',
    arquivoIndisponivel: 'A CurseForge informa o arquivo {{arquivo}} como indisponível.',
    projetoAusenteModrinth:
      'O Modrinth não devolveu o projeto {{nome}} no lote de projetos pedido {{quando}}.',
    projetoAusenteCurseforge:
      'A CurseForge não devolveu o projeto {{nome}} no lote de projetos pedido {{quando}}.',
    projetoApagado: 'A CurseForge informa o projeto {{nome}} como apagado.',
    projetoIndisponivel: 'A CurseForge informa o projeto {{nome}} como indisponível.',
    arquivadoModrinth: 'O Modrinth informa o projeto {{nome}} como arquivado.',
    inativo: 'A CurseForge informa o projeto {{nome}} como inativo.',
    abandonado: 'A CurseForge informa o projeto {{nome}} como abandonado.',
    paradoModrinth: 'O Modrinth informa que a última atualização do projeto foi em {{data}}.',
    paradoCurseforge: 'A CurseForge informa que o arquivo mais recente do projeto é de {{data}}.',
  },
  verMods_one: 'Ver o mod',
  verMods_other: 'Ver os {{count}} mods',
  semVersaoTexto:
    'A versão mais nova do Minecraft é a {{versao}}. Estes mods ainda não têm versão para ela. Serve para planejar uma mudança de versão do pack; para o pack de agora, nada muda.',
  locais_one:
    'O arquivo do computador ou de link não entra aqui: manutenção não se aplica a ele. A lista do Warden de mods obsoletos continua valendo em Problemas.',
  locais_other:
    'Os {{count}} arquivos do computador ou de links não entram aqui: manutenção não se aplica a eles. A lista do Warden de mods obsoletos continua valendo em Problemas.',
  remover: 'Remover do pack',
  semInternet: {
    titulo: 'Sem internet.',
    tituloComData: 'Sem internet. Mostrando o resultado do Modrinth de {{quando}}.',
    curseforge_one:
      'Os resultados da CurseForge não podem ser guardados de uma vez para outra, então o mod da CurseForge fica sem verificação agora.',
    curseforge_other:
      'Os resultados da CurseForge não podem ser guardados de uma vez para outra, então os {{count}} mods da CurseForge ficam sem verificação agora.',
    tentar: 'Tentar de novo',
  },
  semChave: {
    titulo_one: 'Sem a chave da CurseForge, o mod da CurseForge não foi verificado.',
    titulo_other:
      'Sem a chave da CurseForge, os {{count}} mods da CurseForge não foram verificados.',
    modrinth: 'Os mods do Modrinth foram verificados normalmente.',
    abrir: 'Abrir Configurações',
  },
} as const;

// Registro do namespace (veja ../catalogo.ts).
declare module '../catalogo' {
  interface Catalogo {
    manutencao: typeof manutencao;
  }
}
