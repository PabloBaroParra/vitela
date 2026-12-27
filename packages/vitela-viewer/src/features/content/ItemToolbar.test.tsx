import { cleanup, render, screen } from '@testing-library/react';
import { afterEach, describe, expect, it, vi } from 'vitest';
import { ItemToolbar } from './ItemToolbar';

afterEach(cleanup);

const show = (top: number, height = 0) => {
  vi.spyOn(HTMLElement.prototype, 'offsetHeight', 'get').mockReturnValue(height);
  render(
    <ItemToolbar label="Item" rect={{ left: 50, top, width: 40, height: 12 }} scale={2}>
      <button type="button">Do</button>
    </ItemToolbar>,
  );
  return screen.getByRole('toolbar', { name: 'Item' }).parentElement!.style;
};

describe('ItemToolbar', () => {
  it('sits over the item, growing up from it, its left edge at the item’s when there is room', () => {
    const style = show(100);
    expect(style.bottom).toBe('calc(100% - 192px)');
    expect(style.top).toBe('');
    expect((screen.getByRole('toolbar').previousElementSibling as HTMLElement).style.flexBasis).toBe('100px');
  });

  it('goes under the item when there is no room over it, for one row or for the two it takes', () => {
    expect(show(10).top).toBe('52px');
    cleanup();
    expect(show(30).top).toBe('');
    cleanup();
    expect(show(30, 66).top).toBe('92px');
  });
});
