import { act, cleanup, fireEvent, render, within } from '@testing-library/react';
import { afterEach, describe, expect, it, vi } from 'vitest';
import { DEFAULT_STROKE } from './stroke';
import { StrokeControls } from './StrokeControls';

afterEach(cleanup);

const values = (select: HTMLElement) => within(select).getAllByRole('option').map((option) => option.textContent);

async function choose(select: HTMLElement, value: string) {
  await act(async () => {
    fireEvent.change(select, { target: { value } });
  });
}

describe('StrokeControls', () => {
  it('names a group of three choices and shows what the line has', () => {
    const { getByRole, getByLabelText } = render(
      <StrokeControls label="Stroke" stroke={{ widthPt: 4, opacityPercent: 50, dash: 'dashed' }} onChange={vi.fn()} />,
    );
    expect(getByRole('group', { name: 'Stroke' })).toBeTruthy();
    expect(getByLabelText('Stroke width')).toHaveProperty('value', '4');
    expect(getByLabelText('Opacity')).toHaveProperty('value', '50');
    expect(getByLabelText('Line style')).toHaveProperty('value', 'dashed');
    expect(values(getByLabelText('Stroke width'))).toEqual(['1 pt', '2 pt', '3 pt', '4 pt', '6 pt', '8 pt', '12 pt']);
    expect(values(getByLabelText('Opacity'))).toEqual(['10%', '25%', '50%', '75%', '90%', '100%']);
    expect(values(getByLabelText('Line style'))).toEqual(['Solid', 'Dashed', 'Dotted']);
  });

  it('asks for the one thing that was chosen', async () => {
    const onChange = vi.fn();
    const { getByLabelText } = render(<StrokeControls label="Stroke" stroke={DEFAULT_STROKE} onChange={onChange} />);
    await choose(getByLabelText('Stroke width'), '6');
    await choose(getByLabelText('Opacity'), '25');
    await choose(getByLabelText('Line style'), 'dotted');
    expect(onChange.mock.calls).toEqual([[{ widthPt: 6 }], [{ opacityPercent: 25 }], [{ dash: 'dotted' }]]);
  });

  it('offers a value that is no preset, so the line shows its own', () => {
    const { getByLabelText } = render(
      <StrokeControls label="Stroke" stroke={{ ...DEFAULT_STROKE, widthPt: 5 }} onChange={vi.fn()} />,
    );
    expect(getByLabelText('Stroke width')).toHaveProperty('value', '5');
  });

  it('shows a choice while it is on its way, and what the line has once it has ended', async () => {
    let end = () => {};
    const onChange = () => new Promise<void>((resolve) => (end = resolve));
    const { getByLabelText } = render(<StrokeControls label="Stroke" stroke={DEFAULT_STROKE} onChange={onChange} />);
    await choose(getByLabelText('Stroke width'), '8');
    expect(getByLabelText('Stroke width')).toHaveProperty('value', '8');
    // Refused: the line never changed.
    await act(async () => end());
    expect(getByLabelText('Stroke width')).toHaveProperty('value', '1');
  });
});
