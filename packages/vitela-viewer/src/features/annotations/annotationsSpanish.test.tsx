// The annotation tools in Spanish: the drawing toolbar, the selected
// annotation's toolbar and dialogs, the note and text box dialogs, the
// signature pad, and the messages the hooks hand the viewer.

import type { ReactNode } from 'react';
import { cleanup, fireEvent, render, renderHook, waitFor } from '@testing-library/react';
import { afterEach, beforeAll, describe, expect, it, vi } from 'vitest';
import type { Annotation, PageSize } from '@vitela/core';
import { fakeEngine } from '../../test/fakeEngine';
import { viewerCatalogs } from '../../i18n/catalog';
import { LocaleProvider } from '../../i18n/LocaleContext';
import { createTranslator } from '../../i18n/translate';
import { AnnotationDialog } from './AnnotationDialog';
import { AnnotationToolbar } from './AnnotationToolbar';
import { DraftDialog } from './DraftDialog';
import { DrawToolbar } from './DrawToolbar';
import { PALETTE } from './drawing';
import { parseMove, parseResize } from './editDialogs';
import { annotationLabel } from './editGeometry';
import { SignatureDialog } from './SignatureDialog';
import { DEFAULT_STROKE } from './stroke';
import { DEFAULT_TEXT_STYLE } from './textBoxStyle';
import { readStampImage, useStamps } from './useStamps';

beforeAll(() => {
  HTMLDialogElement.prototype.showModal ??= function (this: HTMLDialogElement) {
    this.setAttribute('open', '');
  };
  HTMLDialogElement.prototype.close ??= function (this: HTMLDialogElement) {
    this.removeAttribute('open');
  };
});
afterEach(cleanup);

const spanish = ({ children }: { children: ReactNode }) => <LocaleProvider locale="es">{children}</LocaleProvider>;
const es = createTranslator(viewerCatalogs, 'es');

const LETTER: PageSize = { widthPt: 612, heightPt: 792, rotationDegrees: 0 };
const box = { left: 100, top: 200, width: 80, height: 40 };
const shape: Annotation = { id: 3, pageIndex: 1, kind: 'shape', rect: box, color: PALETTE[0]!.color, stroke: DEFAULT_STROKE };

