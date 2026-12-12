import { cleanup, fireEvent, render, screen, within } from '@testing-library/react';
import { afterEach, describe, expect, it, vi } from 'vitest';
import { createTranslator, LocaleProvider } from '@vitela/viewer';
import { appCatalogs } from '../../i18n/catalog';
import { ToolGrid } from './ToolGrid';
import { TOOLS } from './tools';

afterEach(cleanup);

const t = createTranslator(appCatalogs, 'en');

const cardNames = (listName = 'Tools') =>
  within(screen.getByRole('list', { name: listName }))
    .getAllByRole('link')
    .map((link) => link.querySelector('.tool-card__name')?.textContent);

describe('ToolGrid', () => {
  it('shows every tool as a tile linking to its path, in this page on a plain click', () => {
    const onNavigate = vi.fn();
    render(<ToolGrid onNavigate={onNavigate} />);
    expect(cardNames()).toEqual(TOOLS.map((tool) => t(tool.name)));
    const links = within(screen.getByRole('list', { name: 'Tools' })).getAllByRole('link');
    expect(links.map((link) => link.getAttribute('href'))).toEqual(TOOLS.map((tool) => tool.path));
    for (const link of links) expect(link.getAttribute('target')).toBeNull();
    fireEvent.click(links[1]!);
    expect(onNavigate).toHaveBeenCalledWith(TOOLS[1]!.path);
    // A modified click is the browser's: a new tab.
    fireEvent.click(links[1]!, { ctrlKey: true });
    expect(onNavigate).toHaveBeenCalledTimes(1);
    expect(document.querySelector('input')).toBeNull();
  });

  it('narrows the list to a category, and All restores it', () => {
    render(<ToolGrid />);
    fireEvent.click(screen.getByRole('button', { name: 'Security' }));
    expect(screen.getByRole('button', { name: 'Security' }).getAttribute('aria-pressed')).toBe('true');
    expect(screen.getByRole('button', { name: 'All' }).getAttribute('aria-pressed')).toBe('false');
    expect(cardNames()).toEqual(TOOLS.filter((tool) => tool.category === 'security').map((tool) => t(tool.name)));

    fireEvent.click(screen.getByRole('button', { name: 'All' }));
    expect(cardNames()).toHaveLength(TOOLS.length);
  });

  it('only offers categories that have tools', () => {
    render(<ToolGrid tools={TOOLS.filter((tool) => tool.category === 'edit')} />);
    const chips = within(screen.getByRole('group', { name: 'Filter tools by category' })).getAllByRole('button');
    expect(chips.map((chip) => chip.textContent)).toEqual(['All', 'Edit']);
  });

  it('marks a tool that is not on the web yet, and no other', () => {
    render(<ToolGrid tools={[TOOLS[0]!, { ...TOOLS[1]!, web: false }]} />);
    expect(screen.getAllByText('Coming soon')).toHaveLength(1);
    expect(screen.queryByText('Available')).toBeNull();
  });

  it('speaks Spanish under a Spanish locale', () => {
    render(
      <LocaleProvider locale="es">
        <ToolGrid />
      </LocaleProvider>,
    );
    expect(cardNames('Herramientas')).toContain('Unir PDF');
    expect(cardNames('Herramientas')).toContain('Organizar páginas');
    expect(screen.getByText('Combina varios PDF en un solo archivo, en el orden que elijas.')).toBeTruthy();
    const chips = within(screen.getByRole('group', { name: 'Filtrar herramientas por categoría' })).getAllByRole('button');
    expect(chips.map((chip) => chip.textContent)).toEqual([
      'Todas',
      'Ver',
      'Organizar',
      'Optimizar',
      'Editar',
      'Seguridad',
      'Convertir',
    ]);
    fireEvent.click(screen.getByRole('button', { name: 'Seguridad' }));
    expect(cardNames('Herramientas')).toEqual(['Firmar PDF', 'Proteger PDF', 'Desbloquear PDF']);
    fireEvent.click(screen.getByRole('button', { name: 'Convertir' }));
    expect(cardNames('Herramientas')).toEqual(['PDF a imagen', 'Imágenes a PDF']);
    expect(screen.queryByText('Próximamente')).toBeNull();
  });
});
