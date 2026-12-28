import { cleanup, fireEvent, render, screen } from '@testing-library/react';
import { afterEach, describe, expect, it, vi } from 'vitest';
import { LocaleProvider } from '../../i18n/LocaleContext';
import { ZoomControls } from './ZoomControls';
import type { Fit } from './zoom';

afterEach(cleanup);

function setup(zoom = 1, fit: Fit | null = null, locale: 'en' | 'es' = 'en') {
  const spies = { onZoomIn: vi.fn(), onZoomOut: vi.fn(), onFit: vi.fn(), onZoom: vi.fn(), onGo: vi.fn(), onLeavePage: vi.fn(), onPageRefused: vi.fn() };
  render(
    <LocaleProvider locale={locale}>
      <ZoomControls zoom={zoom} fit={fit} page={1} pageCount={2} {...spies} />
    </LocaleProvider>,
  );
  return spies;
}
const level = () => screen.getByRole('button', { name: /^Zoom level/ });

describe('ZoomControls', () => {
  it('shows the zoom on the button of its menu, and says a change of it', () => {
    setup(1.1);
    expect(level().textContent).toBe('110%');
    expect(level().getAttribute('aria-label')).toBe('Zoom level: 110%');
    expect(screen.getByRole('status').textContent).toBe('Zoom 110%');
  });

  it('offers the fits and the presets, the one in use checked', () => {
    setup(0.67, 'page');
    fireEvent.click(level());
    const items = screen.getAllByRole('menuitemradio');
    expect(items.map((item) => item.getAttribute('aria-checked'))).toEqual(['false', 'true', ...Array(7).fill('false')]);
    expect(screen.getByRole('menuitemradio', { name: 'Fit page' })).toBe(items[1]);
    expect(screen.getByRole('menuitemradio', { name: '100%' }).getAttribute('aria-keyshortcuts')).toBe('Control+0');
  });

  it('checks 100% when that is the zoom, and not while a fit happens to be 100%', () => {
    setup(1);
    fireEvent.click(level());
    expect(screen.getByRole('menuitemradio', { name: '100%' }).getAttribute('aria-checked')).toBe('true');
    cleanup();
    setup(1, 'width');
    fireEvent.click(level());
    expect(screen.getByRole('menuitemradio', { name: '100%' }).getAttribute('aria-checked')).toBe('false');
  });

  it('chooses from the keyboard and gives the focus back to its button', () => {
    const { onFit, onZoom } = setup();
    fireEvent.keyDown(level(), { key: 'ArrowDown' });
    fireEvent.keyDown(document.activeElement!, { key: 'ArrowDown' });
    fireEvent.keyDown(document.activeElement!, { key: 'Enter' });
    expect(onFit).toHaveBeenCalledWith('page');
    expect(document.activeElement).toBe(level());
    fireEvent.keyDown(level(), { key: 'Enter' });
    fireEvent.click(screen.getByRole('menuitemradio', { name: '100%' }));
    expect(onZoom).toHaveBeenCalledWith(1);
  });

  it('closes on a second press of its button', () => {
    setup();
    fireEvent.click(level(), { detail: 1 });
    expect(screen.queryByRole('menu')).not.toBeNull();
    fireEvent.pointerDown(level());
    fireEvent.click(level(), { detail: 1 });
    expect(screen.queryByRole('menu')).toBeNull();
    fireEvent.pointerDown(level());
    fireEvent.click(level(), { detail: 1 });
    expect(screen.queryByRole('menu')).not.toBeNull();
  });

  it('turns Zoom in off at the maximum without dropping the focus', () => {
    const { onZoomIn } = setup(4);
    const button = screen.getByRole('button', { name: 'Zoom in' }) as HTMLButtonElement;
    expect(button.getAttribute('aria-disabled')).toBe('true');
    expect(button.disabled).toBe(false);
    fireEvent.click(button);
    expect(onZoomIn).not.toHaveBeenCalled();
  });

  it('speaks Spanish', () => {
    setup(1, null, 'es');
    fireEvent.click(screen.getByRole('button', { name: 'Nivel de zoom: 100%' }));
    expect(screen.getByRole('menuitemradio', { name: 'Ajustar página' })).toBeTruthy();
    expect(screen.getByRole('textbox', { name: 'Ir a la página' })).toBeTruthy();
  });
});
