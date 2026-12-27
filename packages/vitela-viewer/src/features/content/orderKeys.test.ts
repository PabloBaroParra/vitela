import { describe, expect, it } from 'vitest';
import { orderKey, orderShortcut } from './orderKeys';

const press = (key: string, more = {}) => ({ key, ctrlKey: true, metaKey: false, shiftKey: false, altKey: false, ...more });

describe('orderKey', () => {
  it('reads the Linux shell’s four keys', () => {
    expect(orderKey(press(']'))).toBe('forward');
    expect(orderKey(press('['))).toBe('backward');
    expect(orderKey(press('}', { shiftKey: true }))).toBe('toFront');
    expect(orderKey(press('{', { shiftKey: true }))).toBe('toBack');
    // A browser that reports the bracket itself with Shift held.
    expect(orderKey(press(']', { shiftKey: true }))).toBe('toFront');
    expect(orderKey(press('[', { shiftKey: true }))).toBe('toBack');
  });

  it('leaves ⌘ to the browser (Back, Forward, the tabs), AltGr to typing and everything else alone', () => {
    expect(orderKey(press('[', { ctrlKey: false, metaKey: true }))).toBeNull();
    expect(orderKey(press('[', { metaKey: true }))).toBeNull();
    // AltGr on Windows is Ctrl+Alt: how a Spanish keyboard types a bracket.
    expect(orderKey(press(']', { altKey: true }))).toBeNull();
    expect(orderKey(press(']', { ctrlKey: false }))).toBeNull();
    // The key next to it there: the browser's zoom.
    expect(orderKey(press('+'))).toBeNull();
  });

  it('names the key of each way', () => {
    expect((['toFront', 'forward', 'backward', 'toBack'] as const).map(orderShortcut)).toEqual([
      'Control+Shift+]',
      'Control+]',
      'Control+[',
      'Control+Shift+[',
    ]);
  });
});
