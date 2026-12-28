// Builds small, valid PDFs in memory for flows no committed fixture covers
// (the repo's fixtures have at most three pages, none rotated, none that
// withholds its text). Nothing is written to disk: the bytes go straight to
// the file input or the drop event.

import { createHash } from 'node:crypto';

export interface PageSpec {
  readonly widthPt: number;
  readonly heightPt: number;
  readonly rotate?: 0 | 90 | 180 | 270;
  /** Lines of text drawn under the band, top to bottom (see `lineBaseline`). */
  readonly lines?: readonly string[];
  /** A line of invisible text (as behind a scan), a line's gap under `lines`. */
  readonly hiddenLine?: string;
  /** Text annotations (sticky notes) the file itself carries. */
  readonly notes?: readonly NoteSpec[];
  /** Yellow `/Highlight` annotations the file itself carries, each left, bottom, right, top in PDF space. */
  readonly highlights?: readonly (readonly [number, number, number, number])[];
  /** Links to a web page the file itself carries, each left, bottom, right, top in PDF space. */
  readonly links?: readonly (readonly [number, number, number, number])[];
  /** AcroForm text fields on the page, in `/Fields` order after those of earlier pages. */
  readonly fields?: readonly TextFieldSpec[];
  /**
   * Images the page paints, each a 2 x 1 RGB XObject (`/Im1`, `/Im2`, …:
   * red then blue) drawn into its box: left, bottom, width, height in PDF
   * space.
   */
  readonly images?: readonly (readonly [number, number, number, number])[];
  /**
   * Images with a colour of its own in each corner, painted after `images` and
   * numbered on from them, each a 2 x 2 RGB XObject: red and blue over green
   * and yellow. Boxes as those of `images`.
   */
  readonly quartered?: readonly (readonly [number, number, number, number])[];
  /** Vector paths the page paints after its images, in PDF space (`PathSpec`). */
  readonly paths?: readonly PathSpec[];
}

/**
 * A vector path: a solid blue box (`re f`, left, bottom, width, height), or
 * a 2 pt blue rule (`m l S`, from x, y to x, y).
 */
export type PathSpec =
  | { readonly box: readonly [number, number, number, number] }
  | { readonly rule: readonly [number, number, number, number] };

function pathOperators(path: PathSpec): string {
  if ('box' in path) {
    const [x, y, w, h] = path.box;
    return `q 0 0 1 rg ${x} ${y} ${w} ${h} re f Q`;
  }
  const [x1, y1, x2, y2] = path.rule;
  return `q 0 0 1 RG 2 w ${x1} ${y1} m ${x2} ${y2} l S Q`;
}

/** A one-line AcroForm text field, drawn in Helvetica. */
export interface TextFieldSpec {
  /** `/T`. */
  readonly name: string;
  /** `/Rect`: left, bottom, right, top in PDF space. */
  readonly rect: readonly [number, number, number, number];
  /** `/V`. */
  readonly value: string;
}

export interface NoteSpec {
  /** `/Rect`: left, bottom, right, top in PDF space. */
  readonly rect: readonly [number, number, number, number];
  readonly contents: string;
  readonly author?: string;
  readonly date?: string;
  /** `/Subtype` (default: `Text`). */
  readonly subtype?: string;
  /** `/C`, each from 0 to 1. */
  readonly color?: readonly [number, number, number];
  /** The note this one answers (`/IRT`): its place among the page's notes, before this one. */
  readonly replyTo?: number;
  /** Grouped with the note it answers (`/RT /Group`) rather than a reply. */
  readonly grouped?: boolean;
  /** A review state of the note it answers rather than a reply. */
  readonly state?: 'Accepted' | 'Rejected' | 'Completed' | 'None';
  /** Its `/F` says Locked and LockedContents. */
  readonly locked?: boolean;
}

export interface PdfOptions {
  /**
   * Encrypts the document with the standard security handler (RC4, 128-bit,
   * revision 3) under `userPassword`, granting only `permissions` (the `/P`
   * value) to whoever opens it with that password.
   *
   * Non-empty on purpose: the core's open path does not yet read the
   * permissions of a document whose user password is empty (lopdf decrypts
   * it on load and drops `/Encrypt`), so such a document is treated as
   * unrestricted — a known core gap, see docs/batch-web.md (T-222).
   */
  readonly encrypt?: { readonly permissions: number; readonly userPassword: string };
  /** Names the font's encoding (WinAnsi), so `lines` may hold accented letters. */
  readonly accents?: boolean;
}

