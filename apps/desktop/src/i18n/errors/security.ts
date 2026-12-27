import type { SecurityErrorCode } from '../../lib/ipc/bindings';

/**
 * Frases dos erros do domínio `security` (QUALITY §3): a leitura dos jars à procura de sinais de
 * programas maliciosos. As de arquivo são as mesmas de `jarmeta.ts`. Falha de disco usa o código
 * comum `IO` (core.ts). Dona: W-01.
 */
export const security: Record<SecurityErrorCode, string> = {
  INTERNAL:
    'Algo deu errado ao verificar a segurança dos mods. Tente de novo; se continuar, copie os detalhes técnicos e registre o problema.',
  INVALID_ARCHIVE:
    'O arquivo do mod está corrompido ou não é um .jar de verdade, e não pôde ser lido. Baixe o mod de novo ou remova-o do pack.',
  LIMIT_EXCEEDED:
    'O arquivo do mod é grande demais para ser lido com segurança ({{actual}}, acima do limite de {{limit}}). Confira se é mesmo um mod; se for, baixe-o de novo da página oficial.',
};
