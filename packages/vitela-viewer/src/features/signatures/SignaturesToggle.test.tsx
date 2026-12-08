// The signatures toggle is an icon named by its label and explained by a
// tooltip: the annotations row has no width left for another word.

import { createRef } from 'react';
import { cleanup, fireEvent, render, screen } from '@testing-library/react';
import { afterEach, describe, expect, it, vi } from 'vitest';
import { LocaleProvider } from '../../i18n/LocaleContext';
import { SignaturesToggle } from './SignaturesToggle';

afterEach(cleanup);

describe('SignaturesToggle', () => {
  it('is an icon named and titled Signatures, with no visible words', () => {
    const onToggle = vi.fn();
    render(<SignaturesToggle toggle={createRef()} panelId="p" shown={false} onToggle={onToggle} />);
    const button = screen.getByRole('button', { name: 'Signatures' });
    expect(button.getAttribute('title')).toBe('Signatures');
    expect(button.getAttribute('aria-expanded')).toBe('false');
    expect(button.textContent).toBe('');
    expect(button.querySelector('svg[aria-hidden="true"]')).not.toBeNull();
    fireEvent.click(button);
    expect(onToggle).toHaveBeenCalledOnce();
  });

  it('says Firmas in Spanish and points at the panel while it is shown', () => {
    render(
      <LocaleProvider locale="es">
        <SignaturesToggle toggle={createRef()} panelId="p" shown onToggle={() => {}} />
      </LocaleProvider>,
    );
    const button = screen.getByRole('button', { name: 'Firmas' });
    expect(button.getAttribute('title')).toBe('Firmas');
    expect(button.getAttribute('aria-controls')).toBe('p');
  });
});