/** `/P` granting everything but bit 5, copying or extracting text. */
export const COPY_PROHIBITED = -4 & ~(1 << 4);

/** `/P` granting everything but bit 4, modifying the document's contents. */
export const MODIFY_PROHIBITED = -4 & ~(1 << 3);

/** Size of the `lines` text, in points. */
export const LINE_FONT_PT = 18;

/** The baseline of line `index` of `PageSpec.lines`, in PDF points from the bottom. */
export function lineBaseline(page: PageSpec, index: number): number {
  return page.heightPt - 160 - index * 30;
}

/**
 * One page per spec, each with a dark band and its number in Helvetica, so
 * every page has ink a test can look for, plus its `lines`.
 */
export function buildPdf(pages: readonly PageSpec[], options: PdfOptions = {}): Buffer {
  const objects: { body: string | Body; stream?: string }[] = [];
  // Object number n is objects[n - 1]. A stream's `body` is its dictionary's entries besides `/Length`.
  const add = (body: string | Body, stream?: string) => {
    objects.push({ body, stream });
    return objects.length;
  };
  // 1: catalog, 2: page tree, 3: font; each page's notes, then the page and its contents.
  add('<< /Type /Catalog /Pages 2 0 R >>');
  add(''); // the page tree, filled once the kids are known
  add(`<< /Type /Font /Subtype /Type1 /BaseFont /Helvetica ${options.accents ? '/Encoding /WinAnsiEncoding ' : ''}>>`);
  const kids: number[] = [];
  const fields: number[] = [];
  pages.forEach((page, index) => {
    const content = [
      '0.2 0.2 0.2 rg',
      `36 ${page.heightPt - 108} ${page.widthPt - 72} 72 re f`,
      `BT /F1 48 Tf 72 ${page.heightPt / 2} Td (Page ${index + 1}) Tj ET`,
      ...(page.lines ?? []).map(
        (line, row) => `BT /F1 ${LINE_FONT_PT} Tf 72 ${lineBaseline(page, row)} Td (${escape(line)}) Tj ET`,
      ),
      ...(page.hiddenLine ? [`q BT 3 Tr /F1 ${LINE_FONT_PT} Tf 72 ${lineBaseline(page, (page.lines?.length ?? 0) + 1)} Td (${escape(page.hiddenLine)}) Tj ET Q`] : []),
      ...[...(page.images ?? []), ...(page.quartered ?? [])].map(([x, y, w, h], at) => `q ${w} 0 0 ${h} ${x} ${y} cm /Im${at + 1} Do Q`),
      ...(page.paths ?? []).map(pathOperators),
    ].join('\n');
    const image = (rows: number, pixels: string) =>
      add(`/Type /XObject /Subtype /Image /Width 2 /Height ${rows} /ColorSpace /DeviceRGB /BitsPerComponent 8`, pixels);
    const images = [
      ...(page.images ?? []).map(() => image(1, '\xff\x00\x00\x00\x00\xff')),
      ...(page.quartered ?? []).map(() => image(2, '\xff\x00\x00\x00\x00\xff\x00\xff\x00\xff\xff\x00')),
    ];
    const xobjects = images.length ? ` /XObject << ${images.map((number, at) => `/Im${at + 1} ${number} 0 R`).join(' ')} >>` : '';
    const notes: number[] = [];
    for (const note of page.notes ?? []) {
      const parent = note.replyTo === undefined ? undefined : notes[note.replyTo];
      notes.push(add((text) => noteBody(note, text, parent)));
    }
    const pageFields = (page.fields ?? []).map((field) => add((text) => textFieldBody(field, text)));
    fields.push(...pageFields);
    const highlights = (page.highlights ?? []).map((rect) => add(highlightBody(rect)));
    const links = (page.links ?? []).map((rect) => add((text) => linkBody(rect, text)));
    const annots = [...notes, ...highlights, ...links, ...pageFields];
    const pageNumber = objects.length + 1;
    kids.push(pageNumber);
    add(
      `<< /Type /Page /Parent 2 0 R /MediaBox [0 0 ${page.widthPt} ${page.heightPt}]` +
        `${page.rotate ? ` /Rotate ${page.rotate}` : ''}` +
        `${annots.length ? ` /Annots [${annots.map((annot) => `${annot} 0 R`).join(' ')}]` : ''}` +
        ` /Resources << /Font << /F1 3 0 R >>${xobjects} >> /Contents ${pageNumber + 1} 0 R >>`,
    );
    add('', content);
  });
  if (fields.length) {
    objects[0] = {
      body: (text) =>
        `<< /Type /Catalog /Pages 2 0 R /AcroForm << /Fields [${fields.map((field) => `${field} 0 R`).join(' ')}]` +
        ` /DA ${text('/Helv 0 Tf 0 g')} /DR << /Font << /Helv 3 0 R >> >> >> >>`,
    };
  }
  objects[1] = { body: `<< /Type /Pages /Kids [${kids.map((kid) => `${kid} 0 R`).join(' ')}] /Count ${kids.length} >>` };

  const id = createHash('md5').update(`vitela-e2e ${pages.length}`).digest();
  const security = options.encrypt ? standardSecurity(options.encrypt, id) : null;
  const encryptRef = security ? add(security.dictionary) : null;

  let out = '%PDF-1.7\n';
  const offsets: number[] = [];
  objects.forEach(({ body, stream }, index) => {
    offsets.push(out.length);
    const number = index + 1;
    if (stream === undefined) {
      const text = (value: string) => {
        const data = Buffer.from(value, 'latin1');
        return `<${(security ? security.encrypt(number, data) : data).toString('hex')}>`;
      };
      out += `${number} 0 obj\n${typeof body === 'string' ? body : body(text)}\nendobj\n`;
      return;
    }
    let data: Buffer = Buffer.from(stream, 'latin1');
    if (security) data = security.encrypt(number, data);
    const entries = typeof body === 'string' && body ? `${body} ` : '';
    out += `${number} 0 obj\n<< ${entries}/Length ${data.length} >>\nstream\n${data.toString('latin1')}\nendstream\nendobj\n`;
  });
  const xref = out.length;
  out += `xref\n0 ${objects.length + 1}\n0000000000 65535 f \n`;
  out += offsets.map((offset) => `${String(offset).padStart(10, '0')} 00000 n \n`).join('');
  const hexId = id.toString('hex');
  out +=
    `trailer\n<< /Size ${objects.length + 1} /Root 1 0 R /ID [<${hexId}> <${hexId}>]` +
    `${encryptRef ? ` /Encrypt ${encryptRef} 0 R` : ''} >>\n` +
    `startxref\n${xref}\n%%EOF\n`;
  return Buffer.from(out, 'latin1');
}

