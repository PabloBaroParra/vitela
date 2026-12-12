import { describe, expect, it } from 'vitest';
import { addImages, isSupportedImage, moveImage, pdfNameFor, removeImage, type PickedImage } from './imageList';

const file = (name: string, type = '') => new File([new Uint8Array([1])], name, { type });

function names(list: readonly PickedImage[]): string[] {
  return list.map((image) => image.file.name);
}

describe('the image list', () => {
  it('takes JPEG and PNG by type or, when the browser gives none, by extension', () => {
    expect(isSupportedImage(file('a.png', 'image/png'))).toBe(true);
    expect(isSupportedImage(file('a.jpg', 'image/jpeg'))).toBe(true);
    expect(isSupportedImage(file('scan.JPEG'))).toBe(true);
    expect(isSupportedImage(file('photo.jpg'))).toBe(true);
    expect(isSupportedImage(file('a.webp', 'image/webp'))).toBe(false);
    expect(isSupportedImage(file('a.gif', 'image/gif'))).toBe(false);
    expect(isSupportedImage(file('notes.txt', 'text/plain'))).toBe(false);
    expect(isSupportedImage(file('a.heic'))).toBe(false);
  });

  it('appends the supported files in the order given, each with its own id, and reports the others', () => {
    const first = addImages([], [file('1.png', 'image/png')]);
    const { list, rejected } = addImages(first.list, [file('2.jpg', 'image/jpeg'), file('x.gif', 'image/gif'), file('3.png', 'image/png')]);
    expect(names(list)).toEqual(['1.png', '2.jpg', '3.png']);
    expect(new Set(list.map((image) => image.id)).size).toBe(3);
    expect(rejected.map((each) => each.name)).toEqual(['x.gif']);
    expect(first.rejected).toEqual([]);
  });

  it('moves an image one place up or down, and leaves the ends as they are', () => {
    const { list } = addImages([], [file('a.png'), file('b.png'), file('c.png')]);
    expect(names(moveImage(list, 2, -1))).toEqual(['a.png', 'c.png', 'b.png']);
    expect(names(moveImage(list, 0, 1))).toEqual(['b.png', 'a.png', 'c.png']);
    expect(moveImage(list, 0, -1)).toBe(list);
    expect(moveImage(list, 2, 1)).toBe(list);
  });

  it('removes one image', () => {
    const { list } = addImages([], [file('a.png'), file('b.png')]);
    expect(names(removeImage(list, 0))).toEqual(['b.png']);
  });

  it('names the PDF after the first image', () => {
    const { list } = addImages([], [file('holiday.photo.jpg'), file('b.png')]);
    expect(pdfNameFor(list)).toBe('holiday.photo.pdf');
    expect(pdfNameFor(addImages([], [file('.png')]).list)).toBe('images.pdf');
  });
});
