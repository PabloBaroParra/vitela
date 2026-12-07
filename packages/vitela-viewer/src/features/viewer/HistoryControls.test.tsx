import { cleanup, render, screen } from '@testing-library/react';
import { afterEach, describe, expect, it } from 'vitest';
import { LocaleProvider } from '../../i18n/LocaleContext';
import { HistoryControls } from './HistoryControls';

afterEach(cleanup);

describe('HistoryControls', () => {
  // Icons, not words: the toolbar row has no width for the longer Spanish
  // words (Deshacer, Rehacer). The name and the tooltip still say it.
  it('shows Undo and Redo as icons, named and explained by a tooltip', () => {
    render(<HistoryControls canUndo canRedo={false} onUndo={() => {}} onRedo={() => {}} />);
    const undo = screen.getByRole('button', { name: 'Undo' });
    const redo = screen.getByRole('button', { name: 'Redo' });
    expect(undo.textContent).toBe('');
    expect(undo.querySelector('svg')?.getAttribute('aria-hidden')).toBe('true');
    expect(undo.title).toBe('Undo');
    expect(redo.title).toBe('Redo');
    expect(redo.getAttribute('aria-disabled')).toBe('true');
  });

  it('names them in Spanish', () => {
    render(
      <LocaleProvider locale="es">
        <HistoryControls canUndo canRedo onUndo={() => {}} onRedo={() => {}} />
      </LocaleProvider>,
    );
    expect(screen.getByRole('toolbar', { name: 'Historial' })).toBeTruthy();
    expect(screen.getByRole('button', { name: 'Deshacer' }).title).toBe('Deshacer');
    expect(screen.getByRole('button', { name: 'Rehacer' }).title).toBe('Rehacer');
  });
});
