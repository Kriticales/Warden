import { screen } from '@testing-library/react';
import { describe, expect, it } from 'vitest';

import { renderApp } from '../../../test/render';
import { mockSettingsBackend } from '../testing';

describe('cabeçalho das páginas de Configurações', () => {
  it('o resumo, que a janela estreita corta, fica inteiro na dica', async () => {
    mockSettingsBackend();
    renderApp('/configuracoes/chaves');
    const sub = 'Chave é a senha que cada serviço dá para o Warden usar a sua conta.';
    const line = await screen.findByText(sub, {}, { timeout: 5000 });
    expect(line.title).toBe(sub);
  });
});
