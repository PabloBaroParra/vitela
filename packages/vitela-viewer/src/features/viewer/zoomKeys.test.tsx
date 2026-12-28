import { cleanup, fireEvent, render } from '@testing-library/react';
import { afterEach, describe, expect, it, vi } from 'vitest';
import { WHOLE_DOCUMENT, type WorkspaceScope } from '../document/editorScope';
import { useZoomKeys } from './useZoomKeys';
import { zoomKey } from './zoomKeys';

const press = (key: string, more: object = {}) => ({ key, code: '', ctrlKey: true, metaKey: false, altKey: false, shiftKey: false, ...more });

describe('zoomKey', () => {
  it('reads Linux’s keys: plus (or equals), minus and zero with Ctrl', () => {
    expect(['+', '=', '-', '0'].map((key) => zoomKey(press(key), false))).toEqual(['in', 'in', 'out', 'reset']);
    // Ctrl+Shift+= is how a US keyboard writes plus.
    expect(zoomKey(press('+', { shiftKey: true }), false)).toBe('in');
    // A French keyboard's zero key writes "à".
    expect(zoomKey(press('à', { code: 'Digit0' }), false)).toBe('reset');
  });

  it('is ⌘ on a Mac and Ctrl elsewhere, never both, never with Alt', () => {
    const command = { ctrlKey: false, metaKey: true };
    expect(zoomKey(press('0', command), true)).toBe('reset');
    expect(zoomKey(press('0', command), false)).toBeNull();
    expect(zoomKey(press('0'), true)).toBeNull();
    expect(zoomKey(press('0', { metaKey: true }), false)).toBeNull();
    expect(zoomKey(press('0', { altKey: true }), false)).toBeNull();
    expect(zoomKey(press('0', { ctrlKey: false }), false)).toBeNull();
  });

  it('leaves the browser its tab keys', () => {
    expect(['1', '2', 'l'].map((key) => zoomKey(press(key), false))).toEqual([null, null, null]);
  });
});

describe('useZoomKeys', () => {
  afterEach(cleanup);

  function Keys({ scope, onZoom }: { readonly scope: WorkspaceScope; readonly onZoom: (key: string) => void }) {
    useZoomKeys(onZoom, scope);
    return (
      <>
        <div data-testid="pages" tabIndex={0} />
        <input aria-label="Find" />
      </>
    );
  }
  const setup = (scope: Partial<WorkspaceScope> = {}) => {
    const onZoom = vi.fn();
    const view = render(<Keys scope={{ ...WHOLE_DOCUMENT, ...scope }} onZoom={onZoom} />);
    /** Whether the browser was left to do its own zoom. */
    const left = (element: Element) => fireEvent.keyDown(element, press('+'));
    return { onZoom, view, left };
  };

  it('takes the key with the focus in the editor', () => {
    const { onZoom, view, left } = setup();
    expect(left(view.getByTestId('pages'))).toBe(false);
    expect(onZoom).toHaveBeenCalledWith('in');
  });

  it('leaves it to the browser where text is typed, outside the editor and behind a dialog', () => {
    const typed = setup();
    expect(typed.left(typed.view.getByLabelText('Find'))).toBe(true);
    cleanup();
    for (const scope of [{ holdsFocus: () => false }, { modalOpen: () => true }]) {
      const { onZoom, view, left } = setup(scope);
      expect(left(view.getByTestId('pages'))).toBe(true);
      expect(onZoom).not.toHaveBeenCalled();
      cleanup();
    }
    expect(typed.onZoom).not.toHaveBeenCalled();
  });
});
