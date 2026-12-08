// The signatures a document carries, across the worker boundary (T-279):
// core/pdf-wasm's `SignaturesRead` and `CertificateDescription` (wasm
// objects) become plain values, and the trust list crosses to the core as
// one buffer of DER certificates and their lengths.
//
// Every rule is the core's (pdf_sign::verify_signatures): the integrity
// check, the chain to a trusted certificate, the offline policy. This only
// renames `undefined` to `null` (wasm-bindgen's `None`, typed as present in
// its `.d.ts`, T-227) and frees what the core handed over.

import type {
  CertificateInfo,
  DocumentSignature,
  DocumentSignatures,
  SignatureProblem,
  SignatureStatus,
  SignerIdentity,
  SignerIdentityProblem,
  SigningTimeSource,
} from '../core/types.js';
import type { Owned } from './pageText.js';

/** core/pdf-wasm's `SignatureEntry`. */
export interface CoreSignatureEntry extends Owned {
  readonly fieldName: string;
  readonly pageIndex: number | null | undefined;
  readonly signerName: string | null | undefined;
  readonly reason: string | null | undefined;
  readonly location: string | null | undefined;
  readonly signedAt: number | null | undefined;
  readonly signedAtSource: string | null | undefined;
  readonly status: string;
  readonly problem: string | null | undefined;
  readonly unsupportedReason: string | null | undefined;
  readonly identity: string;
  readonly identityProblem: string | null | undefined;
  readonly signerCertificate: Uint8Array | null | undefined;
}

/** core/pdf-wasm's `SignaturesRead`. */
export interface CoreSignaturesRead extends Owned {
  readonly pendingEdits: boolean;
  readonly signatures: CoreSignatureEntry[];
}

/** core/pdf-wasm's `CertificateDescription`. */
export interface CoreCertificateDescription extends Owned {
  readonly commonName: string | null | undefined;
  readonly subject: string;
  readonly notAfter: number;
  readonly der: Uint8Array;
}

/** The certificates back to back, and each one's length: how the core takes a list of them. */
export function packCertificates(certificates: readonly Uint8Array[]): { der: Uint8Array; lengths: Uint32Array } {
  const lengths = Uint32Array.from(certificates, (certificate) => certificate.length);
  const der = new Uint8Array(lengths.reduce((total, length) => total + length, 0));
  let offset = 0;
  for (const certificate of certificates) {
    der.set(certificate, offset);
    offset += certificate.length;
  }
  return { der, lengths };
}

/** Copies the core's answer into plain values and frees it, entries included. */
export function documentSignatures(read: CoreSignaturesRead): DocumentSignatures {
  try {
    const entries = read.signatures;
    try {
      return { pendingEdits: read.pendingEdits, signatures: entries.map(documentSignature) };
    } finally {
      for (const entry of entries) entry.free();
    }
  } finally {
    read.free();
  }
}

function documentSignature(entry: CoreSignatureEntry): DocumentSignature {
  return {
    fieldName: entry.fieldName,
    pageIndex: entry.pageIndex ?? null,
    signerName: entry.signerName ?? null,
    reason: entry.reason ?? null,
    location: entry.location ?? null,
    signedAt: entry.signedAt ?? null,
    signedAtSource: (entry.signedAtSource as SigningTimeSource | undefined) ?? null,
    status: entry.status as SignatureStatus,
    problem: (entry.problem as SignatureProblem | undefined) ?? null,
    unsupportedReason: entry.unsupportedReason ?? null,
    identity: entry.identity as SignerIdentity,
    identityProblem: (entry.identityProblem as SignerIdentityProblem | undefined) ?? null,
    signerCertificate: entry.signerCertificate ?? null,
  };
}

/** Copies the core's description into a plain value and frees it; `null` for no certificate. */
export function certificateInfo(description: CoreCertificateDescription | null | undefined): CertificateInfo | null {
  if (!description) return null;
  try {
    return {
      commonName: description.commonName ?? null,
      subject: description.subject,
      notAfter: description.notAfter,
      der: description.der,
    };
  } finally {
    description.free();
  }
}
