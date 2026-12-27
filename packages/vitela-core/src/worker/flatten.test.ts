import { describe, expect, it } from 'vitest';
import { flattenedDocument, type CoreFlattenedDocument } from './flatten.js';

function flattened(log: string[], fields: Partial<CoreFlattenedDocument> = {}): CoreFlattenedDocument {
  return {
    flattened: 3,
    keptWithoutAppearance: 1,
    keptHidden: 2,
    signed: true,
    takeBytes: () => new Uint8Array([37, 80, 68, 70]),
    free: () => log.push('freed'),
    ...fields,
  };
}

describe('flattenedDocument', () => {
  it('copies the report and the bytes, and frees the wasm object', () => {
    const log: string[] = [];
    expect(flattenedDocument(flattened(log))).toEqual({
      bytes: new Uint8Array([37, 80, 68, 70]),
      flattened: 3,
      keptWithoutAppearance: 1,
      keptHidden: 2,
      signed: true,
    });
    expect(log).toEqual(['freed']);
  });

  it('frees the wasm object even when its bytes cannot be read', () => {
    const log: string[] = [];
    const failing = flattened(log, {
      takeBytes: () => {
        throw new Error('out of memory');
      },
    });
    expect(() => flattenedDocument(failing)).toThrow('out of memory');
    expect(log).toEqual(['freed']);
  });
});
