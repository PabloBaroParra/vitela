import { cleanup, fireEvent, render } from '@testing-library/react';
import { afterEach, describe, expect, it } from 'vitest';
import type { ContentImage, ContentPath, ContentRun, PageContent } from '@vitela/core';
import { ContentLayer, type ContentInput } from './ContentLayer';

afterEach(cleanup);

const hello: ContentRun = {
  kind: 'run',
  id: 1,
  pageIndex: 0,
  rect: { left: 100, top: 100, width: 40, height: 12 },
  fontName: 'F1',
  fontKind: 'standard14',
  text: 'Hello',
  editable: true,
  pending: false,
};
const photo: ContentImage = { kind: 'image', id: 3, pageIndex: 0, rect: { left: 200, top: 100, width: 100, height: 50 }, inline: false, pending: false };
const rule: ContentPath = { kind: 'path', id: 4, pageIndex: 0, rect: { left: 50, top: 300, width: 200, height: 0 }, paint: 'stroke', pending: false };
const frame: ContentPath = { kind: 'path', id: 5, pageIndex: 0, rect: { left: 50, top: 400, width: 200, height: 100 }, paint: 'stroke', pending: false };
const content: PageContent = { runs: [hello], images: [photo], paths: [rule, frame] };

function setup(props: Partial<Parameters<typeof ContentLayer>[0]> = {}) {
  const calls: unknown[][] = [];
  const input: ContentInput = {
    onHover: () => {},
    onSelect: (...args) => void calls.push(['select', ...args]),
    onToggle: (...args) => void calls.push(['toggle', ...args]),
    onGather: (...args) => void calls.push(['gather', ...args]),
    onOpen: () => {},
    onDrag: (...args) => void calls.push(['drag', ...args]),
  };
  const view = render(
    <ContentLayer pageIndex={0} scale={1} state={{ status: 'ready', content }} hovered={null} selected={null} input={input} {...props} />,
  );
  const layer = view.container.querySelector('.content-layer')!;
  const press = (x: number, y: number, init: object = {}) =>
    fireEvent.pointerDown(layer, { button: 0, isPrimary: true, pointerId: 1, clientX: x, clientY: y, ...init });
  const move = (x: number, y: number) => fireEvent.pointerMove(layer, { pointerId: 1, clientX: x, clientY: y });
  const release = (x: number, y: number) => fireEvent.pointerUp(layer, { pointerId: 1, clientX: x, clientY: y });
  return { calls, layer, press, move, release, view };
}

