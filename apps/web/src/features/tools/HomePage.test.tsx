import { cleanup, render, screen } from '@testing-library/react';
import { afterEach, describe, expect, it } from 'vitest';
import { LocaleProvider } from '@vitela/viewer';
import { HomePage } from './HomePage';

afterEach(cleanup);

describe('HomePage', () => {
  it('reads in English by default', () => {
    render(<HomePage action={<button type="button">Open</button>} />);
    expect(screen.getByRole('heading', { level: 2, name: 'Work with PDFs, right in your browser' })).toBeTruthy();
    expect(screen.getByRole('heading', { level: 2, name: 'PDF tools' })).toBeTruthy();
    expect(screen.getByRole('heading', { level: 2, name: 'Your PDFs never leave your device' })).toBeTruthy();
    expect(screen.getByRole('link', { name: 'View on GitHub' })).toBeTruthy();
  });

  it('reads in Spanish under a Spanish locale', () => {
    render(
      <LocaleProvider locale="es">
        <HomePage action={<button type="button">Abrir</button>} />
      </LocaleProvider>,
    );
    expect(screen.getByRole('heading', { level: 2, name: 'Trabaja con PDF directamente en tu navegador' })).toBeTruthy();
    expect(screen.getByText('o suelta un PDF en cualquier parte de esta página')).toBeTruthy();
    expect(screen.getByRole('heading', { level: 2, name: 'Herramientas PDF' })).toBeTruthy();
    expect(screen.getByRole('list', { name: 'Herramientas' })).toBeTruthy();
    expect(screen.getByRole('heading', { level: 2, name: 'Tus PDF nunca salen de tu dispositivo' })).toBeTruthy();
    expect(screen.getByRole('heading', { level: 3, name: 'Código abierto' })).toBeTruthy();
    expect(screen.getByText('Vitela es código abierto, con licencia MIT o Apache-2.0.')).toBeTruthy();
    expect(screen.getByRole('link', { name: 'Ver en GitHub' })).toBeTruthy();
  });
});
