// The part of the document's name that the files Compress, Extract, Flatten,
// Protect and Export summary make start with (the core names Split's and the
// images).
// Pure.

/** `Report.Pdf` -> `Report`; a name with nothing else in it is `document`. */
export function fileStem(name: string): string {
  return name.trim().replace(/\.pdf$/i, '').trim() || 'document';
}
