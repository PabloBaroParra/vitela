import { describe, expect, it } from 'vitest';
import { certificatesInFile } from './certificateFile';

const ascii = (text: string) => new TextEncoder().encode(text);
const pem = (bytes: number[], label = 'CERTIFICATE') => {
  const body = btoa(String.fromCharCode(...bytes));
  return `-----BEGIN ${label}-----\n${body.slice(0, 4)}\n${body.slice(4)}\n-----END ${label}-----\n`;
};
const BROKEN = '-----BEGIN CERTIFICATE-----\n!!!\n-----END CERTIFICATE-----\n';

describe('certificatesInFile', () => {
  it('reads a DER certificate as it is', () => {
    const der = new Uint8Array([0x30, 0x03, 1, 2, 3]);
    expect(certificatesInFile(der)).toEqual({ certificates: [der], unreadable: 0 });
  });

  it('reads every certificate of a PEM bundle, its lines joined', () => {
    const file = ascii(`subject=CN=A\n${pem([0x30, 1, 2])}junk between\n${pem([0x30, 9, 8, 7, 6], 'X509 CERTIFICATE')}`);
    expect(certificatesInFile(file)).toEqual({
      certificates: [new Uint8Array([0x30, 1, 2]), new Uint8Array([0x30, 9, 8, 7, 6])],
      unreadable: 0,
    });
  });

  it('reads CRLF line ends', () => {
    expect(certificatesInFile(ascii(pem([0x30, 5, 5]).replace(/\n/g, '\r\n'))).certificates).toEqual([
      new Uint8Array([0x30, 5, 5]),
    ]);
  });

  it('counts the certificate blocks of a bundle it cannot decode', () => {
    expect(certificatesInFile(ascii(`${pem([0x30, 1])}${BROKEN}`))).toEqual({
      certificates: [new Uint8Array([0x30, 1])],
      unreadable: 1,
    });
  });

  it('finds nothing in a file that holds no certificate', () => {
    expect(certificatesInFile(ascii('hello'))).toEqual({ certificates: [], unreadable: 0 });
    expect(certificatesInFile(ascii('-----BEGIN PRIVATE KEY-----\nAAAA\n-----END PRIVATE KEY-----'))).toEqual({
      certificates: [],
      unreadable: 0,
    });
    expect(certificatesInFile(ascii(BROKEN))).toEqual({ certificates: [], unreadable: 1 });
    expect(certificatesInFile(new Uint8Array())).toEqual({ certificates: [], unreadable: 0 });
  });
});
