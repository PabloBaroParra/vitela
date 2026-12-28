// What a paste brings and where a pasted picture goes. Pure.
//
// The core sizes the picture as it does one picked or dropped
// (`stampPlacement`: the longest side two inches, turned with the page).
// This only moves that box: to the middle of what is seen of the page being
// read, kept on the page. Linux hangs the picture's corner from the middle of
// the page, which may be out of sight.

import type { PagePoint, PageRect, PageSize } from '@vitela/core';
import { isStampFile } from '../annotations/stamps';
import type { Rect } from '../viewer/layout';

/** Where a paste goes: the page being read, as it was at the press. */
export interface PasteSpot {
  readonly pageIndex: number;
  readonly pageKey: string;
  /** The middle of what is seen of the page, in drawn points. */
  readonly middle: PagePoint;
  readonly page: Pick<PageSize, 'widthPt' | 'heightPt'>;
}

/** How far a picture steps off one pasted before in the same place, in points. */
const STEP_PT = 10;

type PastedData = Pick<DataTransfer, 'files' | 'getData'> | null;

/** Where the tag that begins at `from` ends: a `>` in a quoted value is not its end. */
function tagEnd(html: string, from: number): number {
  let quote = '';
  for (let at = from; at < html.length; at++) {
    const char = html[at]!;
    if (quote) quote = char === quote ? '' : quote;
    else if (char === '"' || char === "'") quote = char;
    else if (char === '>') return at + 1;
  }
  return html.length;
}

/** What `html` says between its tags and comments. */
function wordsOf(html: string): string {
  let words = '';
  for (let at = 0; at < html.length; ) {
    const open = html.indexOf('<', at);
    if (open < 0) return words + html.slice(at);
    words += html.slice(at, open);
    const comment = html.startsWith('<!--', open) ? html.indexOf('-->', open) + 3 : 0;
    at = comment > 2 ? comment : tagEnd(html, open);
  }
  return words;
}

/**
 * Whether `html` is one image and no words: what copying an image from a web
 * page gives. Only read as text, never made into a page.
 */
function isOnlyImage(html: string): boolean {
  const body = html.slice(Math.max(0, html.search(/<body\b/i)));
  return body.split(/<img\b/i).length === 2 && wordsOf(body).replaceAll('&nbsp;', ' ').trim() === '';
}

/** Whether `line` is the file name `name`, its path or its `file://` address. */
function names(line: string, name: string): boolean {
  if (line === name) return true;
  if (/^file:\/\//i.test(line)) return line.endsWith(`/${encodeURIComponent(name)}`) || decoded(line).endsWith(`/${name}`);
  return /^(\/|~\/|[a-z]:\\|\\\\)/i.test(line) && (line.endsWith(`/${name}`) || line.endsWith(`\\${name}`));
}

/** `address` with its escapes read; as it is when they are not well formed. */
function decoded(address: string): string {
  try {
    return decodeURI(address);
  } catch {
    return address;
  }
}

/**
 * Whether what was copied is text, its files only a picture of it (Excel and
 * Word give both). An image from a web page is not, whatever text comes with
 * it, nor are files from a file manager, which gives their names or where
 * they are.
 */
function isText(data: NonNullable<PastedData>, files: readonly File[]): boolean {
  const html = data.getData('text/html').trim();
  if (html) return !isOnlyImage(html);
  const lines = data.getData('text/plain').split(/\r?\n/).map((line) => line.trim()).filter(Boolean);
  return !lines.every((line) => files.some(({ name }) => names(line, name)));
}

/** The file a paste adds: the first PNG or JPEG, else the first (refused as a picked one is); `null` with none, or with text. */
export function pastedFile(data: PastedData): File | null {
  const files = [...(data?.files ?? [])];
  if (!data || files.length === 0 || isText(data, files)) return null;
  return files.find(isStampFile) ?? files[0]!;
}

/** Whether a paste adds a picture, of whatever format. */
export function holdsPicture(data: PastedData): boolean {
  const file = pastedFile(data);
  return file !== null && (file.type.startsWith('image/') || isStampFile(file));
}

/** The middle of the part of the page at `slot` that is in `view` (both in CSS px), in points at `scale`. */
export function middleSeen(slot: Rect, view: Rect, scale: number): PagePoint {
  const middle = (start: number, length: number, from: number, room: number) =>
    (Math.max(start, from) + Math.min(start + length, from + room)) / 2 - start;
  return {
    x: middle(slot.left, slot.width, view.left, view.width) / scale,
    y: middle(slot.top, slot.height, view.top, view.height) / scale,
  };
}

/** Whether two boxes are one, but for rounding. */
export function sameBox(a: PageRect, b: PageRect): boolean {
  return (['left', 'top', 'width', 'height'] as const).every((side) => Math.abs(a[side] - b[side]) < 1);
}

/** `box` centred at `spot`, a step further for each of `there` (pasted before, still in place) it would hide. */
export function placedAt(box: PageRect, { middle, page }: PasteSpot, there: readonly PageRect[]): PageRect {
  const { width, height } = box;
  const kept = (left: number, top: number): PageRect => ({
    left: Math.max(0, Math.min(left, page.widthPt - width)),
    top: Math.max(0, Math.min(top, page.heightPt - height)),
    width,
    height,
  });
  const near = (a: number, aSide: number, b: number, bSide: number) => Math.abs(a + aSide / 2 - b - bSide / 2) < 1;
  const hides = ({ left, top }: PageRect) =>
    there.some((other) => near(left, width, other.left, other.width) && near(top, height, other.top, other.height));
  let rect = kept(middle.x - width / 2, middle.y - height / 2);
  // As many steps as there are pictures at most, so it ends in a corner too.
  for (let steps = 0; steps < there.length && hides(rect); steps++) rect = kept(rect.left + STEP_PT, rect.top + STEP_PT);
  return rect;
}
