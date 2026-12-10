import { render } from '@testing-library/react';
import { describe, expect, it } from 'vitest';
import { Icon } from './Icon';

describe('Icon', () => {
  it('draws the shared icon in currentColor, hidden from assistive technology', () => {
    const { container } = render(<Icon name="panel-left" size={20} />);
    const svg = container.querySelector('svg')!;
    expect(svg.getAttribute('stroke')).toBe('currentColor');
    expect(svg.getAttribute('aria-hidden')).toBe('true');
    expect(svg.getAttribute('width')).toBe('20');
    expect(svg.querySelector('rect')?.getAttribute('rx')).toBe('2');
    expect(svg.querySelector('path')?.getAttribute('d')).toBe('M9 3.5v17');
  });
});
