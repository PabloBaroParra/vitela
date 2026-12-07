import { cleanup, fireEvent, render } from '@testing-library/react';
import { afterEach, describe, expect, it, vi } from 'vitest';
import { LocaleProvider } from '@vitela/viewer';
import { UpdateBanner } from './UpdateBanner';

afterEach(cleanup);

describe('UpdateBanner', () => {
  it('offers to reload into the new version', () => {
    const onReload = vi.fn();
    const { getByRole } = render(<UpdateBanner held={false} onReload={onReload} />);
    expect(getByRole('status').textContent).toContain('A new version of Vitela is ready.');
    const reload = getByRole('button', { name: 'Reload' }) as HTMLButtonElement;
    expect(reload.disabled).toBe(false);
    fireEvent.click(reload);
    expect(onReload).toHaveBeenCalledTimes(1);
  });

  it('asks for a save first while there are unsaved changes, and cannot reload', () => {
    const onReload = vi.fn();
    const { getByRole } = render(<UpdateBanner held onReload={onReload} />);
    expect(getByRole('status').textContent).toContain('Save your changes to reload into it.');
    const reload = getByRole('button', { name: 'Reload' }) as HTMLButtonElement;
    expect(reload.disabled).toBe(true);
  });

  it('says another tab has unsaved changes when the reload was refused for them, and can retry', () => {
    const onReload = vi.fn();
    const { getByRole } = render(<UpdateBanner held={false} blocked onReload={onReload} />);
    expect(getByRole('status').textContent).toContain('Another Vitela tab has unsaved changes');
    const reload = getByRole('button', { name: 'Reload' }) as HTMLButtonElement;
    expect(reload.disabled).toBe(false);
    fireEvent.click(reload);
    expect(onReload).toHaveBeenCalledTimes(1);
  });

  it('speaks Spanish under a Spanish locale', () => {
    const { getByRole } = render(
      <LocaleProvider locale="es">
        <UpdateBanner held onReload={vi.fn()} />
      </LocaleProvider>,
    );
    expect(getByRole('status').textContent).toContain(
      'Hay una versión nueva de Vitela lista. Guarda tus cambios para recargar con ella.',
    );
    expect(getByRole('button', { name: 'Recargar' })).toBeTruthy();
  });
});
