import { act, cleanup, fireEvent, render } from '@testing-library/react';
import { afterEach, describe, expect, it, vi } from 'vitest';
import { DrawToolbar } from './DrawToolbar';
import type { StrokeStyle } from '@vitela/core';
import { DEFAULT_STROKE } from './stroke';
import { PALETTE, type DrawTool } from './drawing';
import { DEFAULT_TEXT_STYLE } from './textBoxStyle';

afterEach(cleanup);

function toolbar(props: { tool?: DrawTool; allowed?: boolean; ready?: boolean; stroke?: StrokeStyle | null } = {}) {
  const onTool = vi.fn();
  const onColor = vi.fn();
  const onImage = vi.fn();
  const onStroke = vi.fn();
  const view = render(
    <DrawToolbar
      tool={props.tool ?? 'select'}
      onTool={onTool}
      color={PALETTE[0]!.color}
      recentColors={[]}
      onColor={onColor}
      stroke={props.stroke ?? null}
      onStroke={onStroke}
      textStyle={null}
      onTextStyle={vi.fn()}
      onInvalidSize={vi.fn()}
      onImage={onImage}
      allowed={props.allowed ?? true}
      ready={props.ready ?? true}
    />,
  );
  return { ...view, onTool, onColor, onImage, onStroke };
}

const TOOLS = ['Ink', 'Shape', 'Note', 'Free text'];
const png = () => new File([new Uint8Array([0x89])], 'logo.png', { type: 'image/png' });

