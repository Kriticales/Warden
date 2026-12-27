/** O gráfico por versão salva (SPEC T33; design system `versionChart`). */
import { render } from '@testing-library/react';
import { describe, expect, it } from 'vitest';

import { makePoint } from './perf.fixtures';
import { VersionChart } from './VersionChart';

describe('VersionChart', () => {
  it('a contagem segue o português: "0 testes", "1 teste", "2 testes"', () => {
    const { container } = render(
      <VersionChart
        points={[
          makePoint('1.0.0', null, 0),
          makePoint('1.1.0', 91_000, 1),
          makePoint('1.2.0', 98_000, 2, 91_000),
        ]}
        metric="loadTime"
      />,
    );
    const counts = [...container.querySelectorAll('.vcol__n')].map((item) => item.textContent);
    expect(counts).toEqual(['0 testes', '1 teste', '2 testes']);
  });
});
