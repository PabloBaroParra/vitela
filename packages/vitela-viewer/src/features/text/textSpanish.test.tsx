// The text toolbar (search, copy, markup) and the search summary in Spanish.

import type { ReactNode } from 'react';
import { cleanup, render } from '@testing-library/react';
import { afterEach, describe, expect, it, vi } from 'vitest';
import { viewerCatalogs } from '../../i18n/catalog';
import { LocaleProvider } from '../../i18n/LocaleContext';
import { createTranslator } from '../../i18n/translate';
import { summary, type SearchState } from '../search/searchState';
import { TextToolbar } from './TextToolbar';

afterEach(cleanup);

const spanish = ({ children }: { children: ReactNode }) => <LocaleProvider locale="es">{children}</LocaleProvider>;
const es = createTranslator(viewerCatalogs, 'es');

const NO_MATCHES: SearchState = { kind: 'found', query: 'x', hits: [], current: 0 };

describe('the text toolbar in Spanish', () => {
  it('names search, copy and markup, and says why they are off', () => {
    const { getByRole, getByText } = render(
      <TextToolbar
        allowed={false}
        search={NO_MATCHES}
        onSubmit={vi.fn()}
        onNext={vi.fn()}
        onPrevious={vi.fn()}
        onClear={vi.fn()}
        canCopy
        onCopy={vi.fn()}
        copyStatus="failed"
        markup={{ allowed: false, canMark: true, onMark: vi.fn() }}
      />,
      { wrapper: spanish },
    );
    expect(getByRole('toolbar', { name: 'Texto' })).toBeTruthy();
    expect(getByRole('searchbox', { name: 'Buscar en el documento' })).toBeTruthy();
    for (const name of ['Coincidencia anterior', 'Coincidencia siguiente', 'Copiar', 'Resaltar', 'Subrayar', 'Tachar']) {
      expect(getByRole('button', { name })).toBeTruthy();
    }
    expect(getByText('Sin coincidencias')).toBeTruthy();
    expect(getByText('No se pudo copiar al portapapeles')).toBeTruthy();
    expect(
      getByText('Este PDF no permite copiar su texto, así que la búsqueda y la selección de texto están desactivadas.'),
    ).toBeTruthy();
    expect(getByText('Este PDF no permite anotaciones, así que Resaltar, Subrayar y Tachar están desactivados.')).toBeTruthy();
  });

  it('sums a search up', () => {
    expect(summary({ kind: 'searching', query: 'x' }, es)).toBe('Buscando…');
    expect(summary({ kind: 'failed', query: 'x', message: 'boom' }, es)).toBe('No se pudo buscar: boom');
  });
});