/** An object with text strings: `text` writes one, under the object's key when the document is encrypted. */
type Body = (text: (value: string) => string) => string;

function noteBody(note: NoteSpec, text: (value: string) => string, parent: number | undefined): string {
  const { rect, contents, author, date, subtype = 'Text', color, grouped, state, locked } = note;
  return (
    `<< /Type /Annot /Subtype /${subtype} /Rect [${rect.join(' ')}] /Contents ${text(contents)}` +
    `${author ? ` /T ${text(author)}` : ''}${date ? ` /M ${text(date)}` : ''}` +
    `${color ? ` /C [${color.join(' ')}]` : ''}${parent ? ` /IRT ${parent} 0 R` : ''}${grouped ? ' /RT /Group' : ''}` +
    `${state ? ` /StateModel /Review /State /${state}` : ''}${locked ? ' /F 640' : ''} >>`
  );
}

function highlightBody([left, bottom, right, top]: readonly [number, number, number, number]): string {
  return (
    `<< /Type /Annot /Subtype /Highlight /F 4 /C [1 0.86 0] /Rect [${left} ${bottom} ${right} ${top}]` +
    ` /QuadPoints [${left} ${top} ${right} ${top} ${left} ${bottom} ${right} ${bottom}] >>`
  );
}

function linkBody(rect: readonly number[], text: (value: string) => string): string {
  return (
    `<< /Type /Annot /Subtype /Link /Border [0 0 0] /Rect [${rect.join(' ')}]` +
    ` /A << /S /URI /URI ${text('https://example.com/')} >> >>`
  );
}

