import { describe, expect, it } from 'vitest';
import { COLUMN_BOUNDS, DEFAULT_COLUMNS, clampWidth, parseColumns, widthForKey } from './sideColumns';

describe('side columns', () => {
  it('keeps a width within its column bounds', () => {
    expect(clampWidth('rail', 10)).toBe(COLUMN_BOUNDS.rail.min);
    expect(clampWidth('rail', 9999)).toBe(COLUMN_BOUNDS.rail.max);
    expect(clampWidth('tools', 300.4)).toBe(300);
  });

  it('reads a remembered layout, falling back per part on anything missing or malformed', () => {
    expect(parseColumns(null)).toEqual(DEFAULT_COLUMNS);
    expect(parseColumns('not json')).toEqual(DEFAULT_COLUMNS);
    expect(parseColumns('null')).toEqual(DEFAULT_COLUMNS);
    expect(parseColumns(JSON.stringify({ rail: { open: false, width: 5000 } }))).toEqual({
      rail: { open: false, width: COLUMN_BOUNDS.rail.max },
      tools: DEFAULT_COLUMNS.tools,
    });
    expect(parseColumns(JSON.stringify({ tools: { open: 'yes', width: 'wide' } }))).toEqual(DEFAULT_COLUMNS);
  });

  it('moves the handle edge with the arrows: the rail grows right, the tools panel left', () => {
    expect(widthForKey('rail', 200, 'ArrowRight')).toBe(216);
    expect(widthForKey('rail', 200, 'ArrowLeft')).toBe(184);
    expect(widthForKey('tools', 300, 'ArrowLeft')).toBe(316);
    expect(widthForKey('tools', 300, 'ArrowRight')).toBe(284);
    expect(widthForKey('tools', 300, 'Home')).toBe(COLUMN_BOUNDS.tools.min);
    expect(widthForKey('tools', 300, 'End')).toBe(COLUMN_BOUNDS.tools.max);
    expect(widthForKey('tools', 300, 'Enter')).toBeNull();
  });
});
