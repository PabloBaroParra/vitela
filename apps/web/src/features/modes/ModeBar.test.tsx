import { cleanup, fireEvent, render, screen, within } from '@testing-library/react';
import { afterEach, describe, expect, it, vi } from 'vitest';
import { LocaleProvider } from '@vitela/viewer';
import { resolveRoute } from '../tools/route';
import { ModeBar, rovingIndex } from './ModeBar';
import { documentPath, MODES, modeForKey, modeOfRoute } from './modes';

afterEach(cleanup);

const key = (code: string, mods: Partial<Record<'altKey' | 'shiftKey' | 'ctrlKey' | 'metaKey', boolean>> = {}) => ({
  code,
  altKey: false,
  shiftKey: false,
  ctrlKey: false,
  metaKey: false,
  ...mods,
});

describe('modes', () => {
  it('reads the mode off the route: a tool lands on its mode, anything else is Home', () => {
    expect(modeOfRoute(resolveRoute('/'))).toBe('home');
    expect(modeOfRoute(resolveRoute('/sign'))).toBe('sign');
    expect(modeOfRoute(resolveRoute('/merge'))).toBe('organize');
    expect(modeOfRoute(resolveRoute('/compress'))).toBe('protect');
    expect(modeOfRoute(resolveRoute('/forms'))).toBe('sign');
    expect(modeOfRoute(resolveRoute('/nope'))).toBe('home');
  });

  it("lands a document opened on Home on the editor's landing mode, elsewhere where it is", () => {
    expect(documentPath('/')).toBe('/annotate');
    expect(documentPath('/sign')).toBe('/sign');
  });

  it("keeps a fixed language's prefix: its home lands on the landing mode in that language", () => {
    expect(documentPath('/es/')).toBe('/es/annotate');
    expect(documentPath('/es')).toBe('/es/annotate');
    expect(documentPath('/en/sign')).toBe('/en/sign');
  });

  it('goes to the modes in bar order with Alt+Shift+1…6, and no other chord', () => {
    expect(modeForKey(key('Digit1', { altKey: true, shiftKey: true }))).toBe('home');
    expect(modeForKey(key('Digit6', { altKey: true, shiftKey: true }))).toBe('protect');
    expect(modeForKey(key('Numpad3', { altKey: true, shiftKey: true }))).toBe('annotate');
    expect(modeForKey(key('Digit7', { altKey: true, shiftKey: true }))).toBeNull();
    expect(modeForKey(key('Digit1', { altKey: true }))).toBeNull();
    expect(modeForKey(key('Digit1', { altKey: true, shiftKey: true, ctrlKey: true }))).toBeNull();
  });

  it('leaves the chord to a text field, where it types a character (Option+Shift+2 is € on a Mac)', () => {
    const chord = (target: EventTarget | null) => modeForKey({ ...key('Digit2', { altKey: true, shiftKey: true }), target });
    const editable = document.createElement('div');
    editable.setAttribute('contenteditable', 'true');
    const inEditable = document.createElement('span');
    editable.append(inEditable);
    for (const field of [document.createElement('input'), document.createElement('textarea'), document.createElement('select'), editable, inEditable]) {
      expect(chord(field)).toBeNull();
    }
    expect(chord(document.createElement('button'))).toBe('edit');
    expect(chord(document.body)).toBe('edit');
    expect(chord(null)).toBe('edit');
  });
});

describe('ModeBar', () => {
  it('links every mode to its path, the current one marked, one Tab stop', () => {
    render(<ModeBar current="sign" onNavigate={() => {}} />);
    const links = within(screen.getByRole('navigation', { name: 'Modes' })).getAllByRole('link');
    expect(links.map((link) => link.getAttribute('href'))).toEqual(MODES.map((mode) => mode.path));
    expect(links.map((link) => link.textContent)).toEqual(['Home', 'Edit', 'Annotate', 'Organize', 'Sign', 'Protect']);
    expect(links.filter((link) => link.getAttribute('aria-current') === 'page').map((link) => link.textContent)).toEqual(['Sign']);
    expect(links.map((link) => link.tabIndex)).toEqual([-1, -1, -1, -1, 0, -1]);
    expect(screen.getByRole('banner')).toBeTruthy();
  });

  it('goes to a mode in the page on a plain click, and leaves a modified click to the browser', () => {
    const onNavigate = vi.fn();
    render(<ModeBar current="home" onNavigate={onNavigate} />);
    fireEvent.click(screen.getByRole('link', { name: 'Organize' }));
    expect(onNavigate).toHaveBeenCalledWith('/organize');
    fireEvent.click(screen.getByRole('link', { name: 'Edit' }), { ctrlKey: true });
    fireEvent.click(screen.getByRole('link', { name: 'Vitela, home' }));
    expect(onNavigate.mock.calls).toEqual([['/organize'], ['/']]);
  });

  it('moves the focus along the modes with the arrows, Home and End', () => {
    render(<ModeBar current="home" onNavigate={() => {}} />);
    const home = screen.getByRole('link', { name: 'Home' });
    home.focus();
    fireEvent.keyDown(home, { key: 'ArrowRight' });
    expect(document.activeElement).toBe(screen.getByRole('link', { name: 'Edit' }));
    fireEvent.keyDown(document.activeElement!, { key: 'End' });
    expect(document.activeElement).toBe(screen.getByRole('link', { name: 'Protect' }));
    fireEvent.keyDown(document.activeElement!, { key: 'ArrowRight' });
    expect(document.activeElement).toBe(home);
    expect(rovingIndex('ArrowLeft', 0, 6)).toBe(5);
    expect(rovingIndex('Tab', 0, 6)).toBeNull();
  });

  it('scrolls the current mode into the bar, so a phone that overflows it still shows where you are', () => {
    const scrolled: string[] = [];
    const scrollIntoView = vi.fn(function (this: HTMLElement) {
      scrolled.push(this.textContent ?? '');
    });
    Element.prototype.scrollIntoView = scrollIntoView;
    try {
      const { rerender } = render(<ModeBar current="protect" onNavigate={() => {}} />);
      expect(scrolled).toEqual(['Protect']);
      expect(scrollIntoView).toHaveBeenLastCalledWith({ block: 'nearest', inline: 'nearest' });
      rerender(<ModeBar current="edit" onNavigate={() => {}} />);
      expect(scrolled).toEqual(['Protect', 'Edit']);
    } finally {
      delete (Element.prototype as { scrollIntoView?: unknown }).scrollIntoView;
    }
  });

  it('speaks Spanish under a Spanish locale', () => {
    render(
      <LocaleProvider locale="es">
        <ModeBar current="home" onNavigate={() => {}} />
      </LocaleProvider>,
    );
    const links = within(screen.getByRole('navigation', { name: 'Modos' })).getAllByRole('link');
    expect(links.map((link) => link.textContent)).toEqual(['Inicio', 'Editar', 'Anotar', 'Organizar', 'Firmar', 'Proteger']);
  });
});