describe('ContentLayer', () => {
  it('a drag from where nothing is draws a marquee and gathers what it spans', () => {
    const { calls, layer, press, move, release } = setup();
    press(50, 50);
    move(150, 90);
    move(250, 130);
    expect(layer.querySelector('.content-marquee')).not.toBeNull();
    release(250, 130);
    expect(layer.querySelector('.content-marquee')).toBeNull();
    // The press lets the selection go first, as a click beside it does.
    expect(calls).toEqual([
      ['select', 0, { x: 50, y: 50 }],
      ['gather', 0, { left: 50, top: 50, width: 200, height: 80 }, false],
    ]);
  });

  it('a marquee with Shift adds to the selection; a press without a drag gathers nothing', () => {
    const { calls, press, move, release } = setup();
    press(50, 50, { shiftKey: true });
    move(250, 130);
    release(250, 130);
    expect(calls).toEqual([['gather', 0, { left: 50, top: 50, width: 200, height: 80 }, true]]);
    calls.length = 0;
    press(50, 50);
    release(51, 50);
    expect(calls).toEqual([['select', 0, { x: 50, y: 50 }]]);
  });

  it('Shift or Ctrl with a press on an item toggles it', () => {
    const { calls, press } = setup();
    press(110, 105, { shiftKey: true });
    press(210, 110, { ctrlKey: true });
    expect(calls).toEqual([
      ['toggle', 0, { x: 110, y: 105 }],
      ['toggle', 0, { x: 210, y: 110 }],
    ]);
  });

  it('Shift or Ctrl with a press on a page still being read toggles there once it is; a drag from it is still a marquee', () => {
    const { calls, press, move, release } = setup({ state: { status: 'loading' } });
    press(110, 105, { shiftKey: true });
    release(110, 105);
    expect(calls).toEqual([['toggle', 0, { x: 110, y: 105 }]]);
    calls.length = 0;
    press(110, 105, { ctrlKey: true });
    move(250, 130);
    release(250, 130);
    expect(calls).toEqual([
      ['toggle', 0, { x: 110, y: 105 }],
      ['gather', 0, { left: 110, top: 105, width: 140, height: 25 }, true],
    ]);
  });

  it('outlines every member of a group inside its box, and drags the group by any point of that box', () => {
    const { calls, layer, press, move, release } = setup({ group: [hello, photo] });
    expect(layer.querySelectorAll('.content-outline[data-state="selected"]')).toHaveLength(2);
    const box = layer.querySelector<HTMLElement>('.content-group')!;
    expect([box.style.left, box.style.top, box.style.width, box.style.height]).toEqual(['100px', '100px', '200px', '50px']);
    // Between the two members, inside the box.
    press(170, 120);
    move(200, 130);
    expect(layer.getAttribute('data-dragging')).toBe('true');
    release(200, 130);
    expect(calls).toEqual([['drag', 0, 30, 10]]);
  });

  it('drags a selected rule of no height by a press within reach of it', () => {
    const { calls, layer, press, move, release } = setup({ selected: rule });
    press(120, 302);
    move(150, 322);
    expect(layer.getAttribute('data-dragging')).toBe('true');
    release(150, 322);
    expect(calls).toEqual([['drag', 0, 30, 20]]);
  });

  it('drags a selected outline by its border, and a press inside it is a press on the page', () => {
    const { calls, press, move, release } = setup({ selected: frame });
    press(51, 450);
    move(61, 450);
    release(61, 450);
    expect(calls).toEqual([['drag', 0, 10, 0]]);
    calls.length = 0;
    press(150, 450);
    release(150, 450);
    expect(calls).toEqual([['select', 0, { x: 150, y: 450 }]]);
  });
  // A finger pans the page (the layer lets the browser scroll it), so a touch
  // selects only once it is lifted without the browser having taken it, and
  // only the selection's box takes the finger for a drag.
  describe('on a touch screen', () => {
    const touch = { pointerType: 'touch' };

    it('a finger on an item selects it when lifted, not when it lands', () => {
      const { calls, press, release } = setup();
      press(210, 110, touch);
      expect(calls).toEqual([]);
      release(211, 110);
      expect(calls).toEqual([['select', 0, { x: 210, y: 110 }]]);
    });

    it('a finger the browser takes to pan selects nothing and draws no marquee', () => {
      const { calls, layer, press, move, release } = setup();
      press(210, 110, touch);
      fireEvent.pointerCancel(layer, { pointerId: 1 });
      expect(calls).toEqual([]);
      press(50, 50, touch);
      move(150, 90);
      expect(layer.querySelector('.content-marquee')).toBeNull();
      release(150, 90);
      expect(calls).toEqual([]);
    });

    it('a tap where nothing is lets the selection go', () => {
      const { calls, press, release } = setup({ selected: photo });
      press(50, 50, touch);
      release(50, 50);
      expect(calls).toEqual([['select', 0, { x: 50, y: 50 }]]);
    });

    it('a finger on the selected item drags it', () => {
      const { calls, layer, press, move, release } = setup({ selected: photo });
      press(210, 110, touch);
      move(240, 120);
      expect(layer.getAttribute('data-dragging')).toBe('true');
      release(240, 120);
      expect(calls).toEqual([['drag', 0, 30, 10]]);
    });

    it('only the selection has a box that keeps the finger from panning', () => {
      const grab = (layer: Element) => layer.querySelector<HTMLElement>('.content-grab');
      const boxOf = (element: HTMLElement) => [element.style.left, element.style.top, element.style.width, element.style.height];
      expect(grab(setup().layer)).toBeNull();
      cleanup();
      expect(boxOf(grab(setup({ selected: photo }).layer)!)).toEqual(['200px', '100px', '100px', '50px']);
      cleanup();
      expect(boxOf(grab(setup({ group: [hello, photo] }).layer)!)).toEqual(['100px', '100px', '200px', '50px']);
      cleanup();
      // A rule of no height is grabbed within reach of it, as a press drags it.
      const ruleBox = grab(setup({ selected: rule }).layer)!;
      expect(parseFloat(ruleBox.style.height)).toBeGreaterThan(0);
    });
  });
});
