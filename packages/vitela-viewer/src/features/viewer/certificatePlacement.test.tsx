// A certificate placement armed on the viewer's pages (T-277): a click on a
// page hands its signature box to the workspace, Escape cancels it.

import { act, cleanup, fireEvent, render } from '@testing-library/react';
import { afterEach, beforeEach, describe, expect, it, vi } from 'vitest';
import type { PageRect, PageSize, RenderedPage } from '@vitela/core';
import { fakeEngine } from '../../test/fakeEngine';
import type { OpenDocument } from '../document/useDocument';
import { SIGNATURE_BOX } from '../certificate/certificateText';
import { MarkDirtyContext, SaveWaitsForEditsContext } from '../save/MarkDirtyContext';
import { DocumentViewer, type CertificatePlacement } from './DocumentViewer';

const bitmap: RenderedPage = { width: 1, height: 1, rgba: new Uint8ClampedArray(4) };
const pages: PageSize[] = [
  { widthPt: 612, heightPt: 792, rotationDegrees: 0 },
  { widthPt: 612, heightPt: 792, rotationDegrees: 0 },
];
const document: OpenDocument = {
  name: 'a.pdf',
  handle: 1,
  generation: 1,
  info: {
    pageCount: pages.length,
    pages,
    pageIds: [0, 1],
    textExtractionAllowed: true,
    documentAssemblyAllowed: true,
    blocks: [],
    importRefusal: null,
    annotationEditingAllowed: true,
    formFillAllowed: true,
    printAllowed: true,
  },
};
const pointer = { pointerId: 1, button: 0, buttons: 1, isPrimary: true, clientX: 150, clientY: 120 };

beforeEach(() => {
  vi.spyOn(HTMLElement.prototype, 'clientWidth', 'get').mockReturnValue(1200);
  vi.spyOn(HTMLElement.prototype, 'clientHeight', 'get').mockReturnValue(600);
  vi.spyOn(HTMLCanvasElement.prototype, 'getContext').mockReturnValue({ putImageData: () => {} } as unknown as CanvasRenderingContext2D);
  vi.stubGlobal('ImageData', class {});
});
afterEach(cleanup);

async function show(placement: CertificatePlacement) {
  const engine = fakeEngine({ renderPage: async () => bitmap, commentThreads: async () => [], formFields: async () => [] });
  const view = render(
    <SaveWaitsForEditsContext.Provider value={() => () => {}}>
      <MarkDirtyContext.Provider value={() => {}}>
        <DocumentViewer
          engine={engine}
          document={document}
          onEdited={() => true}
          onStampImage={() => {}}
          certificatePlacement={placement}
        />
      </MarkDirtyContext.Provider>
    </SaveWaitsForEditsContext.Provider>,
  );
  await act(async () => {});
  return { ...view, scroller: view.container.querySelector<HTMLElement>('.viewer__scroller')! };
}

describe('a certificate placement on the pages', () => {
  it('hands the signature box a click on a page places to the workspace', async () => {
    const placed: [string, PageRect][] = [];
    const view = await show({ onPlace: (pageKey, rect) => placed.push([pageKey, rect]), onCancel: () => {} });
    expect(view.scroller.getAttribute('data-certificate-armed')).toBe('true');
    const layer = view.container.querySelector('.page-slot[data-page="2"] .field-placement-layer')!;
    expect(layer).not.toBeNull();
    await act(async () => {
      fireEvent.pointerDown(layer, pointer);
      fireEvent.pointerUp(layer, pointer);
    });
    expect(placed).toHaveLength(1);
    expect(placed[0]![0]).toBe('1/0');
    expect(placed[0]![1]).toMatchObject(SIGNATURE_BOX);
  });

  it('cancels on Escape on the pages', async () => {
    const onCancel = vi.fn();
    const view = await show({ onPlace: () => {}, onCancel });
    await act(async () => {
      fireEvent.keyDown(view.scroller, { key: 'Escape' });
    });
    expect(onCancel).toHaveBeenCalledTimes(1);
  });
});
