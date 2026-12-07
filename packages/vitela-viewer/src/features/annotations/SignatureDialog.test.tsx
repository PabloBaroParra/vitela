import { cleanup, fireEvent, render } from '@testing-library/react';
import { afterEach, beforeAll, beforeEach, describe, expect, it, vi } from 'vitest';
import { SignatureDialog } from './SignatureDialog';

// jsdom has no modal <dialog> and no 2D canvas: model just enough of both.
beforeAll(() => {
  HTMLDialogElement.prototype.showModal ??= function (this: HTMLDialogElement) {
    this.setAttribute('open', '');
  };
  HTMLDialogElement.prototype.close ??= function (this: HTMLDialogElement) {
    this.removeAttribute('open');
  };
});
beforeEach(() => {
  vi.spyOn(HTMLCanvasElement.prototype, 'getContext').mockReturnValue(null);
});
afterEach(cleanup);

function dialog(props: { hasLast?: boolean; busy?: boolean } = {}) {
  const onUse = vi.fn();
  const onUseLast = vi.fn();
  const onCancel = vi.fn();
  const view = render(
    <SignatureDialog
      hasLast={props.hasLast ?? false}
      busy={props.busy ?? false}
      onUse={onUse}
      onUseLast={onUseLast}
      onCancel={onCancel}
    />,
  );
  const pad = view.getByRole('img', { name: 'Signature pad' }) as HTMLCanvasElement;
  return { ...view, pad, onUse, onUseLast, onCancel };
}

/** A press-drag-release on `pad` through `points` (client px; jsdom's pad sits at 0, 0). */
function stroke(pad: HTMLElement, points: readonly [number, number][], pointerType = 'mouse') {
  const [first, ...rest] = points;
  fireEvent.pointerDown(pad, { pointerId: 1, button: 0, isPrimary: true, pointerType, clientX: first![0], clientY: first![1] });
  for (const [x, y] of rest) fireEvent.pointerMove(pad, { pointerId: 1, pointerType, clientX: x, clientY: y });
  fireEvent.pointerUp(pad, { pointerId: 1, pointerType });
}

describe('SignatureDialog', () => {
  it('is a modal titled for drawing a signature, with the pad focused and Use off while it is empty', () => {
    const { getByRole, pad } = dialog();
    expect(getByRole('dialog', { name: 'Draw your signature' })).toBeTruthy();
    expect(document.activeElement).toBe(pad);
    expect(getByRole('button', { name: 'Use' })).toHaveProperty('disabled', true);
    expect(getByRole('button', { name: 'Clear' })).toHaveProperty('disabled', true);
    // No signature yet this session: nothing to reuse.
    expect(() => getByRole('button', { name: 'Use last signature' })).toThrow();
  });

  it('records the strokes drawn with any pointer and hands them over on Use', () => {
    const { getByRole, pad, onUse } = dialog();
    stroke(pad, [
      [10, 10],
      [20, 15],
      [30, 12],
    ]);
    stroke(pad, [
      [40, 40],
      [50, 50],
    ], 'pen');
    fireEvent.click(getByRole('button', { name: 'Use' }));
    expect(onUse).toHaveBeenCalledTimes(1);
    const strokes = onUse.mock.calls[0]![0];
    expect(strokes).toHaveLength(2);
    expect(strokes[0]).toHaveLength(3);
    expect(strokes[1]).toEqual([
      { x: 40, y: 40 },
      { x: 50, y: 50 },
    ]);
  });

  it('a bare tap is no signature; a move without a press draws nothing', () => {
    const { getByRole, pad } = dialog();
    stroke(pad, [[10, 10]]);
    fireEvent.pointerMove(pad, { pointerId: 2, clientX: 30, clientY: 30 });
    expect(getByRole('button', { name: 'Use' })).toHaveProperty('disabled', true);
  });

  it('ignores a right-button press', () => {
    const { getByRole, pad } = dialog();
    fireEvent.pointerDown(pad, { pointerId: 1, button: 2, pointerType: 'mouse', clientX: 1, clientY: 1 });
    fireEvent.pointerMove(pad, { pointerId: 1, pointerType: 'mouse', clientX: 9, clientY: 9 });
    fireEvent.pointerUp(pad, { pointerId: 1, pointerType: 'mouse' });
    expect(getByRole('button', { name: 'Use' })).toHaveProperty('disabled', true);
  });

  it('Clear empties the pad', () => {
    const { getByRole, pad } = dialog();
    stroke(pad, [
      [10, 10],
      [20, 20],
    ]);
    expect(getByRole('button', { name: 'Use' })).toHaveProperty('disabled', false);
    fireEvent.click(getByRole('button', { name: 'Clear' }));
    expect(getByRole('button', { name: 'Use' })).toHaveProperty('disabled', true);
  });

  it('Cancel and Escape cancel', () => {
    const { getByRole, onCancel } = dialog();
    fireEvent.click(getByRole('button', { name: 'Cancel' }));
    fireEvent(getByRole('dialog'), new Event('cancel', { cancelable: true }));
    expect(onCancel).toHaveBeenCalledTimes(2);
  });

  it('offers the last signature of the session when there is one', () => {
    const { getByRole, onUseLast } = dialog({ hasLast: true });
    fireEvent.click(getByRole('button', { name: 'Use last signature' }));
    expect(onUseLast).toHaveBeenCalledTimes(1);
  });

  it('waits while the signature is being made: no button works and it cannot be cancelled', () => {
    const { getByRole, pad, onCancel } = dialog({ hasLast: true, busy: true });
    stroke(pad, [
      [10, 10],
      [20, 20],
    ]);
    for (const name of ['Use', 'Use last signature', 'Clear', 'Cancel']) {
      expect(getByRole('button', { name })).toHaveProperty('disabled', true);
    }
    fireEvent(getByRole('dialog'), new Event('cancel', { cancelable: true }));
    expect(onCancel).not.toHaveBeenCalled();
  });
});
