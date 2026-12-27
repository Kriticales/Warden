/**
 * Desempenho entre versões (SPEC T33; protótipo `desempenho`, o bloco em `historico` e o aviso
 * em `teste-fechou~pesada`): a página, o bloco do Histórico e o aviso no resultado do teste. As
 * frases de memória e de tempo por tick são as de `desempenho` (o mesmo aviso da seção
 * Problemas).
 */
export const desempenhoVersoes = {
  titulo: 'Desempenho entre versões',
  sub: 'Quanto cada versão salva demora para abrir e quanta memória usa, com os seus testes normais neste computador.',
  historico: 'Histórico',
  ver: 'Ver desempenho entre versões',
  privacidade:
    'Os números vêm só dos seus testes neste computador. Nada disso sai do seu computador.',
  carregando: 'Carregando os testes das versões salvas…',
  vazio: 'Ainda não há testes comparáveis',
  vazioTexto: 'Cada teste normal deste pack entra aqui.',
  testar: 'Testar',
  testarPerfil: 'Testar com perfil de desempenho',
  opcoes: 'Opções do gráfico',
  mostrar: 'Mostrar',
  perfil: 'Perfil do teste',
  ajustes: '{{nome}} ({{resumo}})',
  semPerfil: 'Nenhum teste com o perfil {{perfil}} neste computador.',
  semPerfilTexto:
    'Só entram testes com o mesmo perfil, porque a memória e os ajustes mudam o resultado. Escolha o perfil {{perfil}} no menu ▾ do Testar e teste o pack.',
  voltar: 'Voltar para o perfil {{perfil}}',
  medida: { loadTime: 'Tempo para abrir', memory: 'Memória máxima', tick: 'Tempo por tick' },
  legenda: 'Mediana dos testes comparáveis de cada versão salva. As barras começam do zero.',
  legendaTick:
    'Mediana dos testes em que você salvou um perfil do spark. As barras começam do zero.',
  tabela: '{{medida}} por versão salva: mediana dos testes neste computador',
  versao: 'Versão',
  salva: 'Salva em',
  mediana: 'Mediana',
  testes: 'Testes',
  diferenca: 'Diferença para a anterior',
  primeira: 'primeira com testes',
  semTestes: 'sem testes comparáveis',
  // Em português o i18next usa o singular para zero; o design system diz "0 testes".
  quantidade_zero: '{{count}} testes',
  quantidade_one: '{{count}} teste',
  quantidade_other: '{{count}} testes',
  dica: '{{versao}}: mediana {{valor}}, {{testes}}',
  dicaDiferenca: '{{versao}}: mediana {{valor}}, {{testes}}, {{diferenca}} em relação à anterior',
  dicaSem: '{{versao}}: sem testes comparáveis',
  pesada: 'Mais pesada',
  marca: 'mais pesada',
  tituloPesada: 'A versão {{versao}} está mais pesada',
  resultado: 'Esta versão está mais pesada',
  agora: 'Agora (não salvo)',
  resumo: '{{versao}} abre em {{tempo}}',
  lenta: '{{versao}} abre em {{tempo}}, {{percentual}}% mais lenta que a {{anterior}}',
  aviso: 'Abre em {{tempo}}, {{percentual}}% mais lenta que a {{anterior}} ({{antes}}).',
  avisoMesmoNumero:
    'Abre em {{tempo}}, {{percentual}}% mais lenta que a {{anterior}} ({{antes}}), comparando {{count}} testes de cada versão com o perfil {{perfil}} neste computador.',
  agoraTexto:
    'Testes de alterações não salvas não viram uma barra: entram no gráfico quando você salvar a versão.',
  uma: 'Salve outra versão e teste para comparar.',
  umaTexto: 'Por enquanto só a {{versao}} tem testes comparáveis neste computador.',
  umaAgora:
    'Agora (não salvo) tem 1 teste: poucos testes para comparar. Teste de novo para confirmar.',
  poucos: 'Poucos testes para comparar. Teste de novo para confirmar.',
  fora: {
    nenhum: 'Nenhum teste ficou de fora.',
    total_one: '{{count}} teste ficou de fora · Ver por quê',
    total_other: '{{count}} testes ficaram de fora · Ver por quê',
    perfil_one: 'com o perfil {{nome}}',
    perfil_other: 'com o perfil {{nome}}',
    semNome_one: 'com outro perfil',
    semNome_other: 'com outro perfil',
    perfilDica: 'outro perfil: a memória e os ajustes mudam o resultado',
    primeira_one: 'foi a primeira abertura depois de recriar a instância de teste',
    primeira_other: 'foram a primeira abertura depois de recriar a instância de teste',
    primeiraDica: 'a primeira abertura é sempre mais lenta',
    travou_one: 'travou antes de carregar',
    travou_other: 'travaram antes de carregar',
    fechou_one: 'fechou antes de carregar',
    fechou_other: 'fecharam antes de carregar',
    desempenho_one: 'com perfil de desempenho',
    desempenho_other: 'com perfil de desempenho',
    desempenhoDica: 'o registro detalhado deixa o carregamento mais lento',
    computador_one: 'em outro computador',
    computador_other: 'em outro computador',
    modo_one: 'como servidor ou como o jogador recebe',
    modo_other: 'como servidor ou como o jogador recebe',
    naoSalvo_one: 'com alterações não salvas',
    naoSalvo_other: 'com alterações não salvas',
  },
};

declare module '../catalogo' {
  interface Catalogo {
    desempenhoVersoes: typeof desempenhoVersoes;
  }
}
