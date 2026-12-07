import { cleanup, render, screen } from '@testing-library/react';
import { afterEach, describe, expect, it } from 'vitest';
import { LocaleProvider } from '@vitela/viewer';
import { ToolUnavailable } from './ToolUnavailable';
import { TOOLS } from './tools';

afterEach(cleanup);

const edit = TOOLS.find((tool) => tool.id === 'edit')!;

describe('ToolUnavailable', () => {
  it('names the tool and says it is coming to the web', () => {
    render(<ToolUnavailable tool={edit} />);
    expect(screen.getByRole('heading', { level: 2, name: 'Edit PDF' })).toBeTruthy();
    expect(screen.getByText('Coming to the web')).toBeTruthy();
    expect(screen.getByText(/already in the Vitela desktop and mobile apps/)).toBeTruthy();
  });

  it('offers no file input', () => {
    render(<ToolUnavailable tool={edit} />);
    expect(document.querySelector('input')).toBeNull();
    expect(screen.queryByLabelText('Open PDF')).toBeNull();
  });

  it('links to the viewer and back to all tools', () => {
    render(<ToolUnavailable tool={edit} />);
    expect(screen.getByRole('link', { name: 'Open the PDF viewer' }).getAttribute('href')).toBe('/view');
    expect(screen.getByRole('link', { name: 'See all tools' }).getAttribute('href')).toBe('/');
  });

  it('speaks Spanish under a Spanish locale', () => {
    render(
      <LocaleProvider locale="es">
        <ToolUnavailable tool={edit} />
      </LocaleProvider>,
    );
    expect(screen.getByRole('heading', { level: 2, name: 'Editar PDF' })).toBeTruthy();
    expect(screen.getByText('Pronto en la web')).toBeTruthy();
    expect(screen.getByText(/^Editar PDF ya está en las apps de Vitela/)).toBeTruthy();
    expect(screen.getByRole('link', { name: 'Abrir el visor de PDF' }).getAttribute('href')).toBe('/view');
    expect(screen.getByRole('link', { name: 'Ver todas las herramientas' }).getAttribute('href')).toBe('/');
  });
});
