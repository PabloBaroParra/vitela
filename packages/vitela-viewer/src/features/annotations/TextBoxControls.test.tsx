import { act, cleanup, fireEvent, render } from '@testing-library/react';
import { afterEach, describe, expect, it, vi } from 'vitest';
import type { FreeTextStyle } from '@vitela/core';
import { TextBoxControls } from './TextBoxControls';
import { DEFAULT_TEXT_STYLE } from './textBoxStyle';

afterEach(cleanup);

/** The controls over a box that takes every change, or none of them. */
function controls(takes = true) {
  let style: FreeTextStyle = DEFAULT_TEXT_STYLE;
  let shown = true;
  const onInvalid = vi.fn();
  const ui = () => <TextBoxControls label="Text" style={style} onChange={onChange} onInvalidSize={onInvalid} />;
  const onChange = vi.fn(async (change: Partial<FreeTextStyle>) => {
    if (takes) style = { ...style, ...change };
    if (shown) view.rerender(ui());
  });
  const view = render(ui());
  const size = view.getByRole('textbox', { name: 'Text size, in points' }) as HTMLInputElement;
  const type = (value: string) => fireEvent.change(size, { target: { value } });
  const settle = () => act(async () => {});
  const goAway = () => {
    shown = false;
    view.unmount();
  };
  return { ...view, size, type, settle, goAway, onChange, onInvalid };
}

describe('TextBoxControls', () => {
  it('asks for the font chosen', async () => {
    const { getByRole, onChange, settle } = controls();
    const font = getByRole('combobox', { name: 'Font' }) as HTMLSelectElement;
    expect([...font.options].map(({ text }) => text)).toEqual(['Helvetica', 'Times Roman', 'Courier']);
    fireEvent.change(font, { target: { value: 'courier' } });
    await settle();
    expect(onChange.mock.calls).toEqual([[{ font: 'courier' }]]);
    expect(font.value).toBe('courier');
  });

  it('says what the size is to who points at it, as the font does', () => {
    const { size, getByRole } = controls();
    expect(getByRole('combobox', { name: 'Font' }).title).toBe('Font');
    expect(size.title).toBe('Text size, in points');
  });

  it('takes a typed size with Enter or as the field is left, once, a comma or a dot, and nothing for its own', async () => {
    const { size, type, settle, onChange } = controls();
    type('14,5 pt');
    expect(onChange).not.toHaveBeenCalled();
    fireEvent.keyDown(size, { key: 'Enter' });
    fireEvent.blur(size);
    await settle();
    expect(size.value).toBe('14.5');
    type('20');
    fireEvent.blur(size);
    await settle();
    type('20.0');
    fireEvent.blur(size);
    expect(onChange.mock.calls).toEqual([[{ sizePt: 14.5 }], [{ sizePt: 20 }]]);
  });

  it('puts the field back, and says so, for what is no size of a text box; Escape says nothing', () => {
    const { size, type, onChange, onInvalid } = controls();
    for (const text of ['3', '401', 'big', '']) {
      type(text);
      fireEvent.keyDown(size, { key: 'Enter' });
      expect(size.value).toBe('12');
    }
    expect(onInvalid).toHaveBeenCalledTimes(4);
    type('30');
    fireEvent.keyDown(size, { key: 'Escape' });
    fireEvent.blur(size);
    expect(size.value).toBe('12');
    expect(onInvalid).toHaveBeenCalledTimes(4);
    expect(onChange).not.toHaveBeenCalled();
  });

  it('steps from the size asked for, before it has landed, and stops at the ends', async () => {
    const { getByRole, size, type, settle, onChange } = controls();
    fireEvent.click(getByRole('button', { name: 'Larger text' }));
    fireEvent.click(getByRole('button', { name: 'Larger text' }));
    await settle();
    fireEvent.keyDown(size, { key: 'ArrowDown' });
    await settle();
    type('400');
    fireEvent.keyDown(size, { key: 'ArrowUp' });
    await settle();
    fireEvent.click(getByRole('button', { name: 'Larger text' }));
    expect(onChange.mock.calls.map(([{ sizePt }]) => sizePt)).toEqual([13, 14, 13, 400]);
  });

  it('goes back to the size there is when the change is refused', async () => {
    const { size, type, settle } = controls(false);
    type('90');
    fireEvent.keyDown(size, { key: 'Enter' });
    expect(size.value).toBe('90');
    await settle();
    expect(size.value).toBe('12');
  });

  it('gives a size still being typed as it goes away', () => {
    const { type, goAway, onChange } = controls();
    type('18');
    goAway();
    expect(onChange.mock.calls).toEqual([[{ sizePt: 18 }]]);
  });
});