function textFieldBody({ name, rect, value }: TextFieldSpec, text: (value: string) => string): string {
  return (
    `<< /Type /Annot /Subtype /Widget /FT /Tx /F 4 /T ${text(name)} /V ${text(value)}` +
    ` /Rect [${rect.join(' ')}] /DA ${text('/Helv 12 Tf 0 g')} >>`
  );
}

function escape(text: string): string {
  return text.replace(/[\\()]/g, (char) => `\\${char}`);
}

// ---- Standard security handler, RC4 128-bit, revision 3 (PDF 1.7 §7.6.3) ----

const PASSWORD_PADDING = Buffer.from('28BF4E5E4E758A4164004E56FFFA01082E2E00B6D0683E802F0CA9FE6453697A', 'hex');
const KEY_BYTES = 16;
/** Never typed by the tests: the owner password would lift the restriction. */
const OWNER_PASSWORD = 'vitela-e2e-owner';

function standardSecurity({ permissions, userPassword }: { permissions: number; userPassword: string }, id: Buffer) {
  const user = padded(userPassword);
  // Algorithm 3: the /O entry.
  let ownerKey = md5(padded(OWNER_PASSWORD));
  for (let i = 0; i < 50; i++) ownerKey = md5(ownerKey);
  let owner = rc4(ownerKey, user);
  for (let i = 1; i <= 19; i++) owner = rc4(xor(ownerKey, i), owner);
  // Algorithm 2: the file key.
  const p = Buffer.alloc(4);
  p.writeInt32LE(permissions);
  let key = md5(user, owner, p, id);
  for (let i = 0; i < 50; i++) key = md5(key.subarray(0, KEY_BYTES));
  key = key.subarray(0, KEY_BYTES);
  // Algorithm 5: the /U entry.
  let check = rc4(key, md5(PASSWORD_PADDING, id));
  for (let i = 1; i <= 19; i++) check = rc4(xor(key, i), check);
  const userEntry = Buffer.concat([check, Buffer.alloc(16)]);

  return {
    dictionary:
      `<< /Filter /Standard /V 2 /R 3 /Length 128 /P ${permissions}` +
      ` /O <${owner.toString('hex')}> /U <${userEntry.toString('hex')}> >>`,
    /** Algorithm 1: each object's data under its own key. */
    encrypt(objectNumber: number, data: Buffer): Buffer {
      const salt = Buffer.from([objectNumber & 0xff, (objectNumber >> 8) & 0xff, (objectNumber >> 16) & 0xff, 0, 0]);
      return rc4(md5(key, salt).subarray(0, Math.min(KEY_BYTES + 5, 16)), data);
    },
  };
}

function padded(password: string): Buffer {
  return Buffer.concat([Buffer.from(password, 'latin1'), PASSWORD_PADDING]).subarray(0, 32);
}

function md5(...parts: Buffer[]): Buffer {
  const hash = createHash('md5');
  for (const part of parts) hash.update(part);
  return hash.digest();
}

function xor(key: Buffer, value: number): Buffer {
  return Buffer.from(key.map((byte) => byte ^ value));
}

function rc4(key: Buffer, data: Buffer): Buffer {
  const s = Array.from({ length: 256 }, (_, i) => i);
  for (let i = 0, j = 0; i < 256; i++) {
    j = (j + s[i]! + key[i % key.length]!) & 0xff;
    [s[i], s[j]] = [s[j]!, s[i]!];
  }
  const out = Buffer.alloc(data.length);
  for (let n = 0, i = 0, j = 0; n < data.length; n++) {
    i = (i + 1) & 0xff;
    j = (j + s[i]!) & 0xff;
    [s[i], s[j]] = [s[j]!, s[i]!];
    out[n] = data[n]! ^ s[(s[i]! + s[j]!) & 0xff]!;
  }
  return out;
}