describe('the annotation tools in Spanish', () => {
  it('names the drawing tools, the colours and why they are off', () => {
    const { getByRole, getByLabelText } = render(
      <DrawToolbar tool="ink" onTool={vi.fn()} color={PALETTE[0]!.color} recentColors={[{ r: 18, g: 171, b: 52 }]} onColor={vi.fn()} stroke={DEFAULT_STROKE} onStroke={vi.fn()} textStyle={DEFAULT_TEXT_STYLE} onTextStyle={vi.fn()} onInvalidSize={vi.fn()} onImage={vi.fn()} allowed={false} ready />,
      { wrapper: spanish },
    );
    expect(getByRole('toolbar', { name: 'Dibujar' })).toBeTruthy();
    for (const name of ['Seleccionar', 'Tinta', 'Forma', 'Nota', 'Texto libre', 'Imagen', 'Amarillo', 'Azul']) {
      expect(getByRole('button', { name })).toBeTruthy();
    }
    expect(getByRole('group', { name: 'Colores recientes' })).toBeTruthy();
    expect(getByLabelText('Otro color: #FFDC00')).toBeTruthy();
    expect(getByRole('group', { name: 'Trazo' })).toBeTruthy();
    expect(getByLabelText('Grosor del trazo').textContent).toContain('12 pt');
    expect(getByLabelText('Fuente').textContent).toBe('HelveticaTimes RomanCourier');
    expect(getByLabelText('Tamaño del texto, en puntos')).toHaveProperty('value', '12');
    expect(getByLabelText('Opacidad').textContent).toContain('50 %');
    expect(getByLabelText('Estilo de línea').textContent).toBe('ContinuaDiscontinuaPunteada');
    const note = document.getElementById(getByRole('button', { name: 'Tinta' }).getAttribute('aria-describedby')!);
    expect(note?.textContent).toBe(
      'Este PDF no permite anotaciones, así que Tinta, Forma, Nota, Texto libre e Imagen están desactivadas.',
    );
  });

  it('describes the selected annotation and offers its actions', () => {
    const toolbar = { current: null };
    const { getByRole, getByText } = render(
      <AnnotationToolbar
        toolbar={toolbar}
        annotation={shape}
        duplicated
        recentColors={[]}
        onDuplicate={vi.fn()}
        onDialog={vi.fn()}
        onColor={vi.fn()}
        onStroke={vi.fn()}
        onTextStyle={vi.fn()}
        onInvalidSize={vi.fn()}
        onRead={vi.fn()}
        onRemove={vi.fn()}
        onFocusLost={vi.fn()}
      />,
      { wrapper: spanish },
    );
    expect(getByRole('toolbar', { name: 'Anotación' })).toBeTruthy();
    expect(getByText('Forma en 100, 200 pt, 80 × 40 pt')).toBeTruthy();
    expect(getByText('Anotación duplicada.')).toBeTruthy();
    expect(getByRole('group', { name: 'Trazo de la anotación' })).toBeTruthy();
    for (const name of ['Mover a…', 'Duplicar', 'Redimensionar…', 'Eliminar', 'Rojo']) expect(getByRole('button', { name })).toBeTruthy();
    expect(annotationLabel(shape, es)).toBe('Forma en la página 2');
  });

  it('asks where to move it and says why a number cannot be used', () => {
    const { getByRole, getByLabelText } = render(
      <AnnotationDialog
        engine={fakeEngine()}
        dialog={{ kind: 'move', id: 3, busy: false, error: null }}
        annotation={shape}
        page={LETTER}
        onChange={vi.fn()}
        onSubmit={vi.fn()}
        onCancel={vi.fn()}
      />,
      { wrapper: spanish },
    );
    expect(getByRole('dialog', { name: 'Mover a' })).toBeTruthy();
    fireEvent.change(getByLabelText('Izquierda (pt)'), { target: { value: 'x' } });
    fireEvent.click(getByRole('button', { name: 'Mover' }));
    expect(getByRole('alert').textContent).toBe('La posición izquierda debe ser un número de puntos.');
    expect(getByRole('button', { name: 'Cancelar' })).toBeTruthy();
    expect(parseMove('100', '753', box, LETTER, es)).toEqual({ error: 'La posición superior debe estar entre 0 y 752 puntos.' });
    expect(parseResize('x', '60', box, { width: 4, height: 4 }, LETTER, es)).toEqual({
      error: 'El ancho debe ser un número de puntos.',
    });
  });

  it('asks for a note’s text', () => {
    const draft = {
      tool: 'note' as const,
      pageIndex: 0,
      pageKey: '0/0',
      rect: box,
      frame: { width: 80, height: 40 },
      style: DEFAULT_TEXT_STYLE,
      busy: false,
      error: null,
    };
    const { getByRole, getByLabelText } = render(
      <DraftDialog engine={fakeEngine()} page={{ widthPt: 612, heightPt: 792, rotationDegrees: 0 }} draft={draft} onChange={vi.fn()} onSubmit={vi.fn()} onCancel={vi.fn()} />,
      { wrapper: spanish },
    );
    expect(getByRole('dialog', { name: 'Añadir una nota' })).toBeTruthy();
    expect(getByLabelText('Nota')).toBeTruthy();
    expect(getByRole('button', { name: 'Añadir nota' })).toBeTruthy();
  });

  it('labels the signature pad', () => {
    vi.spyOn(HTMLCanvasElement.prototype, 'getContext').mockReturnValue(null);
    const { getByRole } = render(<SignatureDialog hasLast busy={false} onUse={vi.fn()} onUseLast={vi.fn()} onCancel={vi.fn()} />, {
      wrapper: spanish,
    });
    expect(getByRole('dialog', { name: 'Dibuja tu firma' })).toBeTruthy();
    expect(getByRole('img', { name: 'Panel de firma' })).toBeTruthy();
    for (const name of ['Borrar', 'Usar la última firma', 'Cancelar', 'Usar']) expect(getByRole('button', { name })).toBeTruthy();
  });

  it('says in Spanish why an image cannot be stamped', async () => {
    const text = new File(['hello'], 'notes.txt', { type: 'text/plain' });
    expect(await readStampImage(text, es)).toEqual({ refusal: 'Solo se pueden añadir imágenes PNG y JPEG a una página.' });

    const notify = vi.fn();
    const edits = { allowed: true, add: vi.fn(), notify };
    const { result } = renderHook(() => useStamps(fakeEngine(), 1, edits, vi.fn()), { wrapper: spanish });
    await result.current.pick(text);
    await waitFor(() => expect(notify).toHaveBeenCalledWith('Solo se pueden añadir imágenes PNG y JPEG a una página.'));
  });
});
