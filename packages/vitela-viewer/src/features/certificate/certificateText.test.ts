import { describe, expect, it } from 'vitest';
import { viewerCatalogs } from '../../i18n/catalog';
import { createTranslator } from '../../i18n/translate';
import { SIGNATURE_BOX, certificateStatus, signatureBox, signatureLines } from './certificateText';

const t = createTranslator(viewerCatalogs, 'en');
const es = createTranslator(viewerCatalogs, 'es');
const LETTER = { widthPt: 612, heightPt: 792, rotationDegrees: 0 };
const AT = new Date(2026, 11, 7, 10, 5);

describe('signatureBox', () => {
  it('puts the top-left corner at the click', () => {
    expect(signatureBox({ x: 100, y: 200 }, LETTER)).toEqual({ left: 100, top: 200, ...SIGNATURE_BOX });
  });

  it('keeps the box on the page near its edges', () => {
    expect(signatureBox({ x: 600, y: 780 }, LETTER)).toEqual({ left: 412, top: 732, ...SIGNATURE_BOX });
  });

  it('turns the box with a quarter-turned page, as it is drawn there', () => {
    const turned = signatureBox({ x: 10, y: 10 }, { ...LETTER, rotationDegrees: 90 });
    expect([turned.width, turned.height]).toEqual([SIGNATURE_BOX.height, SIGNATURE_BOX.width]);
  });
});

describe('signatureLines', () => {
  it('names the signer and the date, and leaves blank reason and location out', () => {
    const lines = signatureLines(t, 'en-US', { signerName: 'Ana', signedAt: AT, reason: ' ', location: '' });
    expect(lines).toHaveLength(2);
    expect(lines[0]).toBe('Digitally signed by Ana');
    expect(lines[1]).toMatch(/^Date: Dec 7, 2026, 10:05 AM$/);
  });

  it('adds the reason and location, trimmed', () => {
    const lines = signatureLines(t, 'en-US', { signerName: 'Ana', signedAt: AT, reason: ' Approved ', location: 'Madrid ' });
    expect(lines.slice(2)).toEqual(['Reason: Approved', 'Location: Madrid']);
  });

  it('keeps every line to plain spaces, which standard Helvetica can draw', () => {
    for (const locale of ['en-US', 'es', 'fr']) {
      const lines = signatureLines(t, locale, { signerName: 'Ana', signedAt: AT, reason: '', location: '' });
      expect(lines.join('\n')).not.toMatch(/[    ]/);
    }
  });

  it('speaks Spanish with a Spanish translator', () => {
    const lines = signatureLines(es, 'es', { signerName: 'Ana', signedAt: AT, reason: 'Conforme', location: 'Sevilla' });
    expect(lines[0]).toBe('Firmado digitalmente por Ana');
    expect(lines[1]).toMatch(/^Fecha: /);
    expect(lines.slice(2)).toEqual(['Motivo: Conforme', 'Lugar: Sevilla']);
  });
});

describe('certificateStatus', () => {
  it('says where the signed file went and that later changes are not covered', () => {
    expect(certificateStatus(t, { how: 'wrote', name: 'a.pdf' })).toBe(
      'Signed and saved a.pdf. Changes made from now on are not covered by the signature.',
    );
    expect(certificateStatus(t, { how: 'downloaded', name: 'a.pdf', fellBack: 'permission' })).toBe(
      'Signed and downloaded a.pdf. Changes made from now on are not covered by the signature.',
    );
  });

  it('says signing was cancelled', () => {
    expect(certificateStatus(t, { how: 'cancelled' })).toBe('Signing cancelled.');
    expect(certificateStatus(es, { how: 'cancelled' })).toBe('Firma cancelada.');
  });
});
