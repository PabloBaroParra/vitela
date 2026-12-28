import { describe, expect, it } from 'vitest';
import { rovingStep } from './ModeTabs';
import { workspaceKey } from './useWorkspaceKeys';

const press = (key: string, mods: Partial<Record<'ctrlKey' | 'metaKey' | 'altKey' | 'shiftKey', boolean>> = {}) => ({
  key,
  ctrlKey: false,
  metaKey: false,
  altKey: false,
  shiftKey: false,
  ...mods,
});

describe('workspaceKey', () => {
  it('reads Ctrl+S and Ctrl+O off Apple platforms, ⌘ on them', () => {
    expect(workspaceKey(press('s', { ctrlKey: true }), false)).toBe('save');
    expect(workspaceKey(press('O', { ctrlKey: true }), false)).toBe('open');
    expect(workspaceKey(press('s', { metaKey: true }), true)).toBe('save');
    expect(workspaceKey(press('s', { metaKey: true }), false)).toBeNull();
    expect(workspaceKey(press('s', { ctrlKey: true }), true)).toBeNull();
  });

  it('reads Ctrl+Shift+S (⌘⇧S) as Save as', () => {
    expect(workspaceKey(press('S', { ctrlKey: true, shiftKey: true }), false)).toBe('saveAs');
    expect(workspaceKey(press('S', { metaKey: true, shiftKey: true }), true)).toBe('saveAs');
    expect(workspaceKey(press('S', { ctrlKey: true, shiftKey: true, altKey: true }), false)).toBeNull();
  });

  it('leaves the keys with other modifiers, and other keys, alone', () => {
    expect(workspaceKey(press('o', { ctrlKey: true, shiftKey: true }), false)).toBeNull();
    expect(workspaceKey(press('o', { ctrlKey: true, altKey: true }), false)).toBeNull();
    expect(workspaceKey(press('p', { ctrlKey: true }), false)).toBeNull();
    expect(workspaceKey(press('s'), false)).toBeNull();
  });
});

describe('rovingStep', () => {
  it('walks a row with the arrows, wrapping, and jumps with Home and End', () => {
    expect(rovingStep('ArrowRight', 0, 5)).toBe(1);
    expect(rovingStep('ArrowRight', 4, 5)).toBe(0);
    expect(rovingStep('ArrowLeft', 0, 5)).toBe(4);
    expect(rovingStep('Home', 3, 5)).toBe(0);
    expect(rovingStep('End', 1, 5)).toBe(4);
    expect(rovingStep('Enter', 1, 5)).toBeNull();
  });
});
