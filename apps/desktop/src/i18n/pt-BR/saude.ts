/**
 * Textos da saúde do pack: o topo da seção Problemas e a coluna Saúde de Meus packs (SPEC T14 e
 * T02; ROADMAP D-08; protótipo `problemas`, `healthPanel`, e `packs`, `packTableHead`). Termos do
 * glossário (QUALITY §8.2): "saúde do pack" com as faixas Ótimo, Bom, Atenção e Crítico (nunca
 * "score" ou "pontuação"), "alteram o mesmo ponto do jogo", "teste", "travou".
 */
export const saude = {
  titulo: 'Saúde do pack',
  rotulo: 'Saúde do pack: {{nota}} de 100, {{faixa}}',
  rotuloSemDados: 'Saúde do pack: sem dados',
  semNota: '—',
  de100: '/100',
  faixa: {
    great: 'Ótimo',
    good: 'Bom',
    attention: 'Atenção',
    critical: 'Crítico',
    semDados: 'Sem dados',
  },
  aviso: 'Resumo dos problemas conhecidos. Não garante que o pack funciona.',
  semDados: 'A saúde aparece depois da primeira verificação do pack.',
  calculando: 'Calculando a saúde do pack…',
  erro: 'Não foi possível calcular a saúde do pack.',
  tirouPontos: 'O que tirou pontos',
  nadaTirou: 'Nada tirou pontos.',
  comoCalcula: 'Como a nota é calculada',
  /** Selo da barra do painel: quando a verificação rodou. */
  verificado: 'Verificado {{quando}}',
  naoVerificado: 'Ainda não verificado',
  pontos: '−{{pontos}}',
  pontosRotulo_one: 'menos {{count}} ponto',
  pontosRotulo_other: 'menos {{count}} pontos',
  limite: '(o limite desta categoria)',
  ignorado: '(ignorado por você)',
  /** O grupo recolhido do que foi ignorado, embaixo de "O que tirou pontos". */
  ignorados: 'Ignorados por você ({{count}})',
  ignoradosTitulo: 'Ignorados por você',
  /** O botão de uma lista longa; `mostrarRotulo` diz ao leitor de tela de que lista ele é. */
  mostrarMais: 'Mostrar mais {{n}}',
  mostrarMenos: 'Mostrar menos',
  mostrarRotulo: '{{acao}}: {{lista}}',
  ignorar: {
    botao: 'Ignorar',
    dica: 'Deixa de tirar pontos neste pack. Dá para voltar atrás em “Ignorados por você”.',
    rotulo: 'Ignorar neste pack: {{motivo}}',
    voltar: 'Voltar a contar',
    voltarRotulo: 'Voltar a contar: {{motivo}}',
    /** Avisos rápidos: o título e, embaixo, o que aconteceu com a nota. */
    ignorado: 'Este aviso fica ignorado neste pack.',
    voltou: 'O aviso voltou a valer neste pack.',
    foi: 'A saúde foi de {{antes}} para {{depois}}.',
    continua: 'A saúde continua em {{nota}}.',
    continuaNoLimite: 'A saúde continua em {{nota}}: “{{categoria}}” ainda está no limite.',
    desfazer: 'Desfazer',
    desfazerOnde: 'Use Voltar a contar em “Ignorados por você”, na Saúde do pack.',
  },
  faixas:
    'Faixas: {{otimo}} a 100 Ótimo, {{bom}} a {{bomAte}} Bom, {{atencao}} a {{atencaoAte}} Atenção, abaixo de {{atencao}} Crítico. Avisos que você mandar ignorar não tiram pontos. Por aqui dá para ignorar avisos sobre os mods; erros se ignoram só na lista de problemas, e o resultado dos testes não dá para ignorar.',
  /** O nome da categoria seguido do resumo dela. */
  comResumo: '{{categoria}}:',
  categoria: {
    problems: 'Problemas encontrados',
    lastTest: 'Último teste',
    crashes: 'Travamentos recentes',
    mixins: 'Mods que alteram o mesmo ponto do jogo',
    maintenance: 'Manutenção',
    download: 'Download pelos jogadores',
    performance: 'Desempenho',
  },
  /** Junta duas partes do resumo ("2 erros e 1 aviso"). */
  e: '{{a}} e {{b}}',
  erros_one: '{{count}} erro',
  erros_other: '{{count}} erros',
  avisos_one: '{{count}} aviso',
  avisos_other: '{{count}} avisos',
  riscoAlto: '{{count}} com risco alto',
  riscoMedio: '{{count}} com risco médio',
  ultimoTeste: {
    crashed: 'o último teste travou.',
    neverTested: 'o pack ainda não foi testado.',
    changedSince: 'o pack mudou depois do último teste.',
  },
  verTeste: 'Ver o teste',
  causas_one: '{{count}} causa nas últimas {{sessoes}} vezes que você testou.',
  causas_other: '{{count}} causas diferentes nas últimas {{sessoes}} vezes que você testou.',
  /** Travamento cuja linha não está mais na lista de Travamentos. */
  travamento: 'Um travamento',
  /** Achado que não está mais no relatório. */
  achado: 'Um problema do pré-teste',
  arquivado: '“{{nome}}” foi arquivado pelo autor',
  alfaOuBeta: '“{{nome}}” está numa versão alfa ou beta',
  semVersaoNova: '“{{nome}}” está sem versão nova há {{meses}} meses',
  download_one: '{{count}} mod da CurseForge precisa ser baixado à mão.',
  download_other: '{{count}} mods da CurseForge precisam ser baixados à mão.',
  nomeEntreAspas: '“{{nome}}”',
  baixarAMao: '“{{nome}}” precisa ser baixado à mão',
  lento:
    'o último teste levou {{agora}} para carregar, {{mais}}% a mais que o último teste bom ({{antes}}).',
  memoriaAbaixo:
    'a memória do último teste ({{memoria}}) ficou abaixo da sugestão para a quantidade de mods ({{sugestao}}).',
  coluna: 'Saúde',
  colunaDica: 'Resumo dos problemas conhecidos, de 0 a 100. Não garante que o pack funciona.',
} as const;

// Registro do namespace (veja ../catalogo.ts).
declare module '../catalogo' {
  interface Catalogo {
    saude: typeof saude;
  }
}
