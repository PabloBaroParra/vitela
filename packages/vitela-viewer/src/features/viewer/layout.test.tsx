// The viewer's desktop layout: the page rail, the tools panel of the mode,
// both columns closing and resizing, remembered where the host keeps the
// layout; and its toolbar row and status in the workspace's bars.

import { act, cleanup, fireEvent, render, within } from '@testing-library/react';
import { afterEach, beforeEach, describe, expect, it, vi } from 'vitest';
import type { PageSize, RenderedPage } from '@vitela/core';
import { fakeEngine } from '../../test/fakeEngine';
import type { OpenDocument } from '../document/useDocument';
import { LayoutSlotsContext } from '../document/layoutSlots';
import { MarkDirtyContext } from '../save/MarkDirtyContext';
import { DocumentViewer, type ViewerMode } from './DocumentViewer';
import { LAYOUT_KEY, LayoutStorageContext, type LayoutStorage } from './useSideColumns';

const page: RenderedPage = { width: 1, height: 1, rgba: new Uint8ClampedArray(4) };
const pages: PageSize[] = Array(3).fill({ widthPt: 612, heightPt: 792, rotationDegrees: 0 });
const doc: OpenDocument = {
  name: 'three.pdf',
  info: {
    pageCount: pages.length,
    pages,
    pageIds: pages.map((_, index) => index),
    textExtractionAllowed: true,
    documentAssemblyAllowed: true,
    blocks: [],
    importRefusal: null,
    annotationEditingAllowed: true,
    formFillAllowed: true,
    printAllowed: true,
  },
  handle: 1,
  generation: 1,
};
const engine = fakeEngine({ renderPage: async () => page, commentThreads: async () => [], formFields: async () => [] });

function memoryStorage(initial: Record<string, string> = {}): LayoutStorage & { readonly items: Record<string, string> } {
  const items = { ...initial };
  return { items, getItem: (key) => items[key] ?? null, setItem: (key, value) => void (items[key] = value) };
}

async function show(mode: ViewerMode = 'annotate', storage: LayoutStorage | null = null) {
  const toolbar = document.createElement('div');
  const status = document.createElement('div');
  document.body.append(toolbar, status);
  const view = render(
    <LayoutStorageContext.Provider value={storage}>
      <LayoutSlotsContext.Provider value={{ toolbar, status }}>
        <MarkDirtyContext.Provider value={() => {}}>
          <DocumentViewer engine={engine} document={doc} onEdited={() => true} onStampImage={() => {}} mode={mode} />
        </MarkDirtyContext.Provider>
      </LayoutSlotsContext.Provider>
    </LayoutStorageContext.Provider>,
  );
  await act(async () => {});
  return { ...view, toolbar, status };
}

beforeEach(() => {
  vi.spyOn(HTMLElement.prototype, 'clientWidth', 'get').mockReturnValue(1000);
  vi.spyOn(HTMLElement.prototype, 'clientHeight', 'get').mockReturnValue(600);
  vi.spyOn(HTMLCanvasElement.prototype, 'getContext').mockReturnValue({ putImageData: () => {} } as unknown as CanvasRenderingContext2D);
  vi.stubGlobal('ImageData', class {});
});
afterEach(() => {
  cleanup();
  document.body.replaceChildren();
});

describe('the viewer layout', () => {
  it('lists the pages in the rail, the current one marked, one Tab stop', async () => {
    const { getByRole } = await show();
    const rail = within(getByRole('navigation', { name: 'Page thumbnails' }));
    const buttons = rail.getAllByRole('button');
    expect(buttons.map((button) => button.getAttribute('aria-label'))).toEqual(['Page 1', 'Page 2', 'Page 3']);
    expect(buttons[0]!.getAttribute('aria-current')).toBe('page');
    expect(buttons.map((button) => button.tabIndex)).toEqual([0, -1, -1]);
    buttons[0]!.focus();
    fireEvent.keyDown(buttons[0]!, { key: 'ArrowDown' });
    expect(document.activeElement).toBe(buttons[1]);
    fireEvent.keyDown(buttons[1]!, { key: 'End' });
    expect(document.activeElement).toBe(buttons[2]);
  });

  it("shows the mode's tools in the tools panel", async () => {
    const annotate = await show('annotate');
    expect(annotate.getByRole('complementary', { name: 'Annotate tools' })).toBeTruthy();
    expect(annotate.getByRole('toolbar', { name: 'Mark up the selection' })).toBeTruthy();
    expect(annotate.getByRole('button', { name: 'Comments' })).toBeTruthy();
    expect(annotate.queryByRole('button', { name: 'Forms' })).toBeNull();
    cleanup();
    const sign = await show('sign');
    expect(sign.getByRole('complementary', { name: 'Sign tools' })).toBeTruthy();
    expect(sign.getByRole('button', { name: 'Forms' })).toBeTruthy();
    expect(sign.queryByRole('button', { name: 'Comments' })).toBeNull();
    expect(sign.queryByRole('toolbar', { name: 'Mark up the selection' })).toBeNull();
  });

  it('puts zoom, history, find and the column toggles in the toolbar slot, and the page and zoom in the status slot', async () => {
    const { toolbar, status } = await show();
    const row = within(toolbar);
    for (const name of ['Undo', 'Redo', 'Zoom in', 'Zoom out', 'Page thumbnails panel', 'Tools panel']) {
      expect(row.getByRole('button', { name })).toBeTruthy();
    }
    expect(row.getByRole('searchbox', { name: 'Find in document' })).toBeTruthy();
    expect(status.textContent).toContain('1 / 3');
    expect(status.textContent).toContain('Zoom');
  });

  it('closes and opens each column from its toggle, remembering it where the host keeps the layout', async () => {
    const storage = memoryStorage();
    const { toolbar, getByRole, queryByRole } = await show('annotate', storage);
    const railToggle = within(toolbar).getByRole('button', { name: 'Page thumbnails panel' });
    expect(railToggle.getAttribute('aria-pressed')).toBe('true');
    fireEvent.click(railToggle);
    expect(railToggle.getAttribute('aria-pressed')).toBe('false');
    expect(queryByRole('navigation', { name: 'Page thumbnails' })).toBeNull();
    expect(JSON.parse(storage.items[LAYOUT_KEY]!).rail.open).toBe(false);

    const toolsToggle = within(toolbar).getByRole('button', { name: 'Tools panel' });
    fireEvent.click(toolsToggle);
    expect(queryByRole('complementary', { name: 'Annotate tools' })).toBeNull();
    fireEvent.click(toolsToggle);
    expect(getByRole('complementary', { name: 'Annotate tools' })).toBeTruthy();
  });

  it('opens as it was left, and resizes a column with the arrow keys on its handle', async () => {
    const storage = memoryStorage({ [LAYOUT_KEY]: JSON.stringify({ rail: { open: true, width: 200 }, tools: { open: true, width: 320 } }) });
    const { getByRole } = await show('annotate', storage);
    const handle = getByRole('separator', { name: 'Resize the tools panel' });
    expect(handle.getAttribute('aria-valuenow')).toBe('320');
    fireEvent.keyDown(handle, { key: 'ArrowLeft' });
    expect(handle.getAttribute('aria-valuenow')).toBe('336');
    expect(getByRole('complementary', { name: 'Annotate tools' }).style.width).toBe('336px');
    expect(JSON.parse(storage.items[LAYOUT_KEY]!).tools.width).toBe(336);
    const rail = getByRole('separator', { name: 'Resize the page thumbnails panel' });
    expect(rail.getAttribute('aria-valuenow')).toBe('200');
  });
});
