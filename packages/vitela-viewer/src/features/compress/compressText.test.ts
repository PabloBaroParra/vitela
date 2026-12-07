import { describe, expect, it } from 'vitest';
import {
  compressedName,
  compressStatus,
  humanSize,
  percentSmaller,
  presetText,
  type CompressReport,
} from './compressText';
import { viewerCatalogs } from '../../i18n/catalog';
import { createTranslator } from '../../i18n/translate';

const t = createTranslator(viewerCatalogs, 'en');
const es = createTranslator(viewerCatalogs, 'es');

const report = (fields: Partial<CompressReport> = {}): CompressReport => ({
  beforeBytes: 2_400_000,
  afterBytes: 1_200_000,
  savedBytes: 1_200_000,
  reduced: true,
  refusals: [],
  ...fields,
});

describe('humanSize', () => {
  it('counts in powers of ten, as the other shells do', () => {
    expect(humanSize(t, 1)).toBe('1 byte');
    expect(humanSize(t, 999)).toBe('999 bytes');
    expect(humanSize(t, 1_000)).toBe('1 kB');
    expect(humanSize(t, 237_961)).toBe('238 kB');
    expect(humanSize(t, 1_000_000)).toBe('1.0 MB');
    expect(humanSize(t, 2_450_000)).toBe('2.5 MB');
  });

  it('writes a decimal comma in Spanish', () => {
    expect(humanSize(es, 2_450_000)).toBe('2,5 MB');
    expect(humanSize(es, 1)).toBe('1 byte');
  });
});

describe('percentSmaller', () => {
  it('truncates, so the number shown is one the file reached', () => {
    expect(percentSmaller(report({ beforeBytes: 1000, savedBytes: 497 }))).toBe(49);
    expect(percentSmaller(report({ beforeBytes: 0, savedBytes: 0 }))).toBe(0);
  });
});

describe('compressedName', () => {
  it('names the copy after the document, like Android', () => {
    expect(compressedName('report.pdf')).toBe('report-compressed.pdf');
    expect(compressedName('Scan.PDF')).toBe('Scan-compressed.pdf');
    expect(compressedName('notes')).toBe('notes-compressed.pdf');
    expect(compressedName('  ')).toBe('document-compressed.pdf');
  });
});

describe('presetText', () => {
  it('names every preset with the wording the other shells use', () => {
    expect(presetText(t, 'lossless').name).toBe('Lossless');
    expect(presetText(t, 'balanced').detail).toMatch(/150 DPI/);
    expect(presetText(t, 'small').detail).toMatch(/96 DPI/);
    expect(presetText(es, 'lossless').name).toBe('Sin pérdida');
  });
});

describe('compressStatus', () => {
  it('reports a reduction and where the copy went', () => {
    expect(compressStatus(t, { kind: 'reduced', report: report(), outcome: { how: 'downloaded', name: 'a-compressed.pdf', fellBack: null } })).toBe(
      '2.4 MB uncompressed → 1.2 MB compressed (50% smaller). Downloaded a-compressed.pdf.',
    );
    expect(compressStatus(t, { kind: 'reduced', report: report(), outcome: { how: 'delivered', name: 'a-compressed.pdf' } })).toBe(
      '2.4 MB uncompressed → 1.2 MB compressed (50% smaller). Saved a-compressed.pdf.',
    );
    expect(compressStatus(es, { kind: 'reduced', report: report(), outcome: { how: 'delivered', name: 'a-compressed.pdf' } })).toBe(
      '2,4 MB sin comprimir → 1,2 MB comprimido (50 % menos). Guardado a-compressed.pdf.',
    );
  });

  it('says nothing was written when nothing smaller came out', () => {
    expect(compressStatus(t, { kind: 'noGain', report: report({ afterBytes: 2_400_000, savedBytes: 0, reduced: false }) })).toBe(
      'Nothing to gain: this document compresses to the same 2.4 MB an uncompressed save writes, so no file was written.',
    );
  });

  it('adds what could not be done, in the core words', () => {
    const refused = report({
      afterBytes: 2_400_000,
      savedBytes: 0,
      reduced: false,
      refusals: [{ kind: 'other', message: 'one thing' }, { kind: 'other', message: 'another' }],
    });
    expect(compressStatus(t, { kind: 'noGain', report: refused })).toBe(
      'Nothing to gain: this document compresses to the same 2.4 MB an uncompressed save writes, so no file was written. Not everything could be done: one thing, another.',
    );
  });
});
