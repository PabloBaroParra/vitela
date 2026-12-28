import { describe, expect, it } from 'vitest';
import { holdsPicture, middleSeen, pastedFile, placedAt, type PasteSpot } from './pastedPicture';

const file = (name: string, type: string) => new File(['x'], name, { type });
const holding = (...files: File[]) => withText({}, ...files);
const withText = (texts: Record<string, string>, ...files: File[]) => ({ files, getData: (type: string) => texts[type] ?? '' }) as unknown as DataTransfer;
const png = file('image.png', 'image/png');
const webp = file('image.webp', 'image/webp');
const pdf = file('a.pdf', 'application/pdf');

describe('what a paste brings', () => {
  it('takes the first PNG or JPEG, else the first file, which is refused as a picked one is', () => {
    expect(pastedFile(holding(webp, png, file('b.jpg', 'image/jpeg')))).toBe(png);
    expect(pastedFile(holding(webp))).toBe(webp);
    expect(pastedFile(holding(pdf))).toBe(pdf);
  });

  it('takes nothing of a clipboard with text alone, or with nothing', () => {
    expect(pastedFile(holding())).toBeNull();
    expect(pastedFile(null)).toBeNull();
  });

  it('leaves text that brings a picture of itself, as Excel and Word copy it, to be text', () => {
    const cells = '<html><head><style>td { color: red }</style></head><body><table><tr><td>12</td></tr></table></body></html>';
    expect(pastedFile(withText({ 'text/plain': '12', 'text/html': cells }, png))).toBeNull();
    expect(pastedFile(withText({ 'text/plain': '12' }, png))).toBeNull();
    expect(pastedFile(withText({ 'text/html': '<p>Look: <img src="a.png"></p>' }, png))).toBeNull();
    expect(holdsPicture(withText({ 'text/plain': '12', 'text/html': cells }, png))).toBe(false);
  });

  it('takes an image copied from a web page, whose html is only the image', () => {
    const html = '<html><body><!--StartFragment--><img src="https://example.com/a.png" alt="A cat"/><!--EndFragment--></body></html>';
    expect(pastedFile(withText({ 'text/html': html }, png))).toBe(png);
    // Some browsers add its address as text.
    expect(pastedFile(withText({ 'text/html': html, 'text/plain': 'https://example.com/a.png' }, png))).toBe(png);
  });

  it('reads the html as browsers and Office write it', () => {
    const of = (html: string) => pastedFile(withText({ 'text/html': html }, png));
    const image = '<img src="data:image/png;base64,AA==">';
    for (const html of [
      `<meta charset='utf-8'>${image}`,
      `<HTML><HEAD><TITLE>Page</TITLE><style>p { color: red }</style></HEAD><BODY>\n<a href="/a"><IMG src='a.png' alt="x > y, it's"></a>&nbsp;</BODY></HTML>`,
      `<!-- it's --><!--StartFragment-->${image}<!--EndFragment-->`,
    ]) {
      expect(of(html), html).toBe(png);
    }
    for (const html of [`${image}${image}`, `${image}<p>Words</p>`, '<p></p>', '<p>a < b</p>', '<!-- never ended <p>Words</p>']) {
      expect(of(html), html).toBeNull();
    }
  });

  it('takes a file copied in a file manager, which gives its name as text', () => {
    expect(pastedFile(withText({ 'text/plain': 'image.webp\nimage.png' }, webp, png))).toBe(png);
    const photo = file('my photo.png', 'image/png');
    for (const path of ['/home/ana/my photo.png', 'file:///home/ana/my%20photo.png', 'C:\\Users\\ana\\my photo.png']) {
      expect(pastedFile(withText({ 'text/plain': path }, photo)), path).toBe(photo);
    }
    // Words that end as a path does are words.
    expect(pastedFile(withText({ 'text/plain': 'see a/my photo.png' }, photo))).toBeNull();
  });

  it('tells a picture from another file', () => {
    expect(holdsPicture(holding(webp))).toBe(true);
    expect(holdsPicture(holding(file('photo.JPG', '')))).toBe(true);
    expect(holdsPicture(holding(pdf))).toBe(false);
    expect(holdsPicture(null)).toBe(false);
  });
});

describe('where a pasted picture goes', () => {
  const spot: PasteSpot = { pageIndex: 0, pageKey: '0/0', middle: { x: 300, y: 400 }, page: { widthPt: 612, heightPt: 792 } };
  /** The core's box for an anchor at the middle. */
  const box = { left: 300, top: 400, width: 144, height: 72 };

  it('finds the middle of what is seen of the page, in points', () => {
    const slot = { left: 100, top: 16, width: 1224, height: 1584 };
    // From 200 px down the page to its foot, less than the view across.
    expect(middleSeen(slot, { left: 0, top: 216, width: 2000, height: 400 }, 2)).toEqual({ x: 306, y: 200 });
    // Scrolled past its left edge, its foot in view.
    expect(middleSeen(slot, { left: 300, top: 1400, width: 400, height: 1000 }, 2)).toEqual({ x: 200, y: 742 });
  });

  it('centres the core’s box there, wherever it hangs from', () => {
    expect(placedAt(box, spot, [])).toEqual({ left: 228, top: 364, width: 144, height: 72 });
    // On a page turned 90° the box hangs from its top-right corner.
    expect(placedAt({ ...box, left: 156 }, spot, [])).toEqual({ left: 228, top: 364, width: 144, height: 72 });
  });

  it('keeps it on the page, one larger than the page from its corner', () => {
    expect(placedAt(box, { ...spot, middle: { x: 5, y: 790 } }, [])).toMatchObject({ left: 0, top: 720 });
    expect(placedAt(box, { ...spot, page: { widthPt: 100, heightPt: 50 }, middle: { x: 50, y: 25 } }, [])).toMatchObject({ left: 0, top: 0 });
  });

  it('steps off the pictures pasted there before, which it would hide', () => {
    const first = { left: 228, top: 364, width: 144, height: 72 };
    const second = { ...first, left: 238, top: 374 };
    expect(placedAt(box, spot, [first])).toMatchObject({ left: 238, top: 374 });
    expect(placedAt(box, spot, [first, second])).toMatchObject({ left: 248, top: 384 });
    // The first was moved or taken back: its place is free.
    expect(placedAt(box, spot, [second])).toMatchObject({ left: 228, top: 364 });
  });

  it('ends at the corner of a page with no room to step', () => {
    const page = { widthPt: 100, heightPt: 50 };
    const full = { left: 0, top: 0, width: 144, height: 72 };
    expect(placedAt(box, { ...spot, page, middle: { x: 50, y: 25 } }, [full])).toEqual(full);
  });
});
