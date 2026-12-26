/**
 * Editor de scripts KubeJS e CraftTweaker (SPEC T26; protótipo `scripts`; C-07): a barra do
 * editor com a versão, os trechos prontos, "Recarregar no jogo" e "Abrir no VS Code", o painel
 * "Erros dos scripts", o autocompletar de IDs e o "Recarregar scripts" da tela do teste.
 */
export const scripts = {
  barra: {
    versao: 'Ferramenta de scripts do pack',
    trechos: 'Trechos prontos',
    trechosDica: 'Modelos dos eventos mais usados desta versão',
    recarregar: 'Recarregar no jogo',
    recarregando: 'Recarregando…',
    salvarERecarregar: 'Salvar e recarregar',
    vscode: 'Abrir no VS Code',
    vscodeSemInstancia: 'Teste o pack uma vez para criar a instância de teste.',
    semJogo: 'Abra o jogo pelo Testar para recarregar os scripts sem reiniciar.',
    instanciaForaDoServidor:
      'O servidor aberto usa os scripts do pack. Para recarregar, edite este script em "Do pack".',
  },
  trechos: {
    'receita-com-forma': 'Receita com forma',
    'receita-sem-forma': 'Receita sem forma',
    'remover-receita': 'Remover receita',
    'tag-de-item': 'Tag de item',
    'item-novo': 'Item novo',
    'dica-de-item': 'Dica de item',
    fornalha: 'Receita de fornalha',
  },
  comando: {
    titulo: 'No {{ferramenta}}, recarregar precisa de um comando no jogo.',
    texto:
      'Cole no chat do jogo e aperte Enter. Com o servidor local aberto, o Warden envia sozinho.',
    copiar: 'Copiar {{comando}}',
    copiado: 'Comando copiado',
    fechar: 'Fechar o aviso',
  },
  reiniciar: {
    titulo: 'O CraftTweaker do Minecraft 1.12.2 não recarrega scripts com o jogo aberto.',
    texto: 'Feche o jogo e teste de novo para ver a mudança.',
  },
  recarregado: {
    jogo: 'Scripts recarregados no jogo',
    servidor: 'Scripts recarregados no servidor',
    servidorTexto: 'O Warden enviou {{comando}}.',
  },
  jogoAberto: {
    titulo: 'O jogo está aberto com a instância de teste.',
    texto:
      'Salvar grava no pack e copia o script para a instância de teste; depois é só recarregar no jogo. Uma mudança feita direto na instância não é apagada sem perguntar.',
    tituloServidor: 'O teste deste pack está aberto com o servidor local.',
    textoServidor:
      'Salvar grava no pack e copia o script para o teste aberto; depois é só recarregar. Uma mudança feita direto na instância não é apagada sem perguntar.',
    acao: 'Editar na instância de teste',
  },
  soServidor: {
    titulo: 'O teste deste pack está aberto só com o servidor local.',
    texto:
      'Salvar grava no pack e copia o script para a pasta do servidor; depois é só recarregar.',
    textoCliente:
      'O servidor não carrega scripts de cliente. Salvar grava só no pack; para ver a mudança, teste com o jogo.',
    tituloInstancia: 'O servidor aberto usa os scripts do pack, não os do teste local.',
    textoInstancia:
      'Salvar aqui não muda o servidor. Para ver a mudança neste teste, edite o script em "Do pack".',
  },
  copia: {
    titulo: 'Salvo no pack e copiado para a instância de teste.',
    texto: 'Recarregue para o jogo aberto usar o script novo.',
    tituloServidor: 'Salvo no pack e copiado para o teste aberto.',
    textoServidor: 'Recarregue para o teste usar o script novo.',
    textoReiniciar:
      'O CraftTweaker do Minecraft 1.12.2 não recarrega: feche o jogo e teste de novo para ver a mudança.',
  },
  conflito: {
    titulo: 'O script na instância de teste foi mudado direto nela.',
    texto:
      'O Warden salvou no pack e não mexeu na instância. Substitua para o jogo aberto usar o texto do pack, ou abra o da instância para comparar.',
    substituir: 'Substituir na instância',
    substituirERecarregar: 'Substituir na instância e recarregar',
    abrir: 'Abrir o da instância',
  },
  erros: {
    titulo: 'Erros dos scripts',
    local: '{{arquivo}}, linha {{linha}}',
    localColuna: '{{arquivo}}, linha {{linha}}, coluna {{coluna}}',
    aviso: 'Aviso',
    vazio: 'Nenhum erro no último teste.',
    semLogs: 'Ainda não há logs dos scripts. Teste o pack para ver os erros aqui.',
    meta: 'do último teste, {{quando}} · lido de {{arquivos}}',
    aoVivo: 'ao vivo, do jogo aberto',
    hoje: 'hoje às {{hora}}',
    ontem: 'ontem às {{hora}}',
    outroDia: 'em {{data}} às {{hora}}',
    carregando: 'Lendo os logs…',
    erro: 'Não foi possível ler os erros dos scripts.',
  },
  ids: {
    item: 'item',
    block: 'bloco',
    itemTag: 'tag de item',
    blockTag: 'tag de bloco',
    fluidTag: 'tag de fluido',
    recipe: 'receita',
    jogoAberto: 'do jogo aberto',
  },
  teste: {
    recarregar: 'Recarregar scripts',
    dica: 'Recarrega os scripts do {{ferramenta}} sem fechar o jogo',
    altCopiar: 'O mesmo comando aparece ao recarregar pelo editor de scripts, em Configs.',
  },
} as const;

// Registro do namespace (veja ../catalogo.ts).
declare module '../catalogo' {
  interface Catalogo {
    scripts: typeof scripts;
  }
}
