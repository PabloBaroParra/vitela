// The name typed in Save as, made one every file system takes. Pure.

/** Room for the browser's own " (1)" and ".crdownload" within the 255 bytes most file systems allow. */
const MAX_STEM_BYTES = 200;
/** Not allowed in a name on Windows, or on any system for `/`. */
const REFUSED = /[<>:"/\\|?*]/g;
/** Control characters, and the marks that reorder how a name reads. */
const INVISIBLE = /[\u0000-\u001f\u007f-\u009f\u200e\u200f\u202a-\u202e\u2066-\u2069]/g;
/** Names Windows keeps for devices, with any extension. */
const DEVICE = /^(con|prn|aux|nul|com\d|lpt\d)(\.|$)/i;

const trimEnds = (name: string) => name.replace(/^[\s.]+|[\s.]+$/g, '');

function cut(name: string, maxBytes: number): string {
  const encoder = new TextEncoder();
  let bytes = 0;
  let kept = '';
  for (const letter of name) {
    bytes += encoder.encode(letter).length;
    if (bytes > maxBytes) return kept;
    kept += letter;
  }
  return kept;
}

/** `typed` as a PDF's file name, ending in `.pdf` once; `null` when nothing of it is a name. */
export function pdfFileName(typed: string): string | null {
  const clean = typed.normalize('NFC').replace(INVISIBLE, '').replace(REFUSED, '-').trim();
  const stem = trimEnds(cut(trimEnds(clean.replace(/\.pdf$/i, '')), MAX_STEM_BYTES));
  if (!stem) return null;
  return `${DEVICE.test(stem) ? '_' : ''}${stem}.pdf`;
}
