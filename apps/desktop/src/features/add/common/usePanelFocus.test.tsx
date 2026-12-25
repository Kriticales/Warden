/**
 * O foco dos painéis da coluna da direita no modo estrito (o do app em desenvolvimento), em que
 * os efeitos rodam duas vezes: quem abriu não pode virar o próprio título. O resto do contrato
 * está nos testes das telas (`discover/discover.test.tsx` e `modpacks/modpacks.test.tsx`).
 */
import { render, screen } from '@testing-library/react';
import userEvent from '@testing-library/user-event';
import { StrictMode, useState } from 'react';
import { expect, it } from 'vitest';

import { usePanelFocus } from './usePanelFocus';

function Panel({ onClose }: { onClose: () => void }) {
  const { heading, restore } = usePanelFocus(true);
  return (
    <>
      <h2 ref={heading} tabIndex={-1}>
        Detalhe
      </h2>
      <button
        type="button"
        onClick={() => {
          onClose();
          restore();
        }}
      >
        Fechar
      </button>
    </>
  );
}

function Page() {
  const [open, setOpen] = useState(false);
  return (
    <>
      <button
        type="button"
        onClick={() => {
          setOpen(true);
        }}
      >
        Abrir
      </button>
      {open ? (
        <Panel
          onClose={() => {
            setOpen(false);
          }}
        />
      ) : null}
    </>
  );
}

it('no modo estrito, fechar devolve o foco a quem abriu', async () => {
  render(
    <StrictMode>
      <Page />
    </StrictMode>,
  );
  await userEvent.click(screen.getByRole('button', { name: 'Abrir' }));
  expect(document.activeElement).toBe(screen.getByRole('heading', { name: 'Detalhe' }));
  await userEvent.click(screen.getByRole('button', { name: 'Fechar' }));
  expect(document.activeElement).toBe(screen.getByRole('button', { name: 'Abrir' }));
});
