import { describe, expect, it } from 'vitest';
import type { ContentImage, ContentRun, PageContent, TextBlock } from '@vitela/core';
import { blockOf, readable, runsNamed, textAt, told } from './formatTargets';

const at = (top: number, height = 10) => ({ pageIndex: 0, pending: false, rect: { left: 0, top, width: 100, height } });
const run = (id: number, top: number, text = 'words'): ContentRun => ({ kind: 'run', id, ...at(top), fontName: 'F1', fontKind: 'standard14', text, editable: true });
const photo: ContentImage = { kind: 'image', id: 9, ...at(2, 4), inline: false };
const content: PageContent = { runs: [run(1, 0), run(2, 20), run(3, 100)], images: [photo], paths: [] };
const block = (runIds: number[], text = 'words') => ({ runIds, text }) as unknown as TextBlock;

describe('the text a press means', () => {
  it('is text alone, also under something else', () => {
    expect(textAt(content, { x: 50, y: 4 })?.id).toBe(1);
    expect(textAt(content, { x: 50, y: 60 })).toBeNull();
  });

  it('is all of its block', () => {
    const [first, , last] = content.runs;
    const blocks = [block([1, 2]), block([7])];
    expect(blockOf(content, blocks, first!).map(({ id }) => id)).toEqual([1, 2]);
    expect(blockOf(content, blocks, last!)).toEqual([last]);
    // A block of another read names what is not there.
    expect(blockOf(content, [block([1, 8])], first!)).toEqual([first]);
    expect(runsNamed(content, [2, 1]).map(({ id }) => id)).toEqual([2, 1]);
  });

  it('is told on one line, cut short, and none is of nothing', () => {
    expect(told(' First\nsecond ')).toBe('First second');
    expect(told('a'.repeat(90))).toBe(`${'a'.repeat(80)}…`);
    expect(readable([block([1]), block([2], ' \n')])).toHaveLength(1);
  });
});