describe('DrawToolbar', () => {
  it('is a toolbar whose pressed button is the armed tool', () => {
    const { getByRole } = toolbar({ tool: 'shape' });
    expect(getByRole('toolbar', { name: 'Draw' })).toBeTruthy();
    expect(getByRole('button', { name: 'Shape' }).getAttribute('aria-pressed')).toBe('true');
    expect(getByRole('button', { name: 'Select' }).getAttribute('aria-pressed')).toBe('false');
  });

  it('arms each tool and picks a colour', () => {
    const { getByRole, onTool, onColor } = toolbar();
    for (const name of ['Select', ...TOOLS]) fireEvent.click(getByRole('button', { name }));
    expect(onTool.mock.calls.map(([tool]) => tool)).toEqual(['select', 'ink', 'shape', 'note', 'freeText']);
    expect(getByRole('button', { name: 'Yellow' }).getAttribute('aria-pressed')).toBe('true');
    fireEvent.click(getByRole('button', { name: 'Blue' }));
    expect(onColor).toHaveBeenCalledWith(PALETTE.find(({ name }) => name === 'Blue')!.color);
  });

  it('offers the stroke only where there is one to draw, and hands its focus to Select when it goes', async () => {
    const props = { onTool: vi.fn(), color: PALETTE[0]!.color, recentColors: [], onColor: vi.fn(), onStroke: vi.fn(), textStyle: null, onTextStyle: vi.fn(), onInvalidSize: vi.fn(), onImage: vi.fn(), allowed: true, ready: true };
    const { getByLabelText, getByRole, queryByRole, rerender } = render(<DrawToolbar tool="select" stroke={null} {...props} />);
    expect(queryByRole('group', { name: 'Stroke' })).toBeNull();
    rerender(<DrawToolbar tool="ink" stroke={DEFAULT_STROKE} {...props} />);
    const width = getByLabelText('Stroke width');
    width.focus();
    await act(async () => {
      fireEvent.change(width, { target: { value: '6' } });
    });
    expect(props.onStroke).toHaveBeenCalledWith({ widthPt: 6 });
    rerender(<DrawToolbar tool="select" stroke={null} {...props} />);
    expect(document.activeElement).toBe(getByRole('button', { name: 'Select' }));
  });

  it('offers the look of the next text box where there is one, named, and changes it', () => {
    const onTextStyle = vi.fn();
    const props = { onTool: vi.fn(), color: PALETTE[4]!.color, recentColors: [], onColor: vi.fn(), stroke: null, onStroke: vi.fn(), onTextStyle, onInvalidSize: vi.fn(), onImage: vi.fn(), allowed: true, ready: true };
    const { getByRole, queryByRole, rerender } = render(<DrawToolbar tool="select" textStyle={null} {...props} />);
    expect(queryByRole('group', { name: 'Text' })).toBeNull();
    rerender(<DrawToolbar tool="freeText" textStyle={DEFAULT_TEXT_STYLE} {...props} />);
    expect(getByRole('group', { name: 'Text' })).toBeTruthy();
    fireEvent.click(getByRole('button', { name: 'Larger text' }));
    expect(onTextStyle).toHaveBeenCalledWith({ sizePt: 13 });
  });

  it('keeps the tools focusable but off while a step runs; Select still works', () => {
    const { getByRole, onTool } = toolbar({ ready: false });
    for (const name of TOOLS) {
      const button = getByRole('button', { name });
      expect(button).toHaveProperty('disabled', false);
      expect(button.getAttribute('aria-disabled')).toBe('true');
      fireEvent.click(button);
    }
    fireEvent.click(getByRole('button', { name: 'Select' }));
    expect(onTool.mock.calls).toEqual([['select']]);
  });

  it('explains why the tools are off when the PDF does not allow annotations', () => {
    const { getByRole, onTool } = toolbar({ allowed: false });
    for (const name of TOOLS) {
      const button = getByRole('button', { name });
      expect(button.getAttribute('aria-disabled')).toBe('true');
      const note = document.getElementById(button.getAttribute('aria-describedby')!);
      expect(note?.textContent).toBe(
        'This PDF does not allow annotations, so Ink, Shape, Note, Free text and Image are turned off.',
      );
      fireEvent.click(button);
    }
    expect(onTool).not.toHaveBeenCalled();
  });

  it('Image opens a PNG/JPEG picker and hands over the picked file; it is pressed while a stamp is armed', () => {
    const { getByRole, getByLabelText, onImage, rerender } = toolbar();
    const input = getByLabelText('Stamp image') as HTMLInputElement;
    expect(input.type).toBe('file');
    expect(input.accept).toBe('image/png,image/jpeg,.png,.jpg,.jpeg');
    const click = vi.spyOn(input, 'click');
    fireEvent.click(getByRole('button', { name: 'Image' }));
    expect(click).toHaveBeenCalledTimes(1);

    const file = png();
    fireEvent.change(input, { target: { files: [file] } });
    expect(onImage).toHaveBeenCalledWith(file);
    expect(getByRole('button', { name: 'Image' }).getAttribute('aria-pressed')).toBe('false');

    rerender(
      <DrawToolbar tool="stamp" onTool={vi.fn()} color={PALETTE[0]!.color} recentColors={[]} onColor={vi.fn()} stroke={null} onStroke={vi.fn()} textStyle={null} onTextStyle={vi.fn()} onInvalidSize={vi.fn()} onImage={onImage} allowed ready />,
    );
    expect(getByRole('button', { name: 'Image' }).getAttribute('aria-pressed')).toBe('true');
  });

  it('keeps Image off, described, and its picker shut while annotating is not possible', () => {
    for (const props of [{ allowed: false }, { ready: false }]) {
      const { getByRole, getByLabelText, unmount } = toolbar(props);
      const button = getByRole('button', { name: 'Image' });
      expect(button.getAttribute('aria-disabled')).toBe('true');
      if (props.allowed === false) expect(button.getAttribute('aria-describedby')).toBeTruthy();
      const input = getByLabelText('Stamp image') as HTMLInputElement;
      expect(input.disabled).toBe(true);
      const click = vi.spyOn(input, 'click');
      fireEvent.click(button);
      expect(click).not.toHaveBeenCalled();
      unmount();
    }
  });
});
