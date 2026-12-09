// The certificates in a file the user imports into the trust list: PEM
// (one or several `CERTIFICATE` blocks, as .pem, .crt and .cer often are)
// or a single DER certificate (as .cer and .der often are). Whether each one
// really is a certificate is the core's to say (`describeCertificate`).
// Pure.

const PEM_BLOCK = /-----BEGIN (?:X509 |TRUSTED )?CERTIFICATE-----([\s\S]*?)-----END (?:X509 |TRUSTED )?CERTIFICATE-----/g;

/** A DER value starts with a SEQUENCE: what a DER certificate file starts with. */
const DER_SEQUENCE = 0x30;

/** What a file holds: its certificates, and the certificate blocks that did not decode. */
export interface FileCertificates {
  /** Each DER-encoded. */
  readonly certificates: Uint8Array[];
  /** PEM `CERTIFICATE` blocks whose body is not base64. */
  readonly unreadable: number;
}

/** Every certificate in `bytes`; none when it holds none. */
export function certificatesInFile(bytes: Uint8Array): FileCertificates {
  const text = new TextDecoder('latin1').decode(bytes);
  if (text.includes('-----BEGIN')) {
    const certificates: Uint8Array[] = [];
    let unreadable = 0;
    for (const [, body] of text.matchAll(PEM_BLOCK)) {
      const der = base64(body ?? '');
      if (der && der.length > 0) certificates.push(der);
      else unreadable += 1;
    }
    return { certificates, unreadable };
  }
  return { certificates: bytes[0] === DER_SEQUENCE ? [bytes] : [], unreadable: 0 };
}

function base64(text: string): Uint8Array | null {
  const clean = text.replace(/\s+/g, '');
  try {
    return Uint8Array.from(atob(clean), (character) => character.charCodeAt(0));
  } catch {
    return null;
  }
}
