// The "Edit content" mode in Spanish: its status row, the toolbars over a
// selected item, and the status line the mode and its containers say.

import { act, cleanup, render, renderHook, screen, waitFor } from '@testing-library/react';
import type { ReactNode } from 'react';
import { afterEach, describe, expect, it } from 'vitest';
import type { ContentImage, ContentPath, ContentRun, Edit, PageContent } from '@vitela/core';
import { fakeEngine } from '../../test/fakeEngine';
import { viewerCatalogs } from '../../i18n/catalog';
import { LocaleProvider } from '../../i18n/LocaleContext';
import { createTranslator } from '../../i18n/translate';
import type { Session } from '../annotations/useAnnotationEdits';
import { describeItem } from './contentModel';
import { ContentStatus } from './ContentStatus';
import { ImageOverlay } from './ImageOverlay';
import { PathOverlay } from './PathOverlay';
import { describeGroup } from './selection';
import { TextRunToolbar } from './TextRunToolbar';
import { useContentMode } from './useContentMode';
import type { ContentMode } from './useContentMode';
import { useTextInsertion } from './useTextInsertion';

afterEach(cleanup);

const es = createTranslator(viewerCatalogs, 'es');
const spanish = ({ children }: { children: ReactNode }) => <LocaleProvider locale="es">{children}</LocaleProvider>;

const run: ContentRun = {
  kind: 'run',
  id: 1,
  pageIndex: 0,
  rect: { left: 50, top: 100, width: 40, height: 12 },
  fontName: 'F1',
  fontKind: 'standard14',
  text: ' Hola ',
  editable: true,
  pending: false,
};
const image = { kind: 'image', id: 0, pageIndex: 0, rect: { left: 50, top: 50, width: 300, height: 300 }, inline: false, pending: false } as unknown as ContentImage;
const shape: ContentPath = { kind: 'path', id: 2, pageIndex: 0, rect: { left: 300, top: 442, width: 100, height: 50 }, paint: 'fill', pending: false };

describe('the content mode in Spanish', () => {
  it('labels the status row', () => {
    const clipboard = { canCopy: true, canPaste: true, onCopy: () => {}, onCut: () => {}, onPaste: () => {} };
    render(<ContentStatus status="Listo" onDone={() => {}} onInsertText={() => {}} onInsertImage={() => {}} clipboard={clipboard} onDuplicate={() => {}} />, { wrapper: spanish });
    expect(screen.getByRole('group', { name: 'Editar contenido' })).toBeTruthy();
    expect(screen.getByRole('group', { name: 'Portapapeles' })).toBeTruthy();
    for (const name of ['Insertar texto', 'Insertar imagen', 'Copiar', 'Cortar', 'Pegar', 'Duplicar', 'Listo']) {
      expect(screen.getByRole('button', { name })).toBeTruthy();
    }
  });

  it('labels the toolbars over a selected item', () => {
    render(
      <>
        <TextRunToolbar run={run} scale={1} look={null} busy={false} onEdit={() => {}} onEditParagraph={() => {}} onToggle={() => {}} onDuplicate={() => {}} onRemove={() => {}} />
        <ImageOverlay oblique={false} image={image} scale={1} busy={false} replaceable onResize={() => {}} onReplace={() => {}} onDuplicate={() => {}} onRemove={() => {}} />
        <PathOverlay path={shape} scale={1} busy={false} onResize={() => {}} onDuplicate={() => {}} onRemove={() => {}} />
      </>,
      { wrapper: spanish },
    );
    expect(screen.getByRole('toolbar', { name: 'Fragmento de texto' })).toBeTruthy();
    for (const name of ['Editar texto', 'Editar párrafo', 'Negrita', 'Cursiva', 'Subrayado', 'Reemplazar imagen', 'Eliminar imagen', 'Eliminar forma']) {
      expect(screen.getByRole('button', { name })).toBeTruthy();
    }
    expect(screen.getAllByRole('button', { name: 'Duplicar' })).toHaveLength(3);
    expect(screen.getAllByRole('button', { name: 'Cambiar el tamaño desde la esquina superior izquierda' })).toHaveLength(2);
  });

  it('says what is selected', () => {
    expect(describeItem(run, es)).toBe('Texto “Hola” seleccionado en la página 1.');
    expect(describeItem({ ...run, editable: false }, es)).toMatch(/no se puede reescribir\.$/);
    expect(describeItem(image, es)).toBe('Imagen seleccionada en la página 1.');
    expect(describeItem(shape, es)).toBe('Forma seleccionada en la página 1.');
    expect(describeGroup(3, 1, es)).toBe('3 elementos seleccionados en la página 2. Arrástralos, pulsa Supr o cópialos.');
    expect(describeGroup(1, 0, es)).toBe('1 elemento seleccionado en la página 1. Arrástralo, pulsa Supr o cópialo.');
  });

  it('says how to select once the mode is on', async () => {
    const page: PageContent = { runs: [], images: [], paths: [] };
    const engine = fakeEngine({ readPageContent: async () => page });
    const hook = renderHook(
      () =>
        useContentMode({
          engine,
          handle: 1,
          active: true,
          pageIds: [9],
          rotations: [0],
          paused: false,
          paintRevision: 0,
          baseGeneration: 0,
          visible: { first: 0, last: 0 },
        }),
      { wrapper: spanish },
    );
    await waitFor(() => expect(hook.result.current.status).toBe('Señala un texto, una imagen o una forma de una página y haz clic para seleccionarlo.'));
  });

  it('says how to place a new line of text', () => {
    const info = { pages: [{ widthPt: 612, heightPt: 792, rotationDegrees: 0 }], pageIds: [9] };
    const queue = { pending: false, apply: async (_build: (session: Session) => Edit | null) => {}, notify: () => {} };
    const content = { active: true, follow: () => {} } as unknown as ContentMode;
    const hook = renderHook(() => useTextInsertion({ info, content, queue, focusPages: () => {} }), { wrapper: spanish });
    act(() => hook.result.current.arm());
    expect(hook.result.current.prompt).toBe('Haz clic en la página donde va el texto. Pulsa Esc para cancelar.');
  });
});
