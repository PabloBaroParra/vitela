import { describe, expect, it } from 'vitest';
import { pdfFileName } from './fileName';

describe('pdfFileName', () => {
  it('adds .pdf once, whatever its case', () => {
    expect(pdfFileName('report')).toBe('report.pdf');
    expect(pdfFileName('report.pdf')).toBe('report.pdf');
    expect(pdfFileName('report.PDF ')).toBe('report.pdf');
    expect(pdfFileName('v1.2')).toBe('v1.2.pdf');
  });

  it('keeps accents and ñ, composed as one letter', () => {
    expect(pdfFileName('Informe año ágil')).toBe('Informe año ágil.pdf');
    expect(pdfFileName('An\u0303o')).toBe('A\u00f1o.pdf');
  });

  it('replaces what a file system refuses, and drops what cannot be seen', () => {
    expect(pdfFileName('a/b\\c:d*e?f"g<h>i|j')).toBe('a-b-c-d-e-f-g-h-i-j.pdf');
    expect(pdfFileName('a\u0000b\u202Efdp.exe')).toBe('abfdp.exe.pdf');
  });

  it('drops the dots and spaces around a name, and has no name for nothing else', () => {
    expect(pdfFileName(' ..hidden. . ')).toBe('hidden.pdf');
    for (const nothing of ['', '   ', '.', '...', '.pdf', ' . .pdf']) expect(pdfFileName(nothing)).toBeNull();
  });

  it('steps aside from the names Windows keeps for devices', () => {
    expect(pdfFileName('CON')).toBe('_CON.pdf');
    expect(pdfFileName('lpt1.final')).toBe('_lpt1.final.pdf');
    expect(pdfFileName('console')).toBe('console.pdf');
  });

  it('cuts a very long name to what every file system takes, never through a letter', () => {
    const long = pdfFileName('ñ'.repeat(400))!;
    expect(new TextEncoder().encode(long).length).toBeLessThanOrEqual(204);
    expect(long).toMatch(/^ñ+\.pdf$/);
    expect(pdfFileName('😀'.repeat(200))).toMatch(/^(😀)+\.pdf$/u);
  });
});
