import { cleanup, render, screen } from '@testing-library/react';
import { afterEach, describe, expect, it } from 'vitest';
import { LocaleProvider } from '@vitela/viewer';
import { HomePage } from './HomePage';

afterEach(cleanup);

describe('HomePage', () => {
  it('reads in English by default: header, drop zone, tools, shortcuts, footer', () => {
    render(<HomePage action={<button type="button">Open</button>} />);
    expect(screen.getByRole('heading', { level: 1, name: 'Work with PDFs, right in your browser' })).toBeTruthy();
    expect(screen.getByText('Drop a PDF here')).toBeTruthy();
    expect(screen.getByRole('heading', { level: 2, name: 'Tools' })).toBeTruthy();
    expect(screen.getByRole('heading', { level: 2, name: 'Get the app' })).toBeTruthy();
    expect(screen.getByRole('link', { name: 'Get it from the Microsoft Store' }).getAttribute('href')).toBe(
      'https://apps.microsoft.com/detail/9n5cxsh1t5dm',
    );
    expect(screen.getByText(/install\.sh \| sh$/)).toBeTruthy();
    expect(screen.getByText('Closed beta on Google Play')).toBeTruthy();
    expect(screen.getByRole('heading', { level: 2, name: 'Keyboard shortcuts' })).toBeTruthy();
    expect(screen.getByText(/Your files never leave your device/)).toBeTruthy();
    expect(screen.getByText(/^Vitela /)).toBeTruthy();
    expect(screen.getByRole('link', { name: 'Source code' })).toBeTruthy();
    expect(screen.queryByText('Open documents stay open while you are on Home.')).toBeNull();
  });

  it('says the drop zone takes a dragged file, and that open documents stay open', () => {
    render(<HomePage action={<button type="button">Open</button>} dragging documentsOpen />);
    expect(screen.getByText('Drop the PDF to open it')).toBeTruthy();
    expect(screen.getByText('Open documents stay open while you are on Home.')).toBeTruthy();
  });

  it('reads in Spanish under a Spanish locale', () => {
    render(
      <LocaleProvider locale="es">
        <HomePage action={<button type="button">Abrir</button>} />
      </LocaleProvider>,
    );
    expect(screen.getByRole('heading', { level: 1, name: 'Trabaja con PDF directamente en tu navegador' })).toBeTruthy();
    expect(screen.getByText('Suelta un PDF aquí')).toBeTruthy();
    expect(screen.getByRole('heading', { level: 2, name: 'Herramientas' })).toBeTruthy();
    expect(screen.getByRole('list', { name: 'Herramientas' })).toBeTruthy();
    expect(screen.getByRole('heading', { level: 2, name: 'Instala la app' })).toBeTruthy();
    expect(screen.getByText('Beta cerrada en Google Play')).toBeTruthy();
    expect(screen.getByRole('heading', { level: 2, name: 'Atajos de teclado' })).toBeTruthy();
    expect(screen.getByText(/Tus archivos nunca salen de tu dispositivo/)).toBeTruthy();
    expect(screen.getByRole('link', { name: 'Código fuente' })).toBeTruthy();
  });
});
