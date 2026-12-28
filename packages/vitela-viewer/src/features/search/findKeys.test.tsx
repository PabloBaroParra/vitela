import { cleanup, renderHook } from '@testing-library/react';
import { afterEach, describe, expect, it, vi } from 'vitest';
import type { WorkspaceScope } from '../document/editorScope';
import { findKey, findShortcut } from './findKeys';
import { useFindKeys } from './useFindKeys';

const press = (key: string, held: Partial<KeyboardEventInit> = {}) =>
  new KeyboardEvent('keydown', { key, bubbles: true, cancelable: true, ...held });

describe('findKey', () => {
  it('reads Ctrl+F, or ⌘F on a Mac, and nothing near it', () => {
    expect(findKey(press('f', { ctrlKey: true }), false)).toBe('find');
    expect(findKey(press('F', { ctrlKey: true }), false)).toBe('find');
    expect(findKey(press('f', { metaKey: true }), true)).toBe('find');
    // On a Mac Ctrl+F moves the cursor; elsewhere ⌘ is the system's.
    expect(findKey(press('f', { ctrlKey: true }), true)).toBeNull();
    expect(findKey(press('f', { metaKey: true }), false)).toBeNull();
    for (const held of [{}, { ctrlKey: true, shiftKey: true }, { ctrlKey: true, altKey: true }, { ctrlKey: true, metaKey: true }])
      expect(findKey(press('f', held), false)).toBeNull();
  });

  it('reads F3 and Shift+F3, alone', () => {
    expect(findKey(press('F3'), false)).toBe('next');
    expect(findKey(press('F3', { shiftKey: true }), true)).toBe('previous');
    for (const held of [{ ctrlKey: true }, { metaKey: true }, { altKey: true }]) expect(findKey(press('F3', held), false)).toBeNull();
  });

  it('says the key as the platform does', () => {
    expect(findShortcut(false)).toEqual({ aria: 'Control+F', shown: 'Ctrl+F' });
    expect(findShortcut(true)).toEqual({ aria: 'Meta+F', shown: '⌘F' });
  });
});

describe('useFindKeys', () => {
  afterEach(() => {
    cleanup();
    document.body.replaceChildren();
  });

  function mount({ inside = true, modal = false, allowed = true } = {}) {
    const onKey = vi.fn();
    const scope: WorkspaceScope = {
      ownsEvent: () => true,
      holdsFocus: () => inside,
      takesDrop: () => true,
      modalOpen: () => modal,
    };
    const field = document.body.appendChild(document.createElement('input'));
    renderHook(() => useFindKeys({ current: field }, allowed ? onKey : null, scope));
    /** Whether the editor took the key. */
    const taken = (event: KeyboardEvent, on: Element = document.body) => !on.dispatchEvent(event);
    return { onKey, field, taken };
  }
  const ctrlF = (held: KeyboardEventInit = {}) => press('f', { ctrlKey: true, ...held });

  it('takes its keys, also where text is typed', () => {
    const { onKey, taken } = mount();
    const editor = document.body.appendChild(document.createElement('textarea'));
    expect(taken(ctrlF(), editor)).toBe(true);
    expect(taken(press('F3'))).toBe(true);
    expect(onKey.mock.calls).toEqual([['find'], ['next']]);
  });

  it('leaves them alone outside the editor, behind a dialog, once taken and where the text is withheld', () => {
    for (const where of [{ inside: false }, { modal: true }, { allowed: false }]) {
      const { onKey, taken } = mount(where);
      expect(taken(ctrlF())).toBe(false);
      expect(taken(press('F3'))).toBe(false);
      expect(onKey).not.toHaveBeenCalled();
      cleanup();
    }
    const { onKey } = mount();
    const event = ctrlF();
    event.preventDefault();
    document.body.dispatchEvent(event);
    expect(onKey).not.toHaveBeenCalled();
  });

  it('lets the second Ctrl+F through to the browser, but not a held one', () => {
    const { onKey, field, taken } = mount();
    expect(taken(ctrlF(), field)).toBe(false);
    expect(taken(ctrlF({ repeat: true }), field)).toBe(true);
    expect(taken(ctrlF({ repeat: true }))).toBe(true);
    expect(onKey).not.toHaveBeenCalled();
    expect(taken(press('F3'), field)).toBe(true);
    expect(onKey).toHaveBeenCalledWith('next');
  });
});
