import { describe, expect, it } from 'vitest';
import { dateShown, formatPdfDate } from './commentText';

describe('formatPdfDate', () => {
  it('shows the day and time the file states, in its own time zone', () => {
    expect(formatPdfDate("D:20240305143059+02'00'")).toBe('2024-03-05 14:30');
    expect(formatPdfDate('D:20240305143059Z')).toBe('2024-03-05 14:30');
    expect(formatPdfDate('20240305')).toBe('2024-03-05');
    expect(formatPdfDate("D:20240305143059+01'00")).toBe('2024-03-05 14:30');
    expect(formatPdfDate("D:20240305143059Z00'00'")).toBe('2024-03-05 14:30');
  });

  it('shows only the precision there is', () => {
    expect(formatPdfDate('D:2024')).toBe('2024');
    expect(formatPdfDate('D:202403')).toBe('2024-03');
    expect(formatPdfDate('D:2024030514')).toBe('2024-03-05');
  });

  it('leaves anything else as the file has it', () => {
    for (const raw of ['yesterday', 'D:20241399', 'D:20240305996000', '5/3/2024', '']) expect(formatPdfDate(raw)).toBe(raw);
  });
});

describe('dateShown', () => {
  it('is the one the file writes, not the full one it was read as', () => {
    expect(dateShown({ date: 'D:20240305000000Z', fileDate: 'D:20240305' })).toBe('2024-03-05');
    expect(dateShown({ date: 'D:20240101000000Z', fileDate: 'D:2024' })).toBe('2024');
    expect(dateShown({ date: null, fileDate: ' yesterday ' })).toBe('yesterday');
  });

  it('is the one there is where the file writes none, and nothing with neither', () => {
    expect(dateShown({ date: 'D:20240305143000Z', fileDate: null })).toBe('2024-03-05 14:30');
    expect(dateShown({ date: 'D:20240305143000Z' })).toBe('2024-03-05 14:30');
    expect(dateShown({ date: null, fileDate: null })).toBe('');
  });
});
