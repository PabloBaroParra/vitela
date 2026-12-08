import { describe, expect, it } from 'vitest';
import { certificateInfo, documentSignatures, packCertificates, type CoreSignatureEntry } from './signatures';

function entry(overrides: Partial<CoreSignatureEntry> = {}): CoreSignatureEntry {
  return {
    fieldName: 'Signature1',
    pageIndex: 0,
    signerName: 'Ana Signer',
    reason: undefined,
    location: 'Madrid',
    signedAt: 1_700_000_000_000,
    signedAtSource: 'signer',
    status: 'valid',
    problem: undefined,
    unsupportedReason: undefined,
    identity: 'notTrusted',
    identityProblem: undefined,
    signerCertificate: new Uint8Array([0x30, 1]),
    free: () => {},
    ...overrides,
  };
}

describe('packCertificates', () => {
  it('lays the certificates back to back with their lengths', () => {
    const { der, lengths } = packCertificates([new Uint8Array([1, 2]), new Uint8Array([3])]);
    expect(Array.from(der)).toEqual([1, 2, 3]);
    expect(Array.from(lengths)).toEqual([2, 1]);
  });

  it('packs nothing into empty buffers', () => {
    const { der, lengths } = packCertificates([]);
    expect(der.length).toBe(0);
    expect(lengths.length).toBe(0);
  });
});

describe('documentSignatures', () => {
  it("copies the core's entries into plain values with absent ones as null, and frees them", () => {
    const freed: string[] = [];
    const read = {
      pendingEdits: true,
      signatures: [
        entry({ free: () => freed.push('a') }),
        entry({
          fieldName: 'Sig2',
          pageIndex: undefined,
          signerName: undefined,
          location: undefined,
          signedAt: undefined,
          signedAtSource: undefined,
          status: 'invalid',
          problem: 'digestMismatch',
          identity: 'unknown',
          signerCertificate: undefined,
          free: () => freed.push('b'),
        }),
        entry({
          fieldName: 'Sig3',
          status: 'unsupported',
          unsupportedReason: 'the digest algorithm 1.3.14.3.2.26 is not supported',
          identity: 'unknown',
          free: () => freed.push('c'),
        }),
        entry({
          fieldName: 'Sig4',
          identity: 'rejected',
          identityProblem: 'signerKeyUsage',
          free: () => freed.push('d'),
        }),
        entry({
          fieldName: 'Sig5',
          identity: 'rejected',
          identityProblem: 'policyMappingAnyPolicy',
          free: () => freed.push('e'),
        }),
      ],
      free: () => freed.push('read'),
    };

    expect(documentSignatures(read)).toEqual({
      pendingEdits: true,
      signatures: [
        {
          fieldName: 'Signature1',
          pageIndex: 0,
          signerName: 'Ana Signer',
          reason: null,
          location: 'Madrid',
          signedAt: 1_700_000_000_000,
          signedAtSource: 'signer',
          status: 'valid',
          problem: null,
          unsupportedReason: null,
          identity: 'notTrusted',
          identityProblem: null,
          signerCertificate: new Uint8Array([0x30, 1]),
        },
        {
          fieldName: 'Sig2',
          pageIndex: null,
          signerName: null,
          reason: null,
          location: null,
          signedAt: null,
          signedAtSource: null,
          status: 'invalid',
          problem: 'digestMismatch',
          unsupportedReason: null,
          identity: 'unknown',
          identityProblem: null,
          signerCertificate: null,
        },
        {
          fieldName: 'Sig3',
          pageIndex: 0,
          signerName: 'Ana Signer',
          reason: null,
          location: 'Madrid',
          signedAt: 1_700_000_000_000,
          signedAtSource: 'signer',
          status: 'unsupported',
          problem: null,
          unsupportedReason: 'the digest algorithm 1.3.14.3.2.26 is not supported',
          identity: 'unknown',
          identityProblem: null,
          signerCertificate: new Uint8Array([0x30, 1]),
        },
        {
          fieldName: 'Sig4',
          pageIndex: 0,
          signerName: 'Ana Signer',
          reason: null,
          location: 'Madrid',
          signedAt: 1_700_000_000_000,
          signedAtSource: 'signer',
          status: 'valid',
          problem: null,
          unsupportedReason: null,
          identity: 'rejected',
          identityProblem: 'signerKeyUsage',
          signerCertificate: new Uint8Array([0x30, 1]),
        },
        {
          fieldName: 'Sig5',
          pageIndex: 0,
          signerName: 'Ana Signer',
          reason: null,
          location: 'Madrid',
          signedAt: 1_700_000_000_000,
          signedAtSource: 'signer',
          status: 'valid',
          problem: null,
          unsupportedReason: null,
          identity: 'rejected',
          identityProblem: 'policyMappingAnyPolicy',
          signerCertificate: new Uint8Array([0x30, 1]),
        },
      ],
    });
    expect(freed.sort()).toEqual(['a', 'b', 'c', 'd', 'e', 'read']);
  });
});

describe('certificateInfo', () => {
  it('describes a certificate and frees the entry', () => {
    const freed: string[] = [];
    const info = certificateInfo({
      commonName: undefined,
      subject: 'O=Vitela',
      notAfter: 2_000,
      der: new Uint8Array([9]),
      free: () => freed.push('cert'),
    });
    expect(info).toEqual({ commonName: null, subject: 'O=Vitela', notAfter: 2_000, der: new Uint8Array([9]) });
    expect(freed).toEqual(['cert']);
  });

  it('is null for something that is not a certificate', () => {
    expect(certificateInfo(undefined)).toBeNull();
  });
});
