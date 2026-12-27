// The pointer input of the text layer: which presses start a selection, and
// how a drag ends. The selected line is at 100..200 x 100..120 on screen.

import { cleanup, fireEvent, render } from '@testing-library/react';
import { afterEach, beforeEach, describe, expect, it, vi } from 'vitest';
import { TextLayer } from './TextLayer';
import type { TextInput } from './useTextSelection';

beforeEach(() => {
  vi.spyOn(HTMLElement.prototype, 'getBoundingClientRect').mockImplementation(function (this: HTMLElement) {
    return this.classList.contains('text-selection') ? new DOMRect(100, 100, 100, 20) : new DOMRect(0, 0, 612, 792);
  });
});
afterEach(cleanup);

function layer() {
  const calls: string[] = [];
  const log = (name: string) => () => void calls.push(name);
  const input: TextInput = { start: log('start'), extend: log('extend'), finish: log('finish'), cancel: log('cancel'), selectWord: log('word') };
  const view = render(<TextLayer pageIndex={0} scale={1} input={input} selection={new Float32Array([100, 100, 100, 20])} />);
  const target = view.container.querySelector('.text-layer')!;
  const at = (clientX: number, clientY = 110) => ({ button: 0, isPrimary: true, pointerId: 1, clientX, clientY });
  return {
    ...view,
    calls,
    target,
    down: (x: number, init: object = {}) => fireEvent.pointerDown(target, { ...at(x), ...init }),
    move: (x: number) => fireEvent.pointerMove(target, at(x)),
    up: () => fireEvent.pointerUp(target, { pointerId: 1 }),
    cancel: () => fireEvent.pointerCancel(target, { pointerId: 1 }),
  };
}
const touch = { pointerType: 'touch' };

describe('TextLayer', () => {
  it('starts at the press, also a mouse’s on the selected text, and finishes at the release', () => {
    const { calls, down, move, up } = layer();
    down(150);
    move(160);
    up();
    expect(calls).toEqual(['start', 'extend', 'finish']);
  });

  it('cancels a drag the browser took over', () => {
    const { calls, down, move, cancel, up } = layer();
    down(300, touch);
    move(320);
    cancel();
    up();
    expect(calls).toEqual(['start', 'extend', 'cancel']);
  });

  it('finishes the drag of a page that goes away, and only a drag', () => {
    const dragged = layer();
    dragged.down(300);
    dragged.unmount();
    expect(dragged.calls).toEqual(['start', 'finish']);

    const idle = layer();
    idle.unmount();
    expect(idle.calls).toEqual([]);
  });

  it('waits to see what a finger on the selected text is: a long press or a scroll leaves it, a drag or a tap does not', () => {
    const { calls, target, down, move, up, cancel } = layer();
    down(150, touch);
    expect(fireEvent.touchEnd(target)).toBe(true);
    fireEvent.contextMenu(target);
    up();
    // No tap comes of it.
    expect(fireEvent.touchEnd(target)).toBe(false);
    down(150, touch);
    move(153);
    cancel();
    expect(calls).toEqual([]);

    down(150, touch);
    move(170);
    up();
    expect(calls).toEqual(['start', 'extend', 'finish']);

    calls.length = 0;
    down(150, touch);
    up();
    expect(calls).toEqual(['start', 'finish']);
  });

  it('takes a finger that lifts late for a long press, whose menu some systems open only then', () => {
    const now = vi.spyOn(Event.prototype, 'timeStamp', 'get').mockReturnValue(1000);
    const { calls, down, up } = layer();
    down(150, touch);
    now.mockReturnValue(1700);
    up();
    expect(calls).toEqual([]);
  });

  it('leaves the right button alone, and Ctrl+click on a Mac', () => {
    const { calls, down } = layer();
    down(150, { button: 2 });
    const platform = vi.spyOn(navigator, 'platform', 'get').mockReturnValue('MacIntel');
    down(150, { ctrlKey: true });
    expect(calls).toEqual([]);
    platform.mockReturnValue('Win32');
    down(150, { ctrlKey: true });
    expect(calls).toEqual(['start']);
  });
});
