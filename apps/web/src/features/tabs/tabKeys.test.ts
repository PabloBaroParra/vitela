import { describe, expect, it } from 'vitest';
import { tabStep } from './tabKeys';

const key = (key: string, mods: Partial<Record<'ctrlKey' | 'shiftKey' | 'altKey' | 'metaKey', boolean>> = {}) => ({
  key,
  ctrlKey: false,
  shiftKey: false,
  altKey: false,
  metaKey: false,
  ...mods,
});

describe('the tab keys', () => {
  it("are the native apps' Ctrl+Tab and Ctrl+Page Down/Up, where the browser hands them over", () => {
    expect(tabStep(key('Tab', { ctrlKey: true }))).toBe(1);
    expect(tabStep(key('Tab', { ctrlKey: true, shiftKey: true }))).toBe(-1);
    expect(tabStep(key('PageDown', { ctrlKey: true }))).toBe(1);
    expect(tabStep(key('PageUp', { ctrlKey: true }))).toBe(-1);
  });

  it('are Alt+Page Down/Up everywhere: no browser takes them', () => {
    expect(tabStep(key('PageDown', { altKey: true }))).toBe(1);
    expect(tabStep(key('PageUp', { altKey: true }))).toBe(-1);
  });

  it('leave every other key alone', () => {
    expect(tabStep(key('Tab'))).toBeNull();
    expect(tabStep(key('PageDown'))).toBeNull();
    expect(tabStep(key('PageDown', { ctrlKey: true, shiftKey: true }))).toBeNull();
    expect(tabStep(key('PageDown', { altKey: true, shiftKey: true }))).toBeNull();
    expect(tabStep(key('PageDown', { ctrlKey: true, altKey: true }))).toBeNull();
    expect(tabStep(key('Tab', { metaKey: true, ctrlKey: true }))).toBeNull();
    expect(tabStep(key('ArrowRight', { altKey: true }))).toBeNull();
  });
});
