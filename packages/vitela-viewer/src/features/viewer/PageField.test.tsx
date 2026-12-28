import { cleanup, fireEvent, render } from '@testing-library/react';
import { afterEach, describe, expect, it, vi } from 'vitest';
import { PageField } from './PageField';
import { parsePage } from './pageNumber';

describe('parsePage', () => {
  it('reads a page of the document, spaces around it allowed', () => {
    expect(['1', ' 60 ', '007', '+3'].map((text) => parsePage(text, 60))).toEqual([0, 59, 6, 2]);
  });

  it('names no page for anything else', () => {
    for (const text of ['', ' ', '0', '61', '-1', '1.5', '1e1', '2 3', 'two', '99999999999999999999']) expect(parsePage(text, 60)).toBeNull();
  });
});

describe('PageField', () => {
  afterEach(cleanup);

  const setup = () => {
    const spies = { onGo: vi.fn(), onLeave: vi.fn(), onRefused: vi.fn() };
    const field = (page: number) => <PageField page={page} pageCount={60} {...spies} />;
    const view = render(field(4));
    const input = view.getByRole('textbox', { name: 'Go to page' }) as HTMLInputElement;
    const type = (value: string) => {
      input.focus();
      fireEvent.change(input, { target: { value } });
    };
    return { ...spies, view, input, type, scrollTo: (page: number) => view.rerender(field(page)) };
  };

  it('shows the page in view, says it, and follows it', () => {
    const { view, input, scrollTo } = setup();
    expect(input.value).toBe('4');
    expect(view.getByText('Page 4 of 60').getAttribute('aria-live')).toBe('polite');
    scrollTo(5);
    expect(input.value).toBe('5');
  });

  it('selects the number when it gets the focus', () => {
    const { input } = setup();
    input.focus();
    expect([input.selectionStart, input.selectionEnd]).toEqual([0, 1]);
  });

  // Safari collapses a selection the press began over, after the click.
  it('takes the focus itself on a press, and leaves a press in the focused field to the browser', () => {
    const { input } = setup();
    // False: its default was prevented.
    expect(fireEvent.mouseDown(input)).toBe(false);
    expect(document.activeElement).toBe(input);
    expect([input.selectionStart, input.selectionEnd]).toEqual([0, 1]);
    expect(fireEvent.mouseDown(input)).toBe(true);
  });

  it('goes to the page on Enter and leaves the field', () => {
    const { input, type, onGo, onLeave, scrollTo } = setup();
    type(' 30 ');
    fireEvent.keyDown(input, { key: 'Enter' });
    expect(onGo).toHaveBeenCalledWith(29);
    expect(onLeave).toHaveBeenCalledTimes(1);
    scrollTo(30);
    expect(input.value).toBe('30');
  });

  it.each(['61', '0', 'x', ''])('puts the page back on Enter for %j, selected, and says so', (value) => {
    const { input, type, onGo, onLeave, onRefused } = setup();
    type(value);
    fireEvent.keyDown(input, { key: 'Enter' });
    expect(onGo).not.toHaveBeenCalled();
    expect(onLeave).not.toHaveBeenCalled();
    expect(onRefused).toHaveBeenLastCalledWith(value);
    expect(input.value).toBe('4');
    expect(document.activeElement).toBe(input);
    expect([input.selectionStart, input.selectionEnd]).toEqual([0, 1]);
    // Typing again takes the message away.
    type('6');
    expect(onRefused).toHaveBeenLastCalledWith(null);
  });

  it('puts the page back on Escape and leaves; nobody else hears the key', () => {
    const { input, type, onGo, onLeave } = setup();
    const heard = vi.fn();
    window.addEventListener('keydown', heard);
    type('30');
    fireEvent.keyDown(input, { key: 'Escape' });
    window.removeEventListener('keydown', heard);
    expect(input.value).toBe('4');
    expect(onLeave).toHaveBeenCalledTimes(1);
    expect(onGo).not.toHaveBeenCalled();
    expect(heard).not.toHaveBeenCalled();
  });

  it('keeps what is typed while the pages scroll, and lets it go when the focus leaves', () => {
    const { input, type, onGo, scrollTo } = setup();
    type('3');
    scrollTo(9);
    expect(input.value).toBe('3');
    fireEvent.blur(input);
    expect(input.value).toBe('9');
    expect(onGo).not.toHaveBeenCalled();
  });
});
