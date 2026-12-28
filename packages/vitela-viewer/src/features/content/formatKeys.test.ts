import { describe, expect, it } from 'vitest';
import { formatKey, formatKeyLabel } from './formatKeys';

const press = (key: string, more: Partial<KeyboardEventInit> = {}) => new KeyboardEvent('keydown', { key, ctrlKey: true, altKey: true, ...more });

describe('the keys of the format', () => {
  it('are Ctrl+Alt with C and V, as they are typed', () => {
    expect(formatKey(press('c'), false)).toBe('copy');
    expect(formatKey(press('V'), false)).toBe('give');
    expect(formatKey(press('x', { code: 'KeyC' }), false)).toBeNull();
  });

  it('are none with another modifier, with one missing or with AltGr', () => {
    for (const more of [{ shiftKey: true }, { metaKey: true }, { altKey: false }, { ctrlKey: false }, { modifierAltGraph: true }]) {
      expect(formatKey(press('c', more), false)).toBeNull();
    }
  });

  it('are told by their place on a Mac, where Option types another letter', () => {
    expect(formatKey(press('ç', { code: 'KeyC', modifierAltGraph: true }), true)).toBe('copy');
    expect(formatKey(press('√', { code: 'KeyV' }), true)).toBe('give');
    expect(formatKeyLabel('give', true)).toBe('⌃⌥V');
    expect(formatKeyLabel('copy', false)).toBe('Ctrl+Alt+C');
  });
});
