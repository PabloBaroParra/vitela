// The images Images to PDF makes pages of, in page order: pure list rules
// the page (ImagesToPdf.tsx) applies. Only JPEG and PNG are taken, the two
// formats the core decodes (core/pdf-edit's `image` features); anything else
// is reported when it is picked, so it never reaches the list.

/** One picked image. `id` stays with it through moves, for React's keys and its thumbnail. */
export interface PickedImage {
  readonly id: number;
  readonly file: File;
}

const TYPES = new Set(['image/jpeg', 'image/png']);
const EXTENSIONS = /\.(jpe?g|png)$/i;

let nextId = 1;

/** Whether `file` is a JPEG or PNG: by its type, or by its extension when the browser gives no type. */
export function isSupportedImage(file: Pick<File, 'name' | 'type'>): boolean {
  return file.type === '' ? EXTENSIONS.test(file.name) : TYPES.has(file.type);
}

/** `files` appended after `list` in the order given; the ones that are not JPEG or PNG are left out and returned. */
export function addImages(
  list: readonly PickedImage[],
  files: readonly File[],
): { readonly list: readonly PickedImage[]; readonly rejected: readonly File[] } {
  const taken = files.filter(isSupportedImage).map((file) => ({ id: nextId++, file }));
  return { list: [...list, ...taken], rejected: files.filter((file) => !isSupportedImage(file)) };
}

/** The image at `index` moved one place (`delta` -1 up, 1 down); the same list when it cannot move. */
export function moveImage(list: readonly PickedImage[], index: number, delta: -1 | 1): readonly PickedImage[] {
  const to = index + delta;
  if (index < 0 || index >= list.length || to < 0 || to >= list.length) return list;
  const moved = [...list];
  [moved[index], moved[to]] = [moved[to]!, moved[index]!];
  return moved;
}

/** The list without the image at `index`; the same images otherwise, in the same order. */
export function removeImage(list: readonly PickedImage[], index: number): readonly PickedImage[] {
  return list.filter((_, at) => at !== index);
}

/** The new PDF's name: the first image's, as a PDF (`holiday.jpg` makes `holiday.pdf`). */
export function pdfNameFor(list: readonly PickedImage[]): string {
  const stem = list[0]?.file.name.replace(/\.[^.]*$/, '') ?? '';
  return `${stem || 'images'}.pdf`;
}
