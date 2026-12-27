import { StrictMode, createRef } from 'react';
import { act, cleanup, fireEvent, render, screen, waitFor } from '@testing-library/react';
import { afterEach, describe, expect, it, vi } from 'vitest';
import { ContextMenu } from './ContextMenu';

afterEach(cleanup);

/** An open menu beside the scrolling area it was opened over, whose focus it gives back. */
function setup() {
  // jsdom's window has no size of its own.
  vi.stubGlobal('visualViewport', { offsetLeft: 0, offsetTop: 0, width: 800, height: 600 });
  const over = createRef<HTMLDivElement>();
  const log: string[] = [];
  const focusedNow = () => (document.activeElement === over.current ? 'on the area' : 'elsewhere');
  const onClose = vi.fn();
  const element = (open: boolean) => (
    <StrictMode>
      <div data-testid="around">
        <div ref={over} tabIndex={0} data-testid="area" />
        <button type="button">Outside</button>
        {open && (
          <ContextMenu
            label="Actions"
            tools={[
              { label: 'Copy', onSelect: () => log.push(`copy, focus ${focusedNow()}`) },
              { label: 'Mark', disabled: true, onSelect: () => log.push('mark') },
            ]}
            anchor={{ left: 40, top: 50, width: 0, height: 0 }}
            over={over}
            onReturnFocus={() => over.current?.focus()}
            onClose={onClose}
          />
        )}
      </div>
    </StrictMode>
  );
  const view = render(element(true));
  return { log, onClose, area: over.current!, remove: () => view.rerender(element(false)) };
}

const menu = () => screen.getByRole('menu', { name: 'Actions' });
const focused = () => document.activeElement?.textContent;

describe('ContextMenu', () => {
  it('opens where it was asked for, its first item focused, and moves with the arrows', () => {
    const { onClose } = setup();
    expect(menu().parentElement!.style).toMatchObject({ left: '40px', top: '50px' });
    expect(focused()).toBe('Copy');
    fireEvent.keyDown(document.activeElement!, { key: 'ArrowDown' });
    expect(focused()).toBe('Mark');
    fireEvent.keyDown(document.activeElement!, { key: 'Home' });
    expect(focused()).toBe('Copy');
    expect(onClose).not.toHaveBeenCalled();
  });

  it.each([
    ['Enter', () => fireEvent.keyDown(document.activeElement!, { key: 'Enter' })],
    ['Space', () => fireEvent.keyDown(document.activeElement!, { key: ' ' })],
    ['a click', () => fireEvent.click(screen.getByRole('menuitem', { name: 'Copy' }))],
  ])('runs an item with %s once the focus is back and it closed', (_name, choose) => {
    const { log, onClose } = setup();
    choose();
    expect(log).toEqual(['copy, focus on the area']);
    expect(onClose).toHaveBeenCalled();
  });

  it('does nothing for an item that is off', () => {
    const { log, onClose } = setup();
    fireEvent.click(screen.getByRole('menuitem', { name: 'Mark' }));
    expect(log).toEqual([]);
    expect(onClose).not.toHaveBeenCalled();
  });

  it('keeps Escape to itself, and lets Tab go on from where the focus was', () => {
    const { onClose, area } = setup();
    const reached = vi.fn();
    window.addEventListener('keydown', reached);
    expect(fireEvent.keyDown(document.activeElement!, { key: 'Escape' })).toBe(false);
    window.removeEventListener('keydown', reached);
    expect(reached).not.toHaveBeenCalled();
    expect(onClose).toHaveBeenCalled();
    expect(document.activeElement).toBe(area);

    cleanup();
    const second = setup();
    expect(fireEvent.keyDown(document.activeElement!, { key: 'Tab' })).toBe(true);
    expect(second.onClose).toHaveBeenCalled();
    expect(document.activeElement).toBe(second.area);
  });

  it.each([
    ['a press outside', () => fireEvent.pointerDown(screen.getByRole('button', { name: 'Outside' }))],
    ['a scroll of the area', () => fireEvent.scroll(screen.getByTestId('area'))],
    ['a scroll of what is around it', () => fireEvent.scroll(screen.getByTestId('around'))],
    ['a scroll sent to the window itself', () => fireEvent.scroll(window)],
    ['a press sent to the window itself', () => fireEvent.pointerDown(window)],
    ['a resize', () => fireEvent(window, new Event('resize'))],
    ['leaving the window', () => fireEvent(window, new Event('blur'))],
  ])('closes on %s, the focus back', (_name, happen) => {
    const { onClose, area } = setup();
    happen();
    expect(onClose).toHaveBeenCalled();
    expect(document.activeElement).toBe(area);
  });

  it('closes when the focus goes elsewhere, and leaves it there', () => {
    const { onClose, remove } = setup();
    const outside = screen.getByRole('button', { name: 'Outside' });
    act(() => outside.focus());
    expect(onClose).toHaveBeenCalled();
    remove();
    expect(document.activeElement).toBe(outside);
  });

  it('stays for a press or a scroll inside it, and for a scroll of something else', () => {
    const { onClose } = setup();
    fireEvent.pointerDown(menu());
    fireEvent.scroll(menu().parentElement!);
    fireEvent.scroll(screen.getByRole('button', { name: 'Outside' }));
    expect(onClose).not.toHaveBeenCalled();
  });

  it('makes up for an ancestor that a browser without popovers places it from, moved and scaled', () => {
    // Where the box lands: 30, 20 from the corner, everything at half size.
    const rect = vi.spyOn(HTMLElement.prototype, 'getBoundingClientRect').mockImplementation(function (this: HTMLElement) {
      const at = (side: string) => parseFloat(side) / 2;
      return new DOMRect(30 + at(this.style.left), 20 + at(this.style.top), 60, 50);
    });
    const width = vi.spyOn(HTMLElement.prototype, 'offsetWidth', 'get').mockReturnValue(120);
    setup();
    rect.mockRestore();
    width.mockRestore();
    // Lands at 50, 45; asked for at 40, 50.
    expect(menu().parentElement!.style.transform).toBe('translate(-20px, 10px)');
  });

  it('shows no other menu over itself', () => {
    setup();
    expect(fireEvent.contextMenu(document.activeElement!)).toBe(false);
  });

  it('gives the focus back when it is taken away with it', async () => {
    const { area, remove } = setup();
    remove();
    await waitFor(() => expect(document.activeElement).toBe(area));
  });
});
