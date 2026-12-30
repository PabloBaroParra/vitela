import { IMAGES_TO_PDF_INPUT_LIMIT_BYTES } from '../core/types.js';
import { imagesToPdf } from './imagesToPdf.js';
import { describe, expect, it } from 'vitest';
import { documentEngine, type CoreEdits, type CoreEngine, type CoreFunctions } from './documentEngine.js';
import type { CoreAnnotation, CoreFreeTextLines } from './annotations.js';
import type { CoreFormField } from './forms.js';
import type { CoreGeometry, CorePageCharacters } from './pageText.js';

/** A fake core layout: one line per word, at 12 pt. */
function fakeLayout(contents: string, free: () => void = () => {}): CoreFreeTextLines {
  const texts = contents.split(' ').filter(Boolean);
  return {
    fontSizePt: 12,
    texts,
    xs: new Float64Array(texts.map(() => 2)),
    baselines: new Float64Array(texts.map((_, i) => 11 + i * 14)),
    overflow: false,
    free,
  };
}

/** The core's free functions besides placement. */
const annotationFunctions = {
  freeTextLayout: (contents: string) => {
    if (/[^\x20-\x7e]/.test(contents)) {
      const error = new Error(`'${contents}' cannot be shown in this font (WinAnsi)`);
      error.name = 'EncodingGap';
      throw error;
    }
    return fakeLayout(contents);
  },
  // A 2:1 image: 144 x 72 pt with its top-left at the anchor.
  stampPlacement: (_image: Uint8Array, x: number, y: number) => new Float64Array([x, y - 72, 144, 72]),
  // A certificate is anything starting with 0x30; its common name is its length.
  describeCertificate: (der: Uint8Array) =>
    der[0] === 0x30
      ? { commonName: `CN ${der.length}`, subject: 'CN=x', notAfter: 5_000, der, free: () => {} }
      : undefined,
  compressPresets: () => ['lossless', 'balanced', 'small'],
  watermarkDefaults: () => ({
    fontSize: 60,
    textOpacity: 0.3,
    textRotationDegrees: 45,
    textBehind: false,
    pictureScale: 0.5,
    pictureOpacity: 0.3,
    pictureRotationDegrees: 0,
    pictureBehind: true,
    free: () => {},
  }),
  imageExportFormats: () => ['png', 'jpeg', 'gif'],
  parsePageSelection: (input: string, total: number) => {
    if (input === 'bad') throw named('InvalidPageSelection', 'Page selection is not valid');
    return new Uint32Array([0, total - 1]);
  },
  pageImageFileName: (name: string, index: number, total: number, format: string) =>
    `${name}#${index + 1}of${total}.${format}`,
  // A PDF of the image count and options; an image starting with 0 is
  // unreadable, one starting with 9 too large for the budget.
  imagesToPdf: (images: Uint8Array[], pageSize: string, margin: string) => {
    if (pageSize === 'bad') throw named('UnsupportedOperation', `'bad' is not a page size for images`);
    const unreadable = images.findIndex((image) => image[0] === 0);
    const tooLarge = images.some((image) => image[0] === 9);
    const bytes = new TextEncoder().encode(`${images.length}:${pageSize}:${margin}`);
    return {
      unreadableIndex: unreadable < 0 ? undefined : unreadable,
      reason: unreadable < 0 ? undefined : 'not an image',
      tooLarge,
      takeBytes: () => (unreadable < 0 ? bytes : new Uint8Array(0)),
      free: () => {},
    };
  },
  planSplit: (cuts: string, total: number, name: string) => {
    if (cuts === 'bad') throw named('InvalidPageSelection', 'Split position is not valid');
    // One cut after the first page, whatever was typed.
    return [
      { first: 0, last: 0, fileName: `${name}#1`, free: () => {} },
      { first: 1, last: total - 1, fileName: `${name}#2`, free: () => {} },
    ];
  },
};

/** Placement that only marks its output, so a test sees it was applied. */
const geometry: CoreFunctions = {
  placeRects: (rects) => rects.map((value) => value + 1000),
  pointToPdf: (x, y) => new Float32Array([x, y]),
  ...annotationFunctions,
};

/**
 * Placement that flips y like an upright page does (PDF space has its origin
 * bottom-left, the drawn page top-left): what annotation geometry is tested
 * against. Turns are the core's and are tested against the real one.
 */
const flipping: CoreGeometry = {
  placeRects: (rects, _width, height) => {
    const placed = new Float32Array(rects.length);
    for (let i = 0; i + 3 < rects.length; i += 4) {
      placed.set([rects[i]!, height - rects[i + 1]! - rects[i + 3]!, rects[i + 2]!, rects[i + 3]!], i);
    }
    return placed;
  },
  pointToPdf: (x, y, _width, height) => new Float32Array([x, height - y]),
};
const upright: CoreFunctions = { ...flipping, ...annotationFunctions };

/** One fake page: its identity, size and the PDF it came from (0: the opened one). */
interface FakePage {
  readonly id: number;
  readonly widthPt: number;
  readonly rotationDegrees: number;
  readonly source?: number;
}

/** One fake annotation, on the page with id `pageId`, its geometry as the core got it. */
interface FakeAnnotation {
  readonly id: number;
  readonly pageId: number;
  readonly kind: string;
  readonly rect: number[];
  readonly points: number[];
  readonly color: number | undefined;
  /** Width, opacity and dash; only for a shape and ink. */
  readonly stroke?: readonly [number, number, string];
  /** Font and size; only for a text box. */
  readonly text?: readonly [string, number];
  readonly contents: string;
}

/** What a fake `EditCommand` carries; the real one is an opaque wasm object. */
type FakeEdit =
  | { kind: 'move'; from: number; count: number; to: number; free(): void }
  | { kind: 'rotate'; from: number; count: number; delta: number; free(): void }
  | { kind: 'remove'; from: number; count: number; free(): void }
  | { kind: 'insertBlank'; index: number; landscape: boolean; free(): void }
  | { kind: 'annotation'; op: string; args: unknown[]; free(): void }
  | { kind: 'fill'; op: string; id: number; value: unknown; free(): void }
  | { kind: 'authoring'; op: string; args: unknown[]; free(): void }
  | { kind: 'metadata'; keys: (string | undefined)[]; free(): void }
  | { kind: 'watermark'; op: string; args: unknown[]; free(): void }
  | { kind: 'textRun'; op: string; args: unknown[]; free(): void }
  | { kind: 'textBlock'; op: string; args: unknown[]; free(): void }
  | { kind: 'image'; op: string; args: unknown[]; free(): void }
  | { kind: 'path'; op: string; args: unknown[]; free(): void }
  | { kind: 'selection'; op: string; args: unknown[]; free(): void };

/** One fake form field, on the page with id `pageId`: a text field (its value) or a checkbox. */
interface FakeField {
  readonly id: number;
  readonly pageId: number;
  readonly kind: 'text' | 'checkbox';
  readonly value: string | boolean;
}

type DistributiveOmit<T, K extends PropertyKey> = T extends unknown ? Omit<T, K> : never;

/** The document as one step left it, and whether that step shows in the pixels. */
interface FakeState {
  pages: FakePage[];
  annotations: FakeAnnotation[];
  fields: FakeField[];
}
interface FakeStep {
  before: FakeState;
  /** Set when the preview shows the step: which state of the history it is. */
  mark: number | undefined;
  /** Set when the step repaints pages in place (a watermark): its mark. */
  paint?: number;
}

function named(name: string, message: string): Error {
  const error = new Error(message);
  error.name = name;
  return error;
}

/** A core that keeps documents by id like core/pdf-wasm does. */
function fakeCore(
  options: {
    failDimensions?: boolean;
    /** Where every page starts in PDF space; 0,0 when left out. */
    origin?: readonly [number, number];
    restricted?: boolean;
    pages?: number;
    assembly?: boolean;
    /** `false`: the document withholds printing. */
    print?: boolean;
    annotate?: boolean;
    failRefresh?: boolean;
    /** Emulates a core whose stale flag only ever clears on a refresh. */
    stickyStale?: boolean;
    /** Fields the opened file has: a text field `name` (id 0) and a checkbox `agree` (id 1), on the first page. */
    form?: boolean;
    /** The opened file is encrypted: compressing it is refused. */
    encrypted?: boolean;
    /** The opened file is signed: compressing it breaks the signature. */
    signed?: boolean;
  } = {},
) {
  interface Doc extends FakeState {
    marker: number;
    undo: FakeStep[];
    redo: FakeStep[];
    /** The mark of the state the preview shows (0: as opened). */
    shown: number;
    nextMark: number;
    sticky: boolean;
    nextAnnotation: number;
  }
  const open = new Map<number, Doc>();
  const closed: number[] = [];
  const freed: string[] = [];
  /** What each search was told about case. */
  const searched: (boolean | undefined)[] = [];
  const saves: [number, boolean][] = [];
  /** Every compressed save the core ran: document, preset, acknowledgement. */
  const compressions: [number, string, boolean][] = [];
  /** Every protected save the core ran: document, both passwords, acknowledgement. */
  const protections: [number, string, string, boolean][] = [];
  /** Every unprotected save the core ran: document, permissions password, acknowledgement. */
  const unprotections: [number, string | undefined, boolean][] = [];
  /** Every signature the core ran: document, certificate, identity, page, box, lines, reason, location. */
  const signings: [number, number, string, number, number[], string[], string | undefined, string | undefined][] = [];
  /** Certificates the fake engine holds. */
  const certificates = new Set<number>();
  /** Every extraction the core ran: document, zero-based pages (as a plain array). */
  const extractions: [number, number[]][] = [];
  /** Open image exports: id -> the marker and page ids of the document at the moment it was opened. */
  const exports = new Map<number, { marker: number; ids: number[] }>();
  let nextExport = 50;
  const refreshed: number[] = [];
  /** Every `applyEdit` the core received, as the fake command it was. */
  const applied: FakeEdit[] = [];
  /** Every text style the core recorded: page, the members' ids by kind, what it asked for. */
  const styled: unknown[][] = [];
  const formatted: unknown[][] = [];
  const restacked: unknown[][] = [];
  const transformed: unknown[][] = [];
  const cropped: number[][] = [];
  /** Prepared import sources: id -> page count. */
  const prepared = new Map<number, number>();
  let nextId = 0;
  let nextPrepared = 1;
  let nextSource = 1;
  /** By the source of a copy: the added PDF it is a copy of, `undefined` for the opened document. */
  const copiesOfAdded = new Map<number, number | undefined>();
  let nextPageId = 200;
  const known = (doc: number) => {
    const entry = open.get(doc);
    if (entry === undefined) throw named('DocumentNotFound', `document ${doc} is not open`);
    return entry;
  };
  const readable = (doc: number) => {
    known(doc);
    if (options.restricted) throw named('TextExtractionDenied', 'text extraction is not permitted');
  };
  /** The mark of the newest shown step still applied, as the core's `PreviewMarks`. */
  const current = (entry: Doc) => [...entry.undo].reverse().find((step) => step.mark !== undefined)?.mark ?? 0;
  /** Records a step the way the core's log does. */
  const record = (entry: Doc, next: FakeState, pixels: boolean, inPlace = false) => {
    const mark = pixels ? ++entry.nextMark : undefined;
    const paint = inPlace ? mark : undefined;
    entry.undo.push({ before: { pages: entry.pages, annotations: entry.annotations, fields: entry.fields }, mark, paint });
    entry.redo = [];
    entry.pages = next.pages;
    entry.annotations = next.annotations;
    entry.fields = next.fields;
    entry.sticky ||= pixels;
  };
  /** A mirror or a turn: the members under other ids, as a checkpoint would leave them. */
  const transform = (doc: number, page: number, ids: readonly [Float64Array, Float64Array, Float64Array], change: string | number) => {
    const entry = known(doc);
    if (ids[0].length > 0) throw named('TransformText', 'text cannot be mirrored or turned');
    transformed.push([page, ...ids.map((kind) => Array.from(kind)), change]);
    record(entry, entry, true, true);
    const [runIds, imageIds, pathIds] = ids.map((kind) => Float64Array.from(kind, (id) => id + 100)) as [Float64Array, Float64Array, Float64Array];
    return { runIds, imageIds, pathIds, free: () => freed.push('members') };
  };
  const step = (entry: Doc, from: FakeStep[], to: FakeStep[]) => {
    const taken = from.pop();
    if (!taken) return false;
    to.push({
      before: { pages: entry.pages, annotations: entry.annotations, fields: entry.fields },
      mark: taken.mark,
      paint: taken.paint,
    });
    entry.pages = taken.before.pages;
    entry.annotations = taken.before.annotations;
    entry.fields = taken.before.fields;
    entry.sticky ||= taken.mark !== undefined;
    return true;
  };
  const command = (edit: DistributiveOmit<FakeEdit, 'free'>): FakeEdit =>
    ({
      ...edit,
      free: () =>
        freed.push(`edit:${edit.kind === 'annotation' || edit.kind === 'fill' || edit.kind === 'authoring' ? edit.op : edit.kind}`),
    }) as FakeEdit;
  const annotation =
    (op: string) =>
    (...args: unknown[]) =>
      command({ kind: 'annotation', op, args });
  const edits: CoreEdits = {
    movePages: (from, count, to) => command({ kind: 'move', from, count, to }),
    rotatePages: (from, count, delta) => command({ kind: 'rotate', from, count, delta }),
    removePages: (from, count) => command({ kind: 'remove', from, count }),
    insertBlankPage: (index, landscape) => command({ kind: 'insertBlank', index, landscape }),
    addHighlight: annotation('addHighlight'),
    addUnderline: annotation('addUnderline'),
    addStrikeout: annotation('addStrikeout'),
    addShape: annotation('addShape'),
    addInk: annotation('addInk'),
    addNote: annotation('addNote'),
    addFreeText: annotation('addFreeText'),
    restyleFreeText: annotation('restyleFreeText'),
    addStamp: annotation('addStamp'),
    moveAnnotation: annotation('moveAnnotation'),
    duplicateAnnotation: annotation('duplicateAnnotation'),
    resizeAnnotation: annotation('resizeAnnotation'),
    recolorAnnotation: annotation('recolorAnnotation'),
    restrokeAnnotation: annotation('restrokeAnnotation'),
    retextAnnotation: annotation('retextAnnotation'),
    removeAnnotation: annotation('removeAnnotation'),
    addCommentReply: annotation('addCommentReply'),
    setCommentResolved: annotation('setCommentResolved'),
    setCommentText: annotation('setCommentText'),
    removeCommentThread: annotation('removeCommentThread'),
    setFieldText: (id, value) => command({ kind: 'fill', op: 'setFieldText', id, value }),
    setFieldChecked: (id, value) => command({ kind: 'fill', op: 'setFieldChecked', id, value }),
    setFieldChoice: (id, value) => command({ kind: 'fill', op: 'setFieldChoice', id, value }),
    addTextField: (...args) => command({ kind: 'authoring', op: 'addTextField', args }),
    addCheckbox: (...args) => command({ kind: 'authoring', op: 'addCheckbox', args }),
    addRadioGroup: (...args) => command({ kind: 'authoring', op: 'addRadioGroup', args }),
    addDropdown: (...args) => command({ kind: 'authoring', op: 'addDropdown', args }),
    removeFormField: (...args) => command({ kind: 'authoring', op: 'removeFormField', args }),
    moveFormField: (...args) => command({ kind: 'authoring', op: 'moveFormField', args }),
    resizeFormField: (...args) => command({ kind: 'authoring', op: 'resizeFormField', args }),
    renameFormField: (...args) => command({ kind: 'authoring', op: 'renameFormField', args }),
    setDocumentProperties: (...keys) => command({ kind: 'metadata', keys }),
    addTextWatermark: (...args) => command({ kind: 'watermark', op: 'addTextWatermark', args }),
    addPictureWatermark: (...args) => command({ kind: 'watermark', op: 'addPictureWatermark', args }),
    retypeTextRun: (...args) => command({ kind: 'textRun', op: 'retypeTextRun', args }),
    moveTextRun: (...args) => command({ kind: 'textRun', op: 'moveTextRun', args }),
    removeTextRun: (...args) => command({ kind: 'textRun', op: 'removeTextRun', args }),
    restyleTextRuns: (...args) => command({ kind: 'textRun', op: 'restyleTextRuns', args }),
    moveImage: (...args) => command({ kind: 'image', op: 'moveImage', args }),
    resizeImage: (...args) => command({ kind: 'image', op: 'resizeImage', args }),
    removeImage: (...args) => command({ kind: 'image', op: 'removeImage', args }),
    replaceImage: (...args) => command({ kind: 'image', op: 'replaceImage', args }),
    insertImage: (...args) => command({ kind: 'image', op: 'insertImage', args }),
    movePath: (...args) => command({ kind: 'path', op: 'movePath', args }),
    resizePath: (...args) => command({ kind: 'path', op: 'resizePath', args }),
    removePath: (...args) => command({ kind: 'path', op: 'removePath', args }),
    retypeTextBlock: (...args) => command({ kind: 'textBlock', op: 'retypeTextBlock', args }),
    insertText: (...args) => command({ kind: 'textBlock', op: 'insertText', args }),
    moveContentSelection: (...args) => command({ kind: 'selection', op: 'moveContentSelection', args }),
    removeContentSelection: (...args) => command({ kind: 'selection', op: 'removeContentSelection', args }),
    pasteContent: (...args) => command({ kind: 'selection', op: 'pasteContent', args }),
    textStyleRequest: () => {
      const asked: { size?: number; fill?: number[]; letters?: number; align?: string; leading?: number } = {};
      return {
        asked,
        setSize: (points: number) => void (asked.size = points),
        setFill: (r: number, g: number, b: number) => void (asked.fill = [r, g, b]),
        setLetterSpacing: (points: number) => void (asked.letters = points),
        setAlignment: (name: string) => void (asked.align = name),
        setLeading: (points: number) => void (asked.leading = points),
        free: () => freed.push('textStyleRequest'),
      };
    },
    textFormat: () => {
      const format = {
        size: undefined,
        letterSpacing: undefined,
        fill: undefined as Uint8Array | undefined,
        bold: undefined,
        italic: undefined,
        underline: undefined,
        setFill: (r: number, g: number, b: number) => void (format.fill = new Uint8Array([r, g, b])),
        /** What of it is said. */
        asked: () => {
          const { size, letterSpacing, fill, bold, italic, underline } = format;
          return JSON.parse(JSON.stringify({ size, letterSpacing, fill: fill && Array.from(fill), bold, italic, underline })) as object;
        },
        free: () => freed.push('format'),
      };
      return format;
    },
  };
  /** The fields after a fake fill, or the error the core would give, in the core's order. */
  const fillField = (entry: Doc, edit: Extract<FakeEdit, { kind: 'fill' }>): FakeField[] => {
    if (options.annotate === false) throw named('EditNotPermitted', 'annotation editing is not permitted');
    const target = entry.fields.find((field) => field.id === edit.id);
    if (!target) throw named('FormFieldNotFound', `no form field with id ${edit.id}`);
    const fits = target.kind === 'text' ? edit.op === 'setFieldText' : edit.op === 'setFieldChecked';
    if (!fits) throw named('UnsupportedOperation', 'unsupported operation for this field kind: set_value');
    return entry.fields.map((field) => (field === target ? { ...field, value: edit.value as string | boolean } : field));
  };
  /** The stroke `[width, opacity, dash]` asks for, what it leaves out taken from `current`. */
  const strokeOf = (args: unknown[], current: readonly [number, number, string] = [1, 100, 'solid']) =>
    current.map((value, i) => args[i] ?? value) as unknown as readonly [number, number, string];
  /** The font and size a text box is asked for, what is left out taken from `current`. */
  const textOf = (args: unknown[], current: readonly [string, number] = ['helvetica', 12]) =>
    current.map((value, i) => args[i] ?? value) as unknown as readonly [string, number];
  /** What a fake annotation edit leaves, or the error the core would give. */
  const annotate = (entry: Doc, op: string, args: unknown[]): { next: FakeAnnotation[]; added?: number } => {
    if (options.annotate === false) throw named('EditNotPermitted', 'annotation editing is not permitted');
    const kinds: Record<string, string> = {
      addHighlight: 'highlight',
      addUnderline: 'underline',
      addStrikeout: 'strikeout',
      addShape: 'shape',
      addInk: 'ink',
      addNote: 'note',
      addFreeText: 'freeText',
      addStamp: 'stamp',
    };
    const kind = kinds[op];
    if (kind) {
      const page = args[0] as number;
      const pageId = entry.pages[page]?.id;
      if (pageId === undefined) throw named('PageIndexOutOfBounds', `page index ${page} is out of bounds`);
      const id = entry.nextAnnotation++;
      const numbers = (from: number) => (args.slice(from, from + 4) as number[]).map(Number);
      const added: FakeAnnotation =
        kind === 'ink'
          ? { stroke: strokeOf(args.slice(3)), id, pageId, kind, rect: [], points: Array.from(args[1] as Float64Array), color: args[2] as number, contents: '' }
          : kind === 'stamp'
            ? { id, pageId, kind, rect: numbers(2), points: [], color: undefined, contents: '' }
            : kind === 'note' || kind === 'freeText'
              ? {
                  id,
                  pageId,
                  kind,
                  rect: numbers(1),
                  points: [],
                  color: kind === 'freeText' ? ((args[8] as number | undefined) ?? 0) : undefined,
                  text: kind === 'freeText' ? textOf(args.slice(6)) : undefined,
                  contents: args[5] as string,
                }
              : {
                  id,
                  pageId,
                  kind,
                  rect: numbers(1),
                  points: [],
                  color: args[5] as number,
                  stroke: kind === 'shape' ? strokeOf(args.slice(6)) : undefined,
                  contents: '',
                };
      return { next: [...entry.annotations, added], added: id };
    }
    const id = args[0] as number;
    const target = entry.annotations.find((a) => a.id === id);
    if (!target) throw named('AnnotationNotFound', `no annotation with id ${id}`);
    const others = entry.annotations.filter((a) => a !== target);
    const replace = (changed: FakeAnnotation) => ({ next: entry.annotations.map((a) => (a === target ? changed : a)) });
    switch (op) {
      case 'removeAnnotation':
      case 'removeCommentThread':
        return { next: others };
      case 'addCommentReply':
      case 'setCommentResolved':
        return { next: entry.annotations };
      case 'setCommentText':
        return replace({ ...target, contents: args[1] as string });
      case 'moveAnnotation': {
        const [dx, dy] = args.slice(1) as number[];
        const [x, y, w, h] = target.rect;
        return replace({ ...target, rect: [x! + dx!, y! + dy!, w!, h!] });
      }
      case 'duplicateAnnotation': {
        const [dx, dy] = args.slice(1) as number[];
        const [x, y, w, h] = target.rect;
        const copy = { ...target, id: entry.nextAnnotation++, rect: [x! + dx!, y! + dy!, w!, h!] };
        return { next: [...entry.annotations, copy], added: copy.id };
      }
      case 'resizeAnnotation':
        return replace({ ...target, rect: (args.slice(1) as number[]).map(Number) });
      case 'recolorAnnotation':
        return replace({ ...target, color: args[1] as number });
      case 'restrokeAnnotation':
        return replace({ ...target, stroke: strokeOf(args.slice(1), target.stroke) });
      case 'restyleFreeText':
        return replace({ ...target, text: textOf(args.slice(1), target.text), color: (args[3] as number | undefined) ?? target.color });
      default:
        return replace({ ...target, contents: args[1] as string });
    }
  };
  const core: CoreEngine = {
    open: (bytes) => {
      const id = nextId++;
      const pages = Array.from({ length: options.pages ?? 1 }, (_, index) => ({
        id: 100 + index,
        widthPt: 612,
        rotationDegrees: 0,
      }));
      open.set(id, {
        marker: bytes[0]!,
        pages,
        annotations: [],
        fields: options.form
          ? [
              { id: 0, pageId: pages[0]!.id, kind: 'text', value: 'Ada' },
              { id: 1, pageId: pages[0]!.id, kind: 'checkbox', value: true },
            ]
          : [],
        undo: [],
        redo: [],
        shown: 0,
        nextMark: 0,
        sticky: false,
        nextAnnotation: 0,
      });
      return id;
    },
    close: (doc) => {
      closed.push(doc);
      return open.delete(doc);
    },
    pageCount: (doc) => known(doc).pages.length,
    pageDimensions: (doc) => {
      const { pages } = known(doc);
      if (options.failDimensions) throw new Error('dimensions failed');
      return pages.map((page) => {
        const turned = page.rotationDegrees % 180 !== 0;
        return {
          widthPt: turned ? 792 : page.widthPt,
          heightPt: turned ? page.widthPt : 792,
          rotationDegrees: page.rotationDegrees,
          originXPt: options.origin?.[0] ?? 0,
          originYPt: options.origin?.[1] ?? 0,
          free: () => {},
        };
      });
    },
    pageIds: (doc) => new Uint32Array(known(doc).pages.map((page) => page.id)),
    documentAssemblyAllowed: (doc) => (known(doc), options.assembly ?? true),
    annotationEditingAllowed: (doc) => (known(doc), options.annotate ?? true),
    formFillAllowed: (doc) => (known(doc), options.annotate ?? true),
    printAllowed: (doc) => (known(doc), options.print ?? true),
    renderPage: (doc) => {
      // The "pixel" is the first byte of the document, so a test can tell
      // which document a render came from.
      const { marker } = known(doc);
      return { width: 1, height: 1, takeRgba: () => new Uint8Array([marker, 0, 0, 255]), free: () => {} };
    },
    textExtractionAllowed: (doc) => (known(doc), !options.restricted),
    compressionRefusal: (doc) => {
      known(doc);
      return options.encrypted
        ? { kind: 'encryptedDocumentNotRewritable', message: 'protected', free: () => freed.push('refusal') }
        : undefined;
    },
    compressionInvalidatesSignatures: (doc) => (known(doc), options.signed ?? false),
    // The file's /Info: a title, and no author (wasm-bindgen's `undefined`).
    documentProperties: (doc) => (
      known(doc),
      {
        title: 'Report',
        author: undefined,
        subject: 'Q3',
        keywords: undefined,
        creator: undefined,
        producer: 'Vitela',
        free: () => freed.push('properties'),
      }
    ),
    // One signature, trusted when any trusted certificate was given; the
    // packed list is echoed back through its field name.
    readSignatures: (doc, der, lengths) => (
      known(doc),
      {
        pendingEdits: false,
        signatures: [
          {
            fieldName: `${Array.from(der).join('.')}|${Array.from(lengths).join('.')}`,
            pageIndex: 0,
            signerName: 'Ana',
            reason: undefined,
            location: undefined,
            signedAt: 1_000,
            signedAtSource: 'signer',
            status: 'valid',
            problem: undefined,
            unsupportedReason: undefined,
            identity: lengths.length > 0 ? 'trusted' : 'notTrusted',
            identityProblem: undefined,
            signerCertificate: new Uint8Array([0x30]),
            free: () => freed.push('signature'),
          },
        ],
        free: () => freed.push('signatures'),
      }
    ),
    metadataRefusal: (doc) => (known(doc), options.restricted ? 'this document does not permit metadata changes' : undefined),
    watermarkRefusal: (doc) => (known(doc), options.restricted ? 'content editing is not permitted' : undefined),
    contentEditingRefusal: (doc) => (known(doc), options.restricted ? 'content editing is not permitted' : undefined),
    formFieldEditingRefusal: (doc) =>
      (known(doc), options.restricted ? 'this document does not permit creating or modifying its form fields' : undefined),
    readPageContent: (doc, page) => {
      readable(doc);
      if (!known(doc).pages[page]) throw named('PageIndexOutOfBounds', `page index ${page} is out of bounds`);
      const runs = [
        { id: 0, page, bbox: new Float64Array([72, 700, 30, 12]), fontName: 'F1', fontKind: 'standard14', text: 'Hello', editable: true, pending: false },
        { id: 1, page, bbox: new Float64Array([72, 600, 30, 12]), fontName: 'F2', fontKind: 'oddKind', text: 'A\uFFFD', editable: false, pending: false },
      ];
      return {
        takeRuns: () => runs.map((run) => ({ ...run, free: () => freed.push(`run:${run.id}`) })),
        takeImages: () => [
          { id: 0, page, bbox: new Float64Array([72, 500, 100, 50]), inline: false, pending: true, free: () => freed.push('image:0') },
        ],
        takePaths: () => [
          { id: 0, page, bbox: new Float64Array([72, 400, 200, 0]), paint: 'stroke', pending: false, free: () => freed.push('path:0') },
        ],
        free: () => freed.push('content'),
      };
    },
    readTextBlocks: (doc) => (
      readable(doc),
      [
        {
          runIds: new Float64Array([0]),
          bbox: new Float64Array([72, 700, 30, 12]),
          text: 'Hello',
          lines: [
            { runIds: new Float64Array([0]), bbox: new Float64Array([72, 700, 30, 12]), text: 'Hello', free: () => freed.push('line') },
          ],
          leading: undefined,
          alignment: 'left',
          free: () => freed.push('block'),
        },
      ]
    ),
    readParagraphBlocks: (doc) => (
      readable(doc),
      [
        {
          runIds: new Float64Array([0, 1]),
          bbox: new Float64Array([72, 600, 30, 112]),
          text: 'Hello\nA',
          lines: [],
          leading: 14,
          alignment: 'center',
          free: () => freed.push('paragraph'),
        },
      ]
    ),
    textRunStyle: (doc, _page, runId) => {
      readable(doc);
      if (runId > 1) throw named('UnsupportedOperation', 'the page has no text run with that id now');
      return runId === 1
        ? undefined
        : {
            baseFont: 'Helvetica',
            fontSize: 12,
            fillRgb: new Float64Array([1, 0.5, 0]),
            charSpacing: 0,
            horizontalScale: 1,
            bold: false,
            italic: true,
            renderMode: 0,
            free: () => freed.push('style'),
          };
    },
    pageFontFamilies: (doc) => (readable(doc), ['F1', 'Helvetica', 'F2', 'ABCDEF+Vera']),
    textRunLook: (doc, _page, runId) => {
      readable(doc);
      if (runId > 1) throw named('UnsupportedOperation', 'the page has no text run with that id now');
      return runId === 1
        ? undefined
        : {
            bold: true,
            italic: false,
            underline: false,
            strike: false,
            canRemoveBold: false,
            canRemoveItalic: true,
            free: () => freed.push('look'),
          };
    },
    textOffer: (doc, _page, runIds) => {
      readable(doc);
      if (runIds.includes(9)) return undefined;
      const run = (more: object) => ({ fontSize: 12, letterSpacing: 0, fillRgb: undefined, sizeRefusal: undefined, fillRefusal: undefined, free: () => freed.push('runOffer'), ...more });
      return {
        takeRuns: () => [run({ fillRgb: new Float64Array([1, 0.5, 0]) }), run({ fontSize: 14, letterSpacing: -0.5, sizeRefusal: 'noSize', fillRefusal: 'aNewOne' })],
        takeParagraph: () =>
          runIds.length < 3
            ? undefined
            : {
                alignedAs: ['center', 'aNewOne'],
                leading: 14.5,
                evenlySpaced: false,
                refusal: undefined,
                spacingRefusal: 'textBeside',
                justifyRefusal: 'gapsTooWide',
                edgeRefusal: undefined,
                free: () => freed.push('paragraphOffer'),
              },
        free: () => freed.push('offer'),
      };
    },
    setTextStyle: (doc, page, runIds, imageIds, pathIds, request) => {
      const entry = known(doc);
      if (options.restricted) throw named('EditNotPermitted', 'content editing is not permitted');
      styled.push([page, Array.from(runIds), Array.from(imageIds), Array.from(pathIds), (request as unknown as { asked: object }).asked]);
      record(entry, entry, true, true);
      if (runIds.includes(9)) return undefined;
      const renamed = (ids: Float64Array) => Float64Array.from(ids, (id) => id + 100);
      return { runIds: renamed(runIds), imageIds: renamed(imageIds), pathIds: renamed(pathIds), free: () => freed.push('members') };
    },
    copyTextFormat: (doc, _page, runIds) => {
      readable(doc);
      if (runIds.length > 1) throw named('FormatMixed', 'the texts have no format in common');
      const nothing = { size: undefined, letterSpacing: undefined, fill: undefined, bold: undefined, italic: undefined, underline: undefined };
      const all = { size: 12.5, letterSpacing: 0, fill: new Uint8Array([1, 2, 3]), bold: false, italic: true, underline: false };
      return { ...(runIds[0] === 9 ? { ...nothing, bold: true } : all), setFill: () => {}, free: () => freed.push('format') };
    },
    giveTextFormat: (doc, page, runIds, imageIds, pathIds, format) => {
      const entry = known(doc);
      if (options.restricted) throw named('EditNotPermitted', 'content editing is not permitted');
      formatted.push([page, Array.from(runIds), Array.from(imageIds), Array.from(pathIds), (format as unknown as { asked: () => object }).asked()]);
      const changed = format.size !== 12;
      if (changed) record(entry, entry, true, true);
      const renamed = (ids: Float64Array) => Float64Array.from(ids, (id) => id + 100);
      const members = { runIds: renamed(runIds), imageIds: renamed(imageIds), pathIds: renamed(pathIds), free: () => freed.push('members') };
      return { changed, takeMembers: () => (runIds.includes(9) ? undefined : members), free: () => freed.push('given') };
    },
    restackOffer: (doc, _page, runIds) => {
      readable(doc);
      if (runIds.includes(9)) return undefined;
      return { forward: 'RestackNothingAbove', backward: undefined, toFront: 'RestackAlreadyFront', toBack: undefined, free: () => freed.push('restackOffer') };
    },
    restackContent: (doc, page, runIds, imageIds, pathIds, to) => {
      const entry = known(doc);
      if (options.restricted) throw named('EditNotPermitted', 'content editing is not permitted');
      if (to === 'forward') throw named('RestackNothingAbove', 'nothing above it overlaps it');
      restacked.push([page, Array.from(runIds), Array.from(imageIds), Array.from(pathIds), to]);
      record(entry, entry, true, true);
      const renamed = (ids: Float64Array) => Float64Array.from(ids, (id) => id + 100);
      return { runIds: renamed(runIds), imageIds: renamed(imageIds), pathIds: renamed(pathIds), free: () => freed.push('members') };
    },
    transformOffer: (doc, _page, runIds, imageIds) => {
      readable(doc);
      const alone = runIds.length === 0 && imageIds.length === 1;
      return { refusal: runIds.length > 0 ? 'TransformText' : undefined, angle: alone ? -12.5 : undefined, oblique: alone, free: () => freed.push('transformOffer') };
    },
    mirrorContent: (doc, page, runIds, imageIds, pathIds, horizontal) => transform(doc, page, [runIds, imageIds, pathIds], horizontal ? 'horizontal' : 'vertical'),
    cropOffer: (doc, _page, imageId) => {
      readable(doc);
      const inline = imageId === 4;
      return {
        refusal: inline ? 'CropInline' : undefined,
        hidden: new Float64Array([10, 0, 5, 0]),
        corners: inline ? undefined : new Float64Array([100, 700, 300, 700, 300, 600, 100, 600]),
        least: 0.01,
        free: () => freed.push('cropOffer'),
      };
    },
    cropImage: (doc, page, imageId, left, top, right, bottom) => {
      const entry = known(doc);
      if (left >= 200) throw named('CropOutOfRange', 'at least one hundredth of it has to stay in sight');
      cropped.push([page, imageId, left, top, right, bottom]);
      record(entry, entry, true, true);
      return { runIds: new Float64Array(), imageIds: new Float64Array([imageId + 100]), pathIds: new Float64Array(), free: () => freed.push('members') };
    },
    renderUncropped: (doc, page, imageId, dpi, hide) => {
      known(doc);
      return { width: 1, height: 1, takeRgba: () => new Uint8Array([page, imageId, dpi, hide ? 1 : 0]), free: () => freed.push('page') };
    },
    turnContent: (doc, page, runIds, imageIds, pathIds, degrees) => transform(doc, page, [runIds, imageIds, pathIds], degrees),
    textRunFontProgram: (doc, _page, runId) => {
      readable(doc);
      if (runId !== 1) return undefined;
      return { format: 'trueType', takeBytes: () => new Uint8Array([0, 1, 0, 0]), free: () => freed.push('program') };
    },
    contentBaseGeneration: (doc) => (known(doc), 3),
    checkImageReplacement: (doc, page, imageId) => {
      if (options.restricted) throw named('EditNotPermitted', 'image replacement is not permitted');
      readable(doc);
      if (!known(doc).pages[page]) throw named('PageIndexOutOfBounds', `page index ${page} is out of bounds`);
      if (imageId !== 0) throw named('UnsupportedOperation', 'the page has no image with that id now: read its content again');
    },
    copyContentSelection: (doc, page, runIds, imageIds, pathIds, forCut) => {
      if (forCut && options.restricted) throw named('EditNotPermitted', 'cutting content is not permitted');
      readable(doc);
      if (!known(doc).pages[page]) throw named('PageIndexOutOfBounds', `page index ${page} is out of bounds`);
      if (runIds.length + imageIds.length + pathIds.length === 0) throw named('UnsupportedOperation', 'The selection is empty.');
      return {
        bbox: new Float64Array([72, 500, 100, 212]),
        fromEncrypted: options.encrypted ?? false,
        takePdf: () => new Uint8Array([37, 80, 68, 70]),
        free: () => freed.push('clip'),
      };
    },
    protectionRefusal: (doc) => (known(doc), options.restricted ? 'this document does not permit protection changes' : undefined),
    protectionInvalidatesSignatures: (doc) => (known(doc), options.signed ?? false),
    unprotectionNeedsPermissionsPassword: (doc) => {
      known(doc);
      if (!options.encrypted) throw named('UnsupportedOperation', 'this document is not password-protected');
      return true;
    },
    unprotectionInvalidatesSignatures: (doc) => (known(doc), options.signed ?? false),
    unprotectToBytes: (doc, permissionsPassword, invalidate) => {
      const { marker, pages } = known(doc);
      if (!options.encrypted) throw named('UnsupportedOperation', 'this document is not password-protected');
      if (permissionsPassword !== 'owner-pw') throw named('WrongPassword', "that is not this document's permissions password");
      if (options.signed && !invalidate) throw named('SignaturesWouldBeInvalidated', 'the document is signed');
      unprotections.push([doc, permissionsPassword, invalidate]);
      return new Uint8Array([marker, ...pages.map((page) => page.id)]);
    },
    protectToBytes: (doc, openPassword, permissionsPassword, invalidate) => {
      const { marker, pages } = known(doc);
      if (!openPassword || !permissionsPassword) throw named('InvalidPasswords', 'both open and permissions passwords are required');
      if (options.signed && !invalidate) throw named('SignaturesWouldBeInvalidated', 'the document is signed');
      protections.push([doc, openPassword, permissionsPassword, invalidate]);
      // One byte per page, after the marker: the protected copy of what the session holds now.
      return new Uint8Array([marker, ...pages.map((page) => page.id)]);
    },
    openSigningCertificate: (_bytes, password) => {
      if (password !== 'password') throw named('WrongPassword', 'the password is wrong or the file is not a PKCS#12 certificate');
      certificates.add(3);
      return {
        id: 3,
        identityIds: ['key-1'],
        displayNames: ['alias'],
        signerNames: ['Ana Pérez'],
        free: () => freed.push('certificate'),
      };
    },
    closeSigningCertificate: (id) => certificates.delete(id),
    signingRefusal: (doc) => (known(doc), options.restricted ? 'this document does not permit adding a signature' : undefined),
    signToBytes: (doc, certificate, identityId, page, rect, lines, reason, location) => {
      const { marker, pages } = known(doc);
      if (options.restricted) throw named('EditNotPermitted', 'this document does not permit adding a signature');
      if (page >= pages.length) throw named('PageIndexOutOfBounds', `page index ${page} is out of bounds`);
      signings.push([doc, certificate, identityId, page, Array.from(rect), lines, reason, location]);
      return new Uint8Array([marker, 0x53]);
    },
    extractionRefusal: (doc) => (known(doc), options.restricted ? 'this document does not permit extracting its pages' : undefined),
    extractSourceIsSigned: (doc) => (known(doc), options.signed ?? false),
    extractPagesToBytes: (doc, pages) => {
      const entry = known(doc);
      if (options.restricted) throw named('UnsupportedOperation', 'this document does not permit extracting its pages');
      const out = Array.from(pages).map((index) => {
        const page = entry.pages[index];
        if (page === undefined) throw named('PageIndexOutOfBounds', `page index ${index} is out of bounds`);
        return page.id;
      });
      extractions.push([doc, Array.from(pages)]);
      // The marker, then the id of each extracted page: what the session holds now.
      return new Uint8Array([entry.marker, ...out]);
    },
    flattenRefusal: (doc) => (known(doc), options.restricted ? 'this document does not permit changing its pages or annotations' : undefined),
    flattenToBytes: (doc) => {
      const { marker, pages } = known(doc);
      if (options.restricted) throw named('EditNotPermitted', 'this document does not permit changing its pages or annotations');
      return {
        flattened: 2,
        keptWithoutAppearance: 1,
        keptHidden: 0,
        signed: options.signed ?? false,
        // The marker, then the page ids: what the session holds now.
        takeBytes: () => new Uint8Array([marker, ...pages.map((page) => page.id)]),
        free: () => {},
      };
    },
    // Over 400 DPI the first asked page is too large, like a Letter page at 600.
    firstPageTooLargeToExport: (doc, pages, dpi) => (known(doc), dpi > 400 ? pages[0] : undefined),
    openImageExport: (doc) => {
      const { marker, pages } = known(doc);
      if (options.restricted) throw named('UnsupportedOperation', 'this document does not permit extracting its pages as images');
      const id = nextExport++;
      exports.set(id, { marker, ids: pages.map((page) => page.id) });
      return { id, pageCount: pages.length, free: () => freed.push('export') };
    },
    exportPageImage: (exportId, pageIndex, dpi, format) => {
      const snapshot = exports.get(exportId);
      if (!snapshot) throw named('DocumentNotFound', `no open image export with id ${exportId}`);
      const id = snapshot.ids[pageIndex];
      if (id === undefined) throw named('PageIndexOutOfBounds', `page index ${pageIndex} is out of bounds`);
      return new Uint8Array([snapshot.marker, id, dpi, format === 'png' ? 1 : 2]);
    },
    closeImageExport: (exportId) => exports.delete(exportId),
    // No permission asked: a restricted document prints.
    openPrintSnapshot: (doc) => {
      const { marker, pages } = known(doc);
      const id = nextExport++;
      exports.set(id, { marker, ids: pages.map((page) => page.id) });
      return { id, pageCount: pages.length, free: () => freed.push('print') };
    },
    saveCompressedToBytes: (doc, preset, invalidate) => {
      const { marker, pages } = known(doc);
      if (options.signed && !invalidate) throw named('SignaturesWouldBeInvalidated', 'the document is signed');
      compressions.push([doc, preset, invalidate]);
      // One byte per page, after the marker: the compressed copy of what the session holds now.
      const bytes = new Uint8Array([marker, ...pages.map((page) => page.id)]);
      return {
        beforeBytes: 100,
        afterBytes: bytes.length,
        savedBytes: 100 - bytes.length,
        reduced: true,
        refusals: [],
        takeBytes: () => bytes,
        free: () => freed.push('compressed'),
      };
    },
    saveToBytes: (doc, invalidate) => {
      const { marker } = known(doc);
      saves.push([doc, invalidate]);
      return new Uint8Array([marker, invalidate ? 1 : 0]);
    },
    holdsEncryptedContent: (doc) => known(doc).marker === 99,
    applyEdit: (doc, raw) => {
      const entry = known(doc);
      const edit = raw as FakeEdit;
      applied.push(edit);
      if (edit.kind === 'annotation') {
        const { next, added } = annotate(entry, edit.op, edit.args);
        record(entry, { pages: entry.pages, annotations: next, fields: entry.fields }, false);
        return added;
      }
      if (edit.kind === 'textRun' || edit.kind === 'textBlock' || edit.kind === 'image' || edit.kind === 'path' || edit.kind === 'selection') {
        if (options.restricted) throw named('EditNotPermitted', 'content editing is not permitted');
        // Page content: the step shows in the pixels, repainting pages in place.
        record(entry, { pages: entry.pages, annotations: entry.annotations, fields: entry.fields }, true, true);
        return undefined;
      }
      if (edit.kind === 'watermark') {
        if (options.restricted) throw named('EditNotPermitted', 'content editing is not permitted');
        // Page content: the step shows in the pixels, repainting pages in place.
        record(entry, { pages: entry.pages, annotations: entry.annotations, fields: entry.fields }, true, true);
        return undefined;
      }
      if (edit.kind === 'metadata') {
        if (options.restricted) throw named('EditNotPermitted', 'this document does not permit metadata changes');
        // The core counts it as a step the preview shows.
        record(entry, { pages: entry.pages, annotations: entry.annotations, fields: entry.fields }, true);
        return undefined;
      }
      if (edit.kind === 'authoring') {
        if (options.restricted) throw named('EditNotPermitted', 'this document does not permit creating or modifying its form fields');
        // pdfium paints a field: the step shows in the pixels.
        record(entry, { pages: entry.pages, annotations: entry.annotations, fields: entry.fields }, true);
        return undefined;
      }
      if (edit.kind === 'fill') {
        // pdfium paints a field: the step shows in the pixels.
        record(entry, { pages: entry.pages, annotations: entry.annotations, fields: fillField(entry, edit) }, true);
        return undefined;
      }
      if (options.assembly === false) throw named('EditNotPermitted', 'the document does not permit page assembly');
      const pages = [...entry.pages];
      if (edit.kind === 'move') {
        const block = pages.splice(edit.from, edit.count);
        pages.splice(edit.to, 0, ...block);
      } else if (edit.kind === 'rotate') {
        for (let i = edit.from; i < edit.from + edit.count; i++) {
          pages[i] = { ...pages[i]!, rotationDegrees: (pages[i]!.rotationDegrees + edit.delta + 360) % 360 };
        }
      } else if (edit.kind === 'insertBlank') {
        if (edit.index > pages.length) throw named('PageIndexOutOfBounds', `page ${edit.index} does not exist`);
        // Blank pages are their own source (none of the opened ones).
        pages.splice(edit.index, 0, { id: nextPageId++, widthPt: edit.landscape ? 842 : 595, rotationDegrees: 0, source: -1 });
      } else {
        pages.splice(edit.from, edit.count);
      }
      // Removing a page takes what is on it.
      const kept = new Set(pages.map((page) => page.id));
      record(
        entry,
        {
          pages,
          annotations: entry.annotations.filter((a) => kept.has(a.pageId)),
          fields: entry.fields.filter((field) => kept.has(field.pageId)),
        },
        true,
      );
      return undefined;
    },
    undo: (doc) => {
      const entry = known(doc);
      return step(entry, entry.undo, entry.redo);
    },
    redo: (doc) => {
      const entry = known(doc);
      return step(entry, entry.redo, entry.undo);
    },
    prepareImport: (bytes, password) => {
      // A source whose first byte is 0xee is locked under "secret".
      if (bytes[0] === 0xee && password !== 'secret') {
        throw named(password === undefined ? 'PasswordRequired' : 'WrongPassword', 'password needed');
      }
      const id = nextPrepared++;
      prepared.set(id, bytes.length);
      return { id, pageCount: bytes.length, warnings: ['a link was dropped'], free: () => freed.push('prepared') };
    },
    discardPrepared: (id) => prepared.delete(id),
    importPrepared: (doc, ids, index) => {
      const entry = known(doc);
      if (options.assembly === false) throw named('EditNotPermitted', 'the document does not permit page assembly');
      const added: FakePage[] = [];
      const sourceIds: number[] = [];
      for (const id of ids) {
        const count = prepared.get(id)!;
        prepared.delete(id);
        const source = nextSource++;
        sourceIds.push(source);
        for (let i = 0; i < count; i++) added.push({ id: nextPageId++, widthPt: 300, rotationDegrees: 0, source });
      }
      const pages = [...entry.pages];
      pages.splice(index, 0, ...added);
      record(entry, { pages, annotations: entry.annotations, fields: entry.fields }, true);
      return { pageCount: added.length, sourceIds: new Uint32Array(sourceIds), free: () => freed.push('imported') };
    },
    duplicatePages: (doc, from, count) => {
      const entry = known(doc);
      if (options.assembly === false) throw named('EditNotPermitted', 'the document does not permit page assembly');
      const source = nextSource++;
      const copies = entry.pages.slice(from, from + count).map((page) => ({ ...page, id: nextPageId++, source }));
      const pages = [...entry.pages];
      pages.splice(from + count, 0, ...copies);
      record(entry, { pages, annotations: entry.annotations, fields: entry.fields }, true);
      copiesOfAdded.set(source, entry.pages[from]!.source);
      return ['links', 'fields'];
    },
    importRefusal: (doc) => (known(doc), options.assembly === false ? 'no assembly' : undefined),
    documentBlocks: (doc) => {
      const blocks: { source: string; sourceId: number | undefined; copyOf: string | undefined; copyOfId: number | undefined; part: undefined; start: number; count: number; free(): void }[] = [];
      known(doc).pages.forEach((page, index) => {
        const source = page.source ?? 0;
        const last = blocks.at(-1);
        if (last && (last.sourceId ?? 0) === source) last.count++;
        else
          blocks.push({
            source: source === 0 ? 'base' : 'imported',
            sourceId: source === 0 ? undefined : source,
            copyOf: copiesOfAdded.has(source) ? (copiesOfAdded.get(source) ? 'imported' : 'base') : undefined,
            copyOfId: copiesOfAdded.get(source),
            part: undefined,
            start: index,
            count: 1,
            free: () => {},
          });
      });
      return blocks;
    },
    canUndo: (doc) => known(doc).undo.length > 0,
    canRedo: (doc) => known(doc).redo.length > 0,
    refreshPreview: (doc) => {
      const entry = known(doc);
      if (options.failRefresh) throw new Error('preview failed');
      refreshed.push(doc);
      entry.shown = current(entry);
      entry.sticky = false;
    },
    paintRevision: (doc) => [...known(doc).undo].reverse().find((taken) => taken.paint !== undefined)?.paint ?? 0,
    previewStale: (doc) => {
      const entry = known(doc);
      return options.stickyStale ? entry.sticky : current(entry) !== entry.shown;
    },
    annotations: (doc) => {
      const entry = known(doc);
      return entry.annotations.map(
        (a): CoreAnnotation => ({
          id: a.id,
          page: entry.pages.findIndex((page) => page.id === a.pageId),
          kind: a.kind,
          rect: new Float64Array(a.rect),
          points: new Float64Array(a.points),
          color: a.color,
          strokeWidthPt: a.stroke?.[0],
          strokeOpacityPercent: a.stroke?.[1],
          strokeDash: a.stroke?.[2],
          font: a.text?.[0],
          textSizePt: a.text?.[1],
          contents: a.contents,
          layout: a.kind === 'freeText' ? fakeLayout(a.contents, () => freed.push('layout')) : undefined,
          free: () => freed.push(`annotation:${a.id}`),
        }),
      );
    },
    formFields: (doc) => {
      const entry = known(doc);
      return entry.fields.map(
        (field): CoreFormField => ({
          id: field.id,
          page: entry.pages.findIndex((page) => page.id === field.pageId),
          name: field.kind === 'text' ? 'name' : 'agree',
          kind: field.kind,
          rect: new Float64Array([72, 680, 240, 22]),
          existing: true,
          multiline: false,
          maxLength: undefined,
          options: [],
          optionRects: new Float64Array(0),
          editable: false,
          text: field.kind === 'text' ? (field.value as string) : '',
          checked: field.kind === 'checkbox' && field.value === true,
          selected: undefined,
          free: () => freed.push(`field:${field.id}`),
        }),
      );
    },
    comments: (doc) => {
      const entry = known(doc);
      const fromFile = {
        page: 0,
        rect: new Float64Array([40, 600, 20, 20]),
        contents: 'Check this',
        author: 'Ana',
        date: 'D:20261008',
        annotationId: undefined,
        free: () => freed.push('comment'),
      };
      const notes = entry.annotations
        .filter((a) => a.kind === 'note')
        .map((a) => ({
          page: entry.pages.findIndex((page) => page.id === a.pageId),
          rect: new Float64Array(a.rect),
          contents: a.contents,
          // wasm-bindgen's `None`.
          author: undefined,
          date: undefined,
          annotationId: a.id,
          free: () => freed.push('comment'),
        }));
      return [fromFile, ...notes];
    },
    commentThreads: (doc) => {
      known(doc);
      return [
        {
          page: 0,
          rect: new Float64Array([40, 600, 20, 20]),
          subtype: 'Highlight',
          contents: 'Check this',
          author: 'Ana',
          date: 'D:20261210090500Z',
          fileDate: 'D:20261210',
          color: 0xffe600,
          resolved: true,
          status: 'Completed',
          annotationId: undefined,
          frozen: 'readOnly',
          textEditable: false,
          replies: [{ contents: 'Fixed', author: 'Ben', date: undefined, fileDate: undefined, free: () => freed.push('reply') }],
          listed: [
            {
              page: 0,
              rect: new Float64Array([40, 600, 20, 20]),
              contents: 'Completed set by Ben',
              author: 'Ben',
              date: undefined,
              annotationId: undefined,
              free: () => freed.push('listed'),
            },
          ],
          free: () => freed.push('thread'),
        },
      ];
    },
    search: (doc, query, matchCase) => {
      readable(doc);
      searched.push(matchCase);
      return [{ pageIndex: 0, lines: new Float32Array([query.length, 0, 0, 0]), free: () => freed.push('match') }];
    },
    pageCharacters: (doc, page): CorePageCharacters => {
      readable(doc);
      // Ten characters on one line; the caret is the point's x.
      return {
        caretAt: (x) => Math.max(0, Math.min(10, Math.round(x))),
        wordAt: (x) => (x < 5 ? new Uint32Array([0, 4]) : undefined),
        textIn: (a, f) => 'abcdefghij'.slice(Math.min(a, f), Math.max(a, f)),
        rectsIn: (a, f) => new Float32Array([Math.min(a, f), 0, Math.abs(f - a), 1]),
        free: () => freed.push(`${doc}/${page}`),
      };
    },
  };
  return { core, edits, closed, freed, searched, saves, refreshed, prepared, applied, styled, formatted, restacked, transformed, cropped, compressions, protections, unprotections, signings, certificates, extractions, exports };
}

describe('documentEngine', () => {
  it('returns a handle per document and keeps an earlier one open', async () => {
    const { core, edits, closed } = fakeCore();
    const engine = documentEngine(core, geometry, edits);
    const a = await engine.open(new Uint8Array([10]));
    const b = await engine.open(new Uint8Array([20]));
    expect(a.handle).not.toBe(b.handle);
    expect(a.info).toEqual({
      pageCount: 1,
      pages: [{ widthPt: 612, heightPt: 792, rotationDegrees: 0, originXPt: 0, originYPt: 0 }],
      pageIds: [100],
      textExtractionAllowed: true,
      documentAssemblyAllowed: true,
      blocks: [{ source: { kind: 'base' }, part: null, start: 0, count: 1 }],
      importRefusal: null,
      annotationEditingAllowed: true,
      formFillAllowed: true,
      printAllowed: true,
    });
    expect(closed).toEqual([]);
    // Each render reaches the document its handle names, not the newest one.
    expect((await engine.renderPage(a.handle, 0, 72)).rgba[0]).toBe(10);
    expect((await engine.renderPage(b.handle, 0, 72)).rgba[0]).toBe(20);
  });

  it('draws the file annotations unless a render asks to leave them out', async () => {
    const { core, edits } = fakeCore();
    const hidden: unknown[] = [];
    const renderPage = core.renderPage.bind(core);
    core.renderPage = (doc, index, dpi, invert, hide) => {
      hidden.push(hide);
      return renderPage(doc, index, dpi, invert, hide);
    };
    const engine = documentEngine(core, geometry, edits);
    const { handle } = await engine.open(new Uint8Array([10]));
    await engine.renderPage(handle, 0, 72);
    await engine.renderPage(handle, 0, 72, {});
    await engine.renderPage(handle, 0, 72, { hideAnnotations: true });
    expect(hidden).toEqual([false, false, true]);
  });

  it('saves the document its handle names, passing the signature acknowledgement', async () => {
    const { core, edits, saves } = fakeCore();
    const engine = documentEngine(core, geometry, edits);
    const a = await engine.open(new Uint8Array([10]));
    const b = await engine.open(new Uint8Array([20]));
    expect(await engine.saveToBytes(b.handle, false)).toEqual(new Uint8Array([20, 0]));
    expect(await engine.saveToBytes(a.handle, true)).toEqual(new Uint8Array([10, 1]));
    expect(saves).toEqual([
      [b.handle, false],
      [a.handle, true],
    ]);
  });

  it("answers the core's encrypted-content rule for the document its handle names", async () => {
    const { core, edits } = fakeCore();
    const engine = documentEngine(core, geometry, edits);
    const plain = await engine.open(new Uint8Array([10]));
    const locked = await engine.open(new Uint8Array([99]));
    expect(await engine.holdsEncryptedContent(plain.handle)).toBe(false);
    expect(await engine.holdsEncryptedContent(locked.handle)).toBe(true);
    await engine.close(locked.handle);
    await expect(engine.holdsEncryptedContent(locked.handle)).rejects.toMatchObject({ name: 'DocumentNotFound' });
  });

  it('lists the presets the core has', async () => {
    const { core, edits } = fakeCore();
    const engine = documentEngine(core, geometry, edits);
    expect(await engine.compressPresets()).toEqual(['lossless', 'balanced', 'small']);
  });

  it('asks the gates of the document its handle names', async () => {
    const plain = fakeCore();
    const engine = documentEngine(plain.core, geometry, plain.edits);
    const { handle } = await engine.open(new Uint8Array([10]));
    expect(await engine.compressionRefusal(handle)).toBeNull();
    expect(await engine.compressionInvalidatesSignatures(handle)).toBe(false);

    const locked = fakeCore({ encrypted: true, signed: true });
    const other = documentEngine(locked.core, geometry, locked.edits);
    const opened = await other.open(new Uint8Array([20]));
    expect(await other.compressionRefusal(opened.handle)).toEqual({ kind: 'encryptedDocumentNotRewritable', message: 'protected' });
    expect(locked.freed).toContain('refusal');
    expect(await other.compressionInvalidatesSignatures(opened.handle)).toBe(true);
  });

  it('compresses the session as it is now, records no step and refreshes nothing', async () => {
    const { core, edits, compressions, refreshed, freed } = fakeCore({ pages: 3 });
    const engine = documentEngine(core, geometry, edits);
    const { handle } = await engine.open(new Uint8Array([10]));
    const removed = await engine.applyEdit(handle, { kind: 'remove', from: 0, count: 1 });
    const refreshes = refreshed.length;

    const compressed = await engine.saveCompressedToBytes(handle, 'balanced', false);
    expect(compressions).toEqual([[handle, 'balanced', false]]);
    expect(compressed.bytes).toEqual(new Uint8Array([10, ...removed.info.pageIds]));
    expect(compressed).toMatchObject({ beforeBytes: 100, afterBytes: 3, savedBytes: 97, reduced: true, refusals: [] });
    expect(freed).toContain('compressed');
    expect(refreshed.length).toBe(refreshes);
    // The history is the one the edit left.
    const undone = await engine.undo(handle);
    expect(undone.info.pageCount).toBe(3);
    expect(undone.canUndo).toBe(false);
  });

  it('passes the signature acknowledgement and forwards the refusal by name', async () => {
    const { core, edits, compressions } = fakeCore({ signed: true });
    const engine = documentEngine(core, geometry, edits);
    const { handle } = await engine.open(new Uint8Array([10]));
    await expect(engine.saveCompressedToBytes(handle, 'small', false)).rejects.toMatchObject({
      name: 'SignaturesWouldBeInvalidated',
    });
    await engine.saveCompressedToBytes(handle, 'small', true);
    expect(compressions).toEqual([[handle, 'small', true]]);
  });

  it('refuses every compress request for a document once it was closed', async () => {
    const { core, edits } = fakeCore();
    const engine = documentEngine(core, geometry, edits);
    const { handle } = await engine.open(new Uint8Array([10]));
    await engine.close(handle);
    for (const request of [
      engine.compressionRefusal(handle),
      engine.compressionInvalidatesSignatures(handle),
      engine.saveCompressedToBytes(handle, 'lossless', false),
    ]) {
      await expect(request).rejects.toMatchObject({ name: 'DocumentNotFound' });
    }
  });

  it('asks the protect gates of the document its handle names', async () => {
    const plain = fakeCore();
    const engine = documentEngine(plain.core, geometry, plain.edits);
    const { handle } = await engine.open(new Uint8Array([10]));
    expect(await engine.protectionRefusal(handle)).toBeNull();
    expect(await engine.protectionInvalidatesSignatures(handle)).toBe(false);

    const restricted = fakeCore({ restricted: true, signed: true });
    const other = documentEngine(restricted.core, geometry, restricted.edits);
    const opened = await other.open(new Uint8Array([20]));
    expect(await other.protectionRefusal(opened.handle)).toBe('this document does not permit protection changes');
    expect(await other.protectionInvalidatesSignatures(opened.handle)).toBe(true);
  });

  it('protects the session as it is now, records no step and refreshes nothing', async () => {
    const { core, edits, protections, refreshed } = fakeCore({ pages: 3 });
    const engine = documentEngine(core, geometry, edits);
    const { handle } = await engine.open(new Uint8Array([10]));
    const removed = await engine.applyEdit(handle, { kind: 'remove', from: 0, count: 1 });
    const refreshes = refreshed.length;

    const bytes = await engine.protectToBytes(handle, { openPassword: 'o', permissionsPassword: 'p' }, false);
    expect(protections).toEqual([[handle, 'o', 'p', false]]);
    expect(bytes).toEqual(new Uint8Array([10, ...removed.info.pageIds]));
    expect(refreshed.length).toBe(refreshes);
    const undone = await engine.undo(handle);
    expect(undone.info.pageCount).toBe(3);
    expect(undone.canUndo).toBe(false);
  });

  it("passes the signature acknowledgement and forwards the core's refusals by name", async () => {
    const { core, edits, protections } = fakeCore({ signed: true });
    const engine = documentEngine(core, geometry, edits);
    const { handle } = await engine.open(new Uint8Array([10]));
    const passwords = { openPassword: 'o', permissionsPassword: 'p' };
    await expect(engine.protectToBytes(handle, passwords, false)).rejects.toMatchObject({
      name: 'SignaturesWouldBeInvalidated',
    });
    await expect(engine.protectToBytes(handle, { openPassword: '', permissionsPassword: 'p' }, true)).rejects.toMatchObject({
      name: 'InvalidPasswords',
      message: 'both open and permissions passwords are required',
    });
    await engine.protectToBytes(handle, passwords, true);
    expect(protections).toEqual([[handle, 'o', 'p', true]]);
  });

  it('refuses every protect request for a document once it was closed', async () => {
    const { core, edits } = fakeCore();
    const engine = documentEngine(core, geometry, edits);
    const { handle } = await engine.open(new Uint8Array([10]));
    await engine.close(handle);
    for (const request of [
      engine.protectionRefusal(handle),
      engine.protectionInvalidatesSignatures(handle),
      engine.protectToBytes(handle, { openPassword: 'o', permissionsPassword: 'p' }, false),
    ]) {
      await expect(request).rejects.toMatchObject({ name: 'DocumentNotFound' });
    }
  });

  it('asks the remove-password gates of the document its handle names', async () => {
    const plain = fakeCore();
    const engine = documentEngine(plain.core, geometry, plain.edits);
    const { handle } = await engine.open(new Uint8Array([10]));
    await expect(engine.unprotectionNeedsPermissionsPassword(handle)).rejects.toMatchObject({
      name: 'UnsupportedOperation',
    });

    const locked = fakeCore({ encrypted: true, signed: true });
    const other = documentEngine(locked.core, geometry, locked.edits);
    const opened = await other.open(new Uint8Array([20]));
    expect(await other.unprotectionNeedsPermissionsPassword(opened.handle)).toBe(true);
    expect(await other.unprotectionInvalidatesSignatures(opened.handle)).toBe(true);
  });

  it('removes the password from the session as it is now, records no step and refreshes nothing', async () => {
    const { core, edits, unprotections, refreshed } = fakeCore({ pages: 3, encrypted: true, signed: true });
    const engine = documentEngine(core, geometry, edits);
    const { handle } = await engine.open(new Uint8Array([10]));
    const removed = await engine.applyEdit(handle, { kind: 'remove', from: 0, count: 1 });
    const refreshes = refreshed.length;

    await expect(engine.unprotectToBytes(handle, 'wrong', true)).rejects.toMatchObject({ name: 'WrongPassword' });
    await expect(engine.unprotectToBytes(handle, 'owner-pw', false)).rejects.toMatchObject({
      name: 'SignaturesWouldBeInvalidated',
    });
    const bytes = await engine.unprotectToBytes(handle, 'owner-pw', true);
    expect(unprotections).toEqual([[handle, 'owner-pw', true]]);
    expect(bytes).toEqual(new Uint8Array([10, ...removed.info.pageIds]));
    expect(refreshed.length).toBe(refreshes);
    const undone = await engine.undo(handle);
    expect(undone.info.pageCount).toBe(3);
  });

  it('refuses every remove-password request for a document once it was closed', async () => {
    const { core, edits } = fakeCore({ encrypted: true });
    const engine = documentEngine(core, geometry, edits);
    const { handle } = await engine.open(new Uint8Array([10]));
    await engine.close(handle);
    for (const request of [
      engine.unprotectionNeedsPermissionsPassword(handle),
      engine.unprotectionInvalidatesSignatures(handle),
      engine.unprotectToBytes(handle, null, false),
    ]) {
      await expect(request).rejects.toMatchObject({ name: 'DocumentNotFound' });
    }
  });

  it("unlocks a certificate into plain identities and frees the core's entry", async () => {
    const { core, edits, freed, certificates } = fakeCore();
    const engine = documentEngine(core, geometry, edits);

    const certificate = await engine.openSigningCertificate(new Uint8Array([0x30]), 'password');

    expect(certificate).toEqual({ id: 3, identities: [{ id: 'key-1', displayName: 'alias', signerName: 'Ana Pérez' }] });
    expect(freed).toContain('certificate');
    expect(certificates.has(3)).toBe(true);
    await expect(engine.openSigningCertificate(new Uint8Array([0x30]), 'nope')).rejects.toMatchObject({ name: 'WrongPassword' });
    expect(await engine.closeSigningCertificate(3)).toBe(true);
    expect(await engine.closeSigningCertificate(3)).toBe(false);
  });

  it('signs a visible box placed on the page as drawn, in PDF space', async () => {
    const { core, edits, signings } = fakeCore({ pages: 2 });
    const engine = documentEngine(core, geometry, edits);
    const { handle } = await engine.open(new Uint8Array([10]));
    expect(await engine.signingRefusal(handle)).toBeNull();

    const bytes = await engine.signToBytes(handle, 3, 'key-1', {
      pageIndex: 1,
      rect: { left: 72, top: 100, width: 200, height: 60 },
      lines: ['Signed by Ana', '2026-12-07'],
      reason: 'Approved',
      location: '',
    });

    expect(bytes).toEqual(new Uint8Array([10, 0x53]));
    // `geometry` maps a drawn point to itself: the box crosses as x, y, width, height.
    expect(signings).toEqual([[handle, 3, 'key-1', 1, [72, 100, 200, 60], ['Signed by Ana', '2026-12-07'], 'Approved', undefined]]);
  });

  it('signs invisibly without a box, and forwards the refusals by name', async () => {
    const { core, edits, signings } = fakeCore();
    const engine = documentEngine(core, geometry, edits);
    const { handle } = await engine.open(new Uint8Array([10]));
    await engine.signToBytes(handle, 3, 'key-1', { pageIndex: 0, rect: null, lines: [] });
    expect(signings[0]?.[4]).toEqual([]);
    await expect(
      engine.signToBytes(handle, 3, 'key-1', { pageIndex: 7, rect: { left: 0, top: 0, width: 10, height: 10 }, lines: [] }),
    ).rejects.toMatchObject({ name: 'PageIndexOutOfBounds' });

    const restricted = fakeCore({ restricted: true });
    const other = documentEngine(restricted.core, geometry, restricted.edits);
    const opened = await other.open(new Uint8Array([20]));
    expect(await other.signingRefusal(opened.handle)).toBe('this document does not permit adding a signature');
    await expect(other.signToBytes(opened.handle, 3, 'key-1', { pageIndex: 0, rect: null, lines: [] })).rejects.toMatchObject({
      name: 'EditNotPermitted',
    });
  });

  it('refuses every signing request for a document once it was closed', async () => {
    const { core, edits } = fakeCore();
    const engine = documentEngine(core, geometry, edits);
    const { handle } = await engine.open(new Uint8Array([10]));
    await engine.close(handle);
    for (const request of [engine.signingRefusal(handle), engine.signToBytes(handle, 3, 'key-1', { pageIndex: 0, rect: null, lines: [] })]) {
      await expect(request).rejects.toMatchObject({ name: 'DocumentNotFound' });
    }
  });

  it('asks the extract gates of the document its handle names', async () => {
    const plain = fakeCore();
    const engine = documentEngine(plain.core, geometry, plain.edits);
    const { handle } = await engine.open(new Uint8Array([10]));
    expect(await engine.extractionRefusal(handle)).toBeNull();
    expect(await engine.extractSourceIsSigned(handle)).toBe(false);

    const restricted = fakeCore({ restricted: true, signed: true });
    const other = documentEngine(restricted.core, geometry, restricted.edits);
    const opened = await other.open(new Uint8Array([20]));
    expect(await other.extractionRefusal(opened.handle)).toBe('this document does not permit extracting its pages');
    expect(await other.extractSourceIsSigned(opened.handle)).toBe(true);
    await expect(other.extractPages(opened.handle, [0])).rejects.toMatchObject({ name: 'UnsupportedOperation' });
  });

  it('extracts the pages of the session as it is now, records no step and refreshes nothing', async () => {
    const { core, edits, extractions, refreshed } = fakeCore({ pages: 3 });
    const engine = documentEngine(core, geometry, edits);
    const { handle } = await engine.open(new Uint8Array([10]));
    const removed = await engine.applyEdit(handle, { kind: 'remove', from: 0, count: 1 });
    const refreshes = refreshed.length;

    const bytes = await engine.extractPages(handle, [1]);
    expect(extractions).toEqual([[handle, [1]]]);
    expect(bytes).toEqual(new Uint8Array([10, removed.info.pageIds[1]!]));
    expect(refreshed.length).toBe(refreshes);
    await expect(engine.extractPages(handle, [5])).rejects.toMatchObject({ name: 'PageIndexOutOfBounds' });
    const undone = await engine.undo(handle);
    expect(undone.info.pageCount).toBe(3);
  });

  it("plans a split by the core's rules as plain parts, and forwards its refusal by name", async () => {
    const { core, edits } = fakeCore();
    const engine = documentEngine(core, geometry, edits);
    expect(await engine.planSplit('1', 3, 'a.pdf')).toEqual([
      { first: 0, last: 0, fileName: 'a.pdf#1' },
      { first: 1, last: 2, fileName: 'a.pdf#2' },
    ]);
    await expect(engine.planSplit('bad', 3, 'a.pdf')).rejects.toMatchObject({
      name: 'InvalidPageSelection',
      message: 'Split position is not valid',
    });
  });

  it('refuses images past the core\'s input limit before copying them into the core', () => {
    const called: unknown[] = [];
    const functions = { imagesToPdf: (...args: unknown[]) => (called.push(args), undefined as never) };
    // Views that claim their size: nothing is read before the refusal.
    const half = { byteLength: IMAGES_TO_PDF_INPUT_LIMIT_BYTES / 2 + 1 } as Uint8Array;
    expect(imagesToPdf(functions, [half, half], { pageSize: 'fit', margin: 'none' })).toEqual({ kind: 'tooLarge' });
    expect(called).toEqual([]);
  });

  it('makes a PDF of images by the core, or names the position of the one it cannot read', async () => {
    const { core, edits } = fakeCore();
    const engine = documentEngine(core, geometry, edits);
    const made = await engine.imagesToPdf([new Uint8Array([1]), new Uint8Array([2])], { pageSize: 'a4', margin: 'small' });
    expect(made.kind).toBe('created');
    expect(made.kind === 'created' && new TextDecoder().decode(made.bytes)).toBe('2:a4:small');
    expect(await engine.imagesToPdf([new Uint8Array([1]), new Uint8Array([0])], { pageSize: 'fit', margin: 'none' })).toEqual({
      kind: 'unreadable',
      index: 1,
      reason: 'not an image',
    });
    expect(await engine.imagesToPdf([new Uint8Array([9])], { pageSize: 'fit', margin: 'none' })).toEqual({ kind: 'tooLarge' });
    await expect(
      engine.imagesToPdf([new Uint8Array([1])], { pageSize: 'bad' as 'fit', margin: 'none' }),
    ).rejects.toMatchObject({ name: 'UnsupportedOperation' });
  });

  it('flattens the session as it is now, records no step and refreshes nothing', async () => {
    const { core, edits, refreshed } = fakeCore({ pages: 3, signed: true });
    const engine = documentEngine(core, geometry, edits);
    const { handle } = await engine.open(new Uint8Array([10]));
    const removed = await engine.applyEdit(handle, { kind: 'remove', from: 0, count: 1 });
    const refreshes = refreshed.length;

    expect(await engine.flattenRefusal(handle)).toBeNull();
    expect(await engine.flattenToBytes(handle)).toEqual({
      bytes: new Uint8Array([10, ...removed.info.pageIds]),
      flattened: 2,
      keptWithoutAppearance: 1,
      keptHidden: 0,
      signed: true,
    });
    expect(refreshed.length).toBe(refreshes);
    expect((await engine.undo(handle)).info.pageCount).toBe(3);

    await engine.close(handle);
    await expect(engine.flattenRefusal(handle)).rejects.toMatchObject({ name: 'DocumentNotFound' });
    await expect(engine.flattenToBytes(handle)).rejects.toMatchObject({ name: 'DocumentNotFound' });
  });

  it("says the core's reason when a document cannot be flattened, and forwards its refusal by name", async () => {
    const { core, edits } = fakeCore({ restricted: true });
    const engine = documentEngine(core, geometry, edits);
    const { handle } = await engine.open(new Uint8Array([10]));
    expect(await engine.flattenRefusal(handle)).toBe('this document does not permit changing its pages or annotations');
    await expect(engine.flattenToBytes(handle)).rejects.toMatchObject({ name: 'EditNotPermitted' });
  });

  it('refuses every extract request for a document once it was closed', async () => {
    const { core, edits } = fakeCore();
    const engine = documentEngine(core, geometry, edits);
    const { handle } = await engine.open(new Uint8Array([10]));
    await engine.close(handle);
    for (const request of [engine.extractionRefusal(handle), engine.extractSourceIsSigned(handle), engine.extractPages(handle, [0])]) {
      await expect(request).rejects.toMatchObject({ name: 'DocumentNotFound' });
    }
  });

  it("lists the export formats this package knows, in the core's order", async () => {
    const { core, edits } = fakeCore();
    const engine = documentEngine(core, geometry, edits);
    expect(await engine.imageExportFormats()).toEqual(['png', 'jpeg']);
  });

  it("reads a page selection by the core's grammar and forwards its refusal by name", async () => {
    const { core, edits } = fakeCore();
    const engine = documentEngine(core, geometry, edits);
    const pages = await engine.parsePageSelection('1-4', 4);
    expect(pages).toEqual([0, 3]);
    expect(Array.isArray(pages)).toBe(true);
    await expect(engine.parsePageSelection('bad', 4)).rejects.toMatchObject({
      name: 'InvalidPageSelection',
      message: 'Page selection is not valid',
    });
  });

  it('names each exported page by the core', async () => {
    const { core, edits } = fakeCore();
    const engine = documentEngine(core, geometry, edits);
    expect(await engine.pageImageFileNames('report.pdf', [0, 2], 12, 'jpeg')).toEqual([
      'report.pdf#1of12.jpeg',
      'report.pdf#3of12.jpeg',
    ]);
  });

  it('asks the raster ceiling of the document its handle names', async () => {
    const { core, edits } = fakeCore({ pages: 3 });
    const engine = documentEngine(core, geometry, edits);
    const { handle } = await engine.open(new Uint8Array([10]));
    expect(await engine.firstPageTooLargeToExport(handle, [0, 2], 400)).toBeNull();
    expect(await engine.firstPageTooLargeToExport(handle, [2, 0], 600)).toBe(2);
  });

  it('exports from a snapshot taken when the export opened, recording and refreshing nothing', async () => {
    const { core, edits, refreshed, exports, freed } = fakeCore({ pages: 3 });
    const engine = documentEngine(core, geometry, edits);
    const { handle, info } = await engine.open(new Uint8Array([10]));
    const opened = await engine.openImageExport(handle);
    // The snapshot's own page count: what an export is planned against.
    expect(opened).toEqual({ handle: 50, pageCount: 3 });
    expect(freed).toContain('export');
    const exportHandle = opened.handle;
    // An edit after the export opened does not reach it.
    await engine.applyEdit(handle, { kind: 'remove', from: 0, count: 1 });
    const refreshes = refreshed.length;

    expect(await engine.exportPageImage(exportHandle, 0, 150, 'png')).toEqual(
      new Uint8Array([10, info.pageIds[0]!, 150, 1]),
    );
    expect(await engine.exportPageImage(exportHandle, 2, 72, 'jpeg')).toEqual(
      new Uint8Array([10, info.pageIds[2]!, 72, 2]),
    );
    expect(refreshed.length).toBe(refreshes);
    expect(await engine.closeImageExport(exportHandle)).toBe(true);
    expect(exports.size).toBe(0);
    expect(await engine.closeImageExport(exportHandle)).toBe(false);
    await expect(engine.exportPageImage(exportHandle, 0, 72, 'png')).rejects.toMatchObject({ name: 'DocumentNotFound' });
  });

  it('prints from a snapshot a restricted document still gives, drawn and closed like an export', async () => {
    const { core, edits, exports, freed } = fakeCore({ pages: 2, restricted: true });
    const engine = documentEngine(core, geometry, edits);
    const { handle, info } = await engine.open(new Uint8Array([10]));
    const opened = await engine.openPrintSnapshot(handle);
    expect(opened).toEqual({ handle: 50, pageCount: 2 });
    expect(freed).toContain('print');
    expect(await engine.exportPageImage(opened.handle, 1, 150, 'png')).toEqual(new Uint8Array([10, info.pageIds[1]!, 150, 1]));
    expect(await engine.closeImageExport(opened.handle)).toBe(true);
    expect(exports.size).toBe(0);
    await engine.close(handle);
    await expect(engine.openPrintSnapshot(handle)).rejects.toMatchObject({ name: 'DocumentNotFound' });
  });

  it('forwards an export the document withholds, and refuses a closed document', async () => {
    const restricted = fakeCore({ restricted: true });
    const engine = documentEngine(restricted.core, geometry, restricted.edits);
    const { handle } = await engine.open(new Uint8Array([10]));
    await expect(engine.openImageExport(handle)).rejects.toMatchObject({ name: 'UnsupportedOperation' });
    await engine.close(handle);
    for (const request of [engine.openImageExport(handle), engine.firstPageTooLargeToExport(handle, [0], 150)]) {
      await expect(request).rejects.toMatchObject({ name: 'DocumentNotFound' });
    }
  });

  it('refuses to save a document once it was closed', async () => {
    const { core, edits } = fakeCore();
    const engine = documentEngine(core, geometry, edits);
    const { handle } = await engine.open(new Uint8Array([10]));
    await engine.close(handle);
    await expect(engine.saveToBytes(handle, false)).rejects.toMatchObject({ name: 'DocumentNotFound' });
  });

  it('refuses to render a document once it was closed', async () => {
    const { core, edits } = fakeCore();
    const engine = documentEngine(core, geometry, edits);
    const { handle } = await engine.open(new Uint8Array([10]));
    await engine.close(handle);
    await expect(engine.renderPage(handle, 0, 72)).rejects.toMatchObject({ name: 'DocumentNotFound' });
  });

  it('closes a document it opened but could not describe', async () => {
    const { core, edits, closed } = fakeCore({ failDimensions: true });
    const engine = documentEngine(core, geometry, edits);
    await expect(engine.open(new Uint8Array([10]))).rejects.toThrow('dimensions failed');
    expect(closed).toEqual([0]);
  });

  it('reports whether the document lets its text be read', async () => {
    const { core, edits } = fakeCore({ restricted: true });
    const { info } = await documentEngine(core, geometry, edits).open(new Uint8Array([10]));
    expect(info.textExtractionAllowed).toBe(false);
  });

  it('places search matches on the drawn page and frees them', async () => {
    const { core, edits, freed } = fakeCore();
    const engine = documentEngine(core, geometry, edits);
    const { handle } = await engine.open(new Uint8Array([10]));
    const hits = await engine.search(handle, 'beta');
    expect(hits).toEqual([{ pageIndex: 0, rects: new Float32Array([1004, 1000, 1000, 1000]) }]);
    expect(freed).toEqual(['match']);
  });

  it('searches as told about case, and with case where nothing was said', async () => {
    const { core, edits, searched } = fakeCore();
    const engine = documentEngine(core, geometry, edits);
    const { handle } = await engine.open(new Uint8Array([10]));
    await engine.search(handle, 'beta');
    await engine.search(handle, 'beta', {});
    await engine.search(handle, 'beta', { matchCase: true });
    await engine.search(handle, 'beta', { matchCase: false });
    expect(searched).toEqual([true, true, true, false]);
  });

  it('selects the text between two points and the word under one', async () => {
    const { core, edits } = fakeCore();
    const engine = documentEngine(core, geometry, edits);
    const { handle } = await engine.open(new Uint8Array([10]));
    // Dragging backwards selects the same text.
    expect(await engine.selectText(handle, 0, { x: 7, y: 0 }, { x: 2, y: 0 })).toEqual({
      text: 'cdefg',
      rects: new Float32Array([1002, 1000, 1005, 1001]),
    });
    expect((await engine.selectWord(handle, 0, { x: 1, y: 0 })).text).toBe('abcd');
    // A click (no drag) and whitespace select nothing.
    expect((await engine.selectText(handle, 0, { x: 3, y: 0 }, { x: 3, y: 0 })).text).toBe('');
    expect((await engine.selectWord(handle, 0, { x: 8, y: 0 })).text).toBe('');
  });

  it("builds a page's characters once and frees them when the document closes", async () => {
    const { core, edits, freed } = fakeCore();
    let built = 0;
    const pageCharacters = core.pageCharacters;
    core.pageCharacters = (doc, page) => (built++, pageCharacters(doc, page));
    const engine = documentEngine(core, geometry, edits);
    const { handle } = await engine.open(new Uint8Array([10]));
    await engine.selectText(handle, 0, { x: 1, y: 0 }, { x: 2, y: 0 });
    await engine.selectText(handle, 0, { x: 1, y: 0 }, { x: 4, y: 0 });
    expect(built).toBe(1);
    await engine.close(handle);
    expect(freed).toEqual([`${handle}/0`]);
  });

  it('refuses every text read of a restricted document as TextExtractionDenied', async () => {
    const { core, edits } = fakeCore({ restricted: true });
    const engine = documentEngine(core, geometry, edits);
    const { handle } = await engine.open(new Uint8Array([10]));
    const denied = { name: 'TextExtractionDenied' };
    await expect(engine.search(handle, 'beta')).rejects.toMatchObject(denied);
    await expect(engine.selectText(handle, 0, { x: 1, y: 0 }, { x: 2, y: 0 })).rejects.toMatchObject(denied);
    await expect(engine.selectWord(handle, 0, { x: 1, y: 0 })).rejects.toMatchObject(denied);
  });

  it('refuses a text read of a closed document or of a page past the end', async () => {
    const { core, edits } = fakeCore();
    const engine = documentEngine(core, geometry, edits);
    const { handle } = await engine.open(new Uint8Array([10]));
    await expect(engine.selectWord(handle, 3, { x: 1, y: 0 })).rejects.toMatchObject({ name: 'PageIndexOutOfBounds' });
    await engine.close(handle);
    await expect(engine.search(handle, 'beta')).rejects.toMatchObject({ name: 'DocumentNotFound' });
  });

  it('reports whether the document lets its pages be reassembled', async () => {
    const { core, edits } = fakeCore({ assembly: false });
    const { info } = await documentEngine(core, geometry, edits).open(new Uint8Array([10]));
    expect(info.documentAssemblyAllowed).toBe(false);
  });

  it('reports whether the document lets itself be printed', async () => {
    const { core, edits } = fakeCore({ print: false });
    const { info } = await documentEngine(core, geometry, edits).open(new Uint8Array([10]));
    expect(info.printAllowed).toBe(false);
  });

  it('applies a page edit, refreshes the preview and answers with the edited pages', async () => {
    const { core, edits, freed, refreshed } = fakeCore({ pages: 3 });
    const engine = documentEngine(core, geometry, edits);
    const { handle } = await engine.open(new Uint8Array([10]));

    const moved = await engine.applyEdit(handle, { kind: 'move', from: 0, count: 1, to: 2 });
    expect(moved.info.pageIds).toEqual([101, 102, 100]);
    expect(moved.info.pageCount).toBe(3);
    expect(moved).toMatchObject({ canUndo: true, canRedo: false });
    // Rendering reads the preview: it must show the edit before anything paints.
    expect(refreshed).toEqual([handle]);
    expect(freed).toContain('edit:move');

    const turned = await engine.applyEdit(handle, { kind: 'rotate', from: 1, count: 2, degrees: 90 });
    expect(turned.info.pages.map((page) => page.rotationDegrees)).toEqual([0, 90, 90]);
    expect(turned.info.pages[1]).toMatchObject({ widthPt: 792, heightPt: 612, rotationDegrees: 90 });

    const removed = await engine.applyEdit(handle, { kind: 'remove', from: 0, count: 2 });
    expect(removed.info.pageIds).toEqual([100]);
    expect(refreshed).toHaveLength(3);
  });

  it('says where each page starts in PDF space', async () => {
    const { core, edits } = fakeCore({ origin: [-20, 7.83] });
    const { info } = await documentEngine(core, geometry, edits).open(new Uint8Array([10]));
    expect(info.pages[0]).toMatchObject({ originXPt: -20, originYPt: 7.83 });
  });

  it('inserts a blank page where asked as one refreshed step with a new page id', async () => {
    const { core, edits, applied, freed, refreshed } = fakeCore({ pages: 2 });
    const engine = documentEngine(core, geometry, edits);
    const { handle } = await engine.open(new Uint8Array([10]));

    const inserted = await engine.applyEdit(handle, { kind: 'insertBlank', at: 1, orientation: 'landscape' });
    expect(applied.at(-1)).toMatchObject({ kind: 'insertBlank', index: 1, landscape: true });
    expect(freed).toContain('edit:insertBlank');
    expect(inserted.info.pageCount).toBe(3);
    expect(inserted.info.pageIds).toEqual([100, 200, 101]);
    expect(inserted.info.pages[1]).toMatchObject({ widthPt: 842, heightPt: 792, rotationDegrees: 0 });
    expect(inserted).toMatchObject({ canUndo: true, canRedo: false });
    expect(refreshed).toEqual([handle]);

    await engine.applyEdit(handle, { kind: 'insertBlank', at: 3, orientation: 'portrait' });
    expect(applied.at(-1)).toMatchObject({ kind: 'insertBlank', index: 3, landscape: false });
    const undone = await engine.undo(handle);
    expect(undone.info.pageIds).toEqual([100, 200, 101]);
  });

  it('passes the core refusal of an insert through by name', async () => {
    const { core, edits } = fakeCore({ pages: 1, assembly: false });
    const engine = documentEngine(core, geometry, edits);
    const { handle } = await engine.open(new Uint8Array([10]));
    await expect(engine.applyEdit(handle, { kind: 'insertBlank', at: 0, orientation: 'portrait' })).rejects.toMatchObject({
      name: 'EditNotPermitted',
    });
  });

  it('steps back and forth through the edits, refreshing the preview each time', async () => {
    const { core, edits, refreshed } = fakeCore({ pages: 2 });
    const engine = documentEngine(core, geometry, edits);
    const { handle } = await engine.open(new Uint8Array([10]));
    await engine.applyEdit(handle, { kind: 'remove', from: 0, count: 1 });

    const undone = await engine.undo(handle);
    expect(undone).toMatchObject({ canUndo: false, canRedo: true });
    expect(undone.info.pageIds).toEqual([100, 101]);
    const redone = await engine.redo(handle);
    expect(redone).toMatchObject({ canUndo: true, canRedo: false });
    expect(redone.info.pageIds).toEqual([101]);
    expect(refreshed).toHaveLength(3);
  });

  it('places text against the edited page sizes and forgets the stale characters', async () => {
    const { core, edits, freed } = fakeCore({ pages: 2 });
    const engine = documentEngine(core, geometry, edits);
    const { handle } = await engine.open(new Uint8Array([10]));
    await engine.selectText(handle, 1, { x: 1, y: 0 }, { x: 2, y: 0 });
    await engine.applyEdit(handle, { kind: 'remove', from: 0, count: 1 });
    // The characters of the old page 2 describe a page that moved.
    expect(freed).toContain(`${handle}/1`);
    await expect(engine.selectWord(handle, 1, { x: 1, y: 0 })).rejects.toMatchObject({ name: 'PageIndexOutOfBounds' });
  });

  it('passes a refusal through and frees the command', async () => {
    const { core, edits, freed, refreshed } = fakeCore({ assembly: false });
    const engine = documentEngine(core, geometry, edits);
    const { handle } = await engine.open(new Uint8Array([10]));
    await expect(engine.applyEdit(handle, { kind: 'rotate', from: 0, count: 1, degrees: 90 })).rejects.toMatchObject({
      name: 'EditNotPermitted',
    });
    expect(freed).toContain('edit:rotate');
    expect(refreshed).toEqual([]);
  });

  it('takes an edit back when the preview cannot show it, so the pages never disagree with the pixels', async () => {
    const { core, edits } = fakeCore({ pages: 2, failRefresh: true });
    const engine = documentEngine(core, geometry, edits);
    const { handle } = await engine.open(new Uint8Array([10]));
    await expect(engine.applyEdit(handle, { kind: 'remove', from: 0, count: 1 })).rejects.toThrow('preview failed');
    expect(core.pageCount(handle)).toBe(2);
    expect(core.canUndo(handle)).toBe(false);
  });

  it('survives two refresh failures in a row, each taking back only its own step', async () => {
    const options = { pages: 3, failRefresh: true };
    const { core, edits, refreshed } = fakeCore(options);
    const engine = documentEngine(core, geometry, edits);
    const { handle } = await engine.open(new Uint8Array([10]));
    await expect(engine.applyEdit(handle, { kind: 'remove', from: 0, count: 1 })).rejects.toThrow('preview failed');
    await expect(engine.applyEdit(handle, { kind: 'move', from: 0, count: 1, to: 2 })).rejects.toThrow('preview failed');
    expect(core.pageIds(handle)).toEqual(new Uint32Array([100, 101, 102]));
    expect(core.canUndo(handle)).toBe(false);
    // Once the preview works again, nothing is left over for it to show.
    options.failRefresh = false;
    expect(core.previewStale(handle)).toBe(false);
    const turned = await engine.applyEdit(handle, { kind: 'rotate', from: 0, count: 1, degrees: 90 });
    expect(turned).toMatchObject({ canUndo: true, canRedo: false });
    expect(refreshed).toEqual([handle]);
  });

  it('undoes nothing, and refreshes nothing, when there is nothing to undo after a failed refresh', async () => {
    const options = { pages: 2, failRefresh: false };
    const { core, edits, refreshed } = fakeCore(options);
    const engine = documentEngine(core, upright, edits);
    const { handle } = await engine.open(new Uint8Array([10]));
    options.failRefresh = true;
    await expect(engine.applyEdit(handle, { kind: 'remove', from: 0, count: 1 })).rejects.toThrow('preview failed');

    const undone = await engine.undo(handle);
    expect(undone).toMatchObject({ canUndo: false });
    expect(undone.info.pageIds).toEqual([100, 101]);
    expect(refreshed).toEqual([]);
  });

  it('keeps an annotation edit made after a failed refresh: it owes the preview nothing', async () => {
    const options = { pages: 2, failRefresh: false };
    const { core, edits, refreshed } = fakeCore(options);
    const engine = documentEngine(core, upright, edits);
    const { handle } = await engine.open(new Uint8Array([10]));
    const box = { left: 72, top: 72, width: 120, height: 30 };
    await engine.applyEdit(handle, { kind: 'addShape', page: 1, rect: box, color: { r: 0, g: 0, b: 0 } });
    options.failRefresh = true;
    await expect(engine.applyEdit(handle, { kind: 'remove', from: 0, count: 1 })).rejects.toThrow('preview failed');

    const added = await engine.applyEdit(handle, { kind: 'addShape', page: 0, rect: box, color: { r: 0, g: 0, b: 0 } });
    expect(added.addedAnnotationId).toBe(1);
    expect(added.annotations.map((a) => a.id)).toEqual([0, 1]);
    expect(added.info.pageIds).toEqual([100, 101]);
    // Undo takes back the user's own steps, newest first, never the reverted page step.
    expect((await engine.undo(handle)).annotations.map((a) => a.id)).toEqual([0]);
    const first = await engine.undo(handle);
    expect(first).toMatchObject({ canUndo: false, annotations: [] });
    expect(first.info.pageIds).toEqual([100, 101]);
    expect(refreshed).toEqual([]);
  });

  it('brings a preview left behind up to date before the step, and never reverts a step it did not take', async () => {
    // A core that over-reports staleness: the worker must not blame the
    // next request for it.
    const options = { pages: 2, failRefresh: true, stickyStale: true };
    const { core, edits, refreshed } = fakeCore(options);
    const engine = documentEngine(core, upright, edits);
    const { handle } = await engine.open(new Uint8Array([10]));
    await expect(engine.applyEdit(handle, { kind: 'remove', from: 0, count: 1 })).rejects.toThrow('preview failed');
    expect(core.previewStale(handle)).toBe(true);

    // Undo still runs while the preview is behind (it may be the way out),
    // but with nothing to undo it takes nothing back: the page step reverted
    // above is not redone as a "revert".
    const undone = await engine.undo(handle);
    expect(undone).toMatchObject({ canUndo: false });
    expect(core.pageIds(handle)).toEqual(new Uint32Array([100, 101]));

    // Any other edit is refused before it records anything.
    const box = { left: 72, top: 72, width: 120, height: 30 };
    await expect(
      engine.applyEdit(handle, { kind: 'addShape', page: 0, rect: box, color: { r: 0, g: 0, b: 0 } }),
    ).rejects.toThrow('preview failed');
    expect(core.canUndo(handle)).toBe(false);

    options.failRefresh = false;
    const added = await engine.applyEdit(handle, { kind: 'addShape', page: 0, rect: box, color: { r: 0, g: 0, b: 0 } });
    expect(added).toMatchObject({ canUndo: true, addedAnnotationId: 0 });
    expect(added.info.pageIds).toEqual([100, 101]);
    // The catch-up, before the step; the shape itself needs none.
    expect(refreshed).toEqual([handle]);
  });

  it('prepares an import source, copying what the core reports and freeing it', async () => {
    const { core, edits, freed, prepared } = fakeCore();
    const engine = documentEngine(core, geometry, edits);
    expect(await engine.prepareImport(new Uint8Array([1, 2]))).toEqual({
      id: 1,
      pageCount: 2,
      warnings: ['a link was dropped'],
    });
    expect(freed).toEqual(['prepared']);
    await engine.discardImport(1);
    expect(prepared.size).toBe(0);
  });

  it('passes a password failure of an import source through by name', async () => {
    const { core, edits } = fakeCore();
    const engine = documentEngine(core, geometry, edits);
    await expect(engine.prepareImport(new Uint8Array([0xee]))).rejects.toMatchObject({ name: 'PasswordRequired' });
    await expect(engine.prepareImport(new Uint8Array([0xee]), 'nope')).rejects.toMatchObject({ name: 'WrongPassword' });
    expect((await engine.prepareImport(new Uint8Array([0xee]), 'secret')).pageCount).toBe(1);
  });

  it('imports a pick as one step, refreshes the preview and answers with the blocks and source ids', async () => {
    const { core, edits, freed, refreshed } = fakeCore({ pages: 2 });
    const engine = documentEngine(core, geometry, edits);
    const { handle } = await engine.open(new Uint8Array([10]));
    const a = await engine.prepareImport(new Uint8Array([1, 1]));
    const b = await engine.prepareImport(new Uint8Array([1]));

    const imported = await engine.importPrepared(handle, [a.id, b.id], 1);
    expect(imported.sourceIds).toEqual([1, 2]);
    expect(imported).toMatchObject({ canUndo: true, canRedo: false });
    expect(imported.info.pageIds).toEqual([100, 200, 201, 202, 101]);
    expect(imported.info.blocks).toEqual([
      { source: { kind: 'base' }, part: null, start: 0, count: 1 },
      { source: { kind: 'imported', id: 1 }, part: null, start: 1, count: 2 },
      { source: { kind: 'imported', id: 2 }, part: null, start: 3, count: 1 },
      { source: { kind: 'base' }, part: null, start: 4, count: 1 },
    ]);
    expect(refreshed).toEqual([handle]);
    expect(freed).toContain('imported');

    const undone = await engine.undo(handle);
    expect(undone.info.pageIds).toEqual([100, 101]);
  });

  it('reports why a document refuses an import, and passes the refusal through', async () => {
    const { core, edits, refreshed } = fakeCore({ assembly: false });
    const engine = documentEngine(core, geometry, edits);
    const { handle, info } = await engine.open(new Uint8Array([10]));
    expect(info.importRefusal).toBe('no assembly');
    const source = await engine.prepareImport(new Uint8Array([1]));
    await expect(engine.importPrepared(handle, [source.id], 0)).rejects.toMatchObject({ name: 'EditNotPermitted' });
    expect(refreshed).toEqual([]);
  });

  it('takes an import back when the preview cannot show it', async () => {
    const { core, edits } = fakeCore({ pages: 1, failRefresh: true });
    const engine = documentEngine(core, geometry, edits);
    const { handle } = await engine.open(new Uint8Array([10]));
    const source = await engine.prepareImport(new Uint8Array([1]));
    await expect(engine.importPrepared(handle, [source.id], 1)).rejects.toThrow('preview failed');
    expect(core.pageCount(handle)).toBe(1);
  });

  it('duplicates pages as one step, refreshes the preview and says what the copies lack and are copies of', async () => {
    const { core, edits, refreshed } = fakeCore({ pages: 3 });
    const engine = documentEngine(core, geometry, edits);
    const { handle } = await engine.open(new Uint8Array([10]));

    const duplicated = await engine.duplicatePages(handle, 0, 2);
    expect(duplicated).toMatchObject({ canUndo: true, notes: ['links', 'fields'] });
    expect(duplicated.info.blocks.map((block) => block.source)).toEqual([
      { kind: 'base' },
      { kind: 'imported', id: 1, copyOf: { kind: 'base' } },
      { kind: 'base' },
    ]);
    expect(duplicated.info.pageIds).toEqual([100, 101, 200, 201, 102]);
    expect(refreshed).toEqual([handle]);

    const undone = await engine.undo(handle);
    expect(undone.info.pageIds).toEqual([100, 101, 102]);
    expect(undone.canUndo).toBe(false);
  });

  it('says which added PDF a copy of its page is of', async () => {
    const { core, edits } = fakeCore({ pages: 1 });
    const engine = documentEngine(core, geometry, edits);
    const { handle } = await engine.open(new Uint8Array([10]));
    const source = await engine.prepareImport(new Uint8Array([1]));
    const { sourceIds } = await engine.importPrepared(handle, [source.id], 1);
    const { info } = await engine.duplicatePages(handle, 1, 1);
    expect(info.blocks.at(-1)!.source).toMatchObject({ copyOf: { kind: 'imported', id: sourceIds[0] } });
  });

  it('takes a duplicated page back when the preview cannot show it, and passes a refusal through', async () => {
    const failing = fakeCore({ pages: 1, failRefresh: true });
    const engine = documentEngine(failing.core, geometry, failing.edits);
    const { handle } = await engine.open(new Uint8Array([10]));
    await expect(engine.duplicatePages(handle, 0, 1)).rejects.toThrow('preview failed');
    expect(failing.core.pageCount(handle)).toBe(1);

    const refusing = fakeCore({ assembly: false });
    const other = documentEngine(refusing.core, geometry, refusing.edits);
    const opened = await other.open(new Uint8Array([10]));
    await expect(other.duplicatePages(opened.handle, 0, 1)).rejects.toMatchObject({ name: 'EditNotPermitted' });
    await other.close(opened.handle);
    await expect(other.duplicatePages(opened.handle, 0, 1)).rejects.toMatchObject({ name: 'DocumentNotFound' });
  });

  it('refuses an edit of a closed document', async () => {
    const { core, edits } = fakeCore();
    const engine = documentEngine(core, geometry, edits);
    const { handle } = await engine.open(new Uint8Array([10]));
    await engine.close(handle);
    await expect(engine.undo(handle)).rejects.toMatchObject({ name: 'DocumentNotFound' });
  });
});

describe('documentEngine annotations', () => {
  const yellow = { r: 255, g: 255, b: 0 };
  const box = { left: 72, top: 72, width: 120, height: 30 };
  /** `box` in the upright fake's PDF space: y flipped on a 792 pt page. */
  const pdfBox = [72, 690, 120, 30];

  it('adds markup on the page as drawn as one step, with no refresh, and answers with the snapshot and its id', async () => {
    const { core, edits, applied, freed, refreshed } = fakeCore({ pages: 2 });
    const engine = documentEngine(core, upright, edits);
    const { handle, info } = await engine.open(new Uint8Array([10]));
    expect(info.annotationEditingAllowed).toBe(true);

    const added = await engine.applyEdit(handle, { kind: 'addMarkup', page: 1, markup: 'highlight', rect: box, color: yellow });

    expect(applied.at(-1)).toMatchObject({ op: 'addHighlight', args: [1, ...pdfBox, 0xffff00] });
    expect(added).toMatchObject({ canUndo: true, canRedo: false, addedAnnotationId: 0 });
    expect(added.annotations).toEqual([{ kind: 'highlight', id: 0, pageIndex: 1, rect: box, color: yellow }]);
    // The preview leaves annotations out: nothing to reopen.
    expect(refreshed).toEqual([]);
    expect(freed).toEqual(['edit:addHighlight', 'annotation:0']);
  });

  it('sends each markup kind to its own constructor', async () => {
    const { core, edits, applied } = fakeCore();
    const engine = documentEngine(core, upright, edits);
    const { handle } = await engine.open(new Uint8Array([10]));
    await engine.applyEdit(handle, { kind: 'addMarkup', page: 0, markup: 'underline', rect: box, color: yellow });
    await engine.applyEdit(handle, { kind: 'addMarkup', page: 0, markup: 'strikeout', rect: box, color: yellow });
    expect(applied.map((edit) => edit.kind === 'annotation' && edit.op)).toEqual(['addUnderline', 'addStrikeout']);
    const { annotations } = await engine.undo(handle);
    expect(annotations.map((a) => a.kind)).toEqual(['underline']);
  });

  it('refreshes across a mixed history only on the page steps, and the snapshot follows the page', async () => {
    const { core, edits, refreshed } = fakeCore({ pages: 2 });
    const engine = documentEngine(core, upright, edits);
    const { handle } = await engine.open(new Uint8Array([10]));
    await engine.applyEdit(handle, { kind: 'addMarkup', page: 0, markup: 'highlight', rect: box, color: yellow });

    const moved = await engine.applyEdit(handle, { kind: 'move', from: 0, count: 1, to: 1 });
    expect(refreshed).toHaveLength(1);
    expect(moved.addedAnnotationId).toBeNull();
    expect(moved.annotations[0]).toMatchObject({ id: 0, pageIndex: 1, rect: box });

    const undoneMove = await engine.undo(handle);
    expect(refreshed).toHaveLength(2);
    expect(undoneMove.annotations[0]).toMatchObject({ pageIndex: 0 });

    const undoneMarkup = await engine.undo(handle);
    expect(undoneMarkup.annotations).toEqual([]);
    expect(undoneMarkup.addedAnnotationId).toBeNull();
    await engine.redo(handle);
    expect(refreshed).toHaveLength(2);
    const redoneMove = await engine.redo(handle);
    expect(refreshed).toHaveLength(3);
    expect(redoneMove.annotations[0]).toMatchObject({ pageIndex: 1 });
  });

  it('converts and decodes every kind, on the page as drawn', async () => {
    const { core, edits, applied, freed } = fakeCore();
    const engine = documentEngine(core, upright, edits);
    const { handle } = await engine.open(new Uint8Array([10]));
    const image = new Uint8Array([137, 80]);
    const plain = { widthPt: 1, opacityPercent: 100, dash: 'solid' };
    const steps = [
      { kind: 'addShape', page: 0, rect: box, color: yellow },
      { kind: 'addInk', page: 0, points: [{ x: 10, y: 20 }, { x: 30, y: 50 }], color: yellow },
      { kind: 'addNote', page: 0, rect: box, contents: 'Call back' },
      { kind: 'addFreeText', page: 0, rect: box, contents: 'Hello box' },
      { kind: 'addStamp', page: 0, rect: box, image },
    ] as const;
    let last;
    for (const step of steps) last = await engine.applyEdit(handle, step);

    expect(applied.map((edit) => edit.kind === 'annotation' && edit.args)).toEqual([
      // No stroke asked for: the core's own default.
      [0, ...pdfBox, 0xffff00, undefined, undefined, undefined],
      [0, new Float64Array([10, 772, 30, 742]), 0xffff00, undefined, undefined, undefined],
      [0, ...pdfBox, 'Call back'],
      // No look asked for: the core's own default.
      [0, ...pdfBox, 'Hello box', undefined, undefined, undefined],
      [0, image, ...pdfBox],
    ]);
    expect(last!.annotations).toEqual([
      { kind: 'shape', id: 0, pageIndex: 0, rect: box, color: yellow, stroke: plain },
      { kind: 'ink', id: 1, pageIndex: 0, points: [{ x: 10, y: 20 }, { x: 30, y: 50 }], color: yellow, stroke: plain },
      { kind: 'note', id: 2, pageIndex: 0, rect: box, contents: 'Call back' },
      {
        kind: 'freeText',
        id: 3,
        pageIndex: 0,
        rect: box,
        contents: 'Hello box',
        style: { font: 'helvetica', sizePt: 12, color: { r: 0, g: 0, b: 0 } },
        layout: {
          fontSizePt: 12,
          lines: [
            { text: 'Hello', xPt: 2, baselineFromTopPt: 11 },
            { text: 'box', xPt: 2, baselineFromTopPt: 25 },
          ],
          overflow: false,
        },
      },
      { kind: 'stamp', id: 4, pageIndex: 0, rect: box },
    ]);
    expect(freed).toContain('layout');
    expect(last!.addedAnnotationId).toBe(4);
  });

  it('moves and resizes on the page as drawn', async () => {
    const { core, edits, applied } = fakeCore();
    const engine = documentEngine(core, upright, edits);
    const { handle } = await engine.open(new Uint8Array([10]));
    await engine.applyEdit(handle, { kind: 'addShape', page: 0, rect: box, color: yellow });

    const moved = await engine.applyEdit(handle, { kind: 'moveAnnotation', id: 0, dx: 5, dy: 10 });
    // Down the drawn page is down the PDF y axis.
    expect(applied.at(-1)).toMatchObject({ op: 'moveAnnotation', args: [0, 5, -10] });
    expect(moved.annotations[0]).toMatchObject({ rect: { left: 77, top: 82, width: 120, height: 30 } });

    const bigger = { left: 10, top: 20, width: 200, height: 100 };
    const resized = await engine.applyEdit(handle, { kind: 'resizeAnnotation', id: 0, rect: bigger });
    expect(applied.at(-1)).toMatchObject({ op: 'resizeAnnotation', args: [0, 10, 672, 200, 100] });
    expect(resized.annotations[0]).toMatchObject({ rect: bigger });
  });

  it('duplicates by an offset on the page as drawn and names the copy', async () => {
    const { core, edits, applied } = fakeCore();
    const engine = documentEngine(core, upright, edits);
    const { handle } = await engine.open(new Uint8Array([10]));
    await engine.applyEdit(handle, { kind: 'addShape', page: 0, rect: box, color: yellow });

    const copied = await engine.applyEdit(handle, { kind: 'duplicateAnnotation', id: 0, dx: 10, dy: 10 });

    expect(applied.at(-1)).toMatchObject({ op: 'duplicateAnnotation', args: [0, 10, -10] });
    expect(copied.addedAnnotationId).toBe(1);
    expect(copied.annotations).toMatchObject([
      { id: 0, rect: box },
      { id: 1, rect: { ...box, left: box.left + 10, top: box.top + 10 } },
    ]);
  });

  it('adds a shape and ink with a stroke, and changes the parts of it that are named', async () => {
    const { core, edits, applied } = fakeCore();
    const engine = documentEngine(core, upright, edits);
    const { handle } = await engine.open(new Uint8Array([10]));
    const stroke = { widthPt: 4, opacityPercent: 50, dash: 'dashed' } as const;
    await engine.applyEdit(handle, { kind: 'addShape', page: 0, rect: box, color: yellow, stroke });
    await engine.applyEdit(handle, {
      kind: 'addInk',
      page: 0,
      points: [{ x: 10, y: 20 }, { x: 30, y: 50 }],
      color: yellow,
      stroke: { dash: 'dotted' },
    });
    const { annotations } = await engine.applyEdit(handle, { kind: 'restrokeAnnotation', id: 0, stroke: { opacityPercent: 25 } });
    expect(applied.map((edit) => edit.kind === 'annotation' && edit.args.slice(-3))).toEqual([
      [4, 50, 'dashed'],
      [undefined, undefined, 'dotted'],
      [undefined, 25, undefined],
    ]);
    expect(annotations).toMatchObject([
      { stroke: { widthPt: 4, opacityPercent: 25, dash: 'dashed' } },
      { stroke: { widthPt: 1, opacityPercent: 100, dash: 'dotted' } },
    ]);
  });

  it('adds a text box in a look, and changes the parts of it that are named', async () => {
    const { core, edits, applied } = fakeCore();
    const engine = documentEngine(core, upright, edits);
    const { handle } = await engine.open(new Uint8Array([10]));
    const style = { font: 'courier', sizePt: 14.5, color: { r: 300, g: -4, b: 127.6 } } as const;
    const added = await engine.applyEdit(handle, { kind: 'addFreeText', page: 0, rect: box, contents: 'Hello', style });
    expect(added.annotations).toMatchObject([{ style: { font: 'courier', sizePt: 14.5, color: { r: 255, g: 0, b: 128 } } }]);

    await engine.applyEdit(handle, { kind: 'restyleFreeText', id: 0, style: { sizePt: 20 } });
    const { annotations } = await engine.applyEdit(handle, { kind: 'restyleFreeText', id: 0, style: { color: yellow } });
    expect(applied.map((edit) => edit.kind === 'annotation' && edit.args.slice(-3))).toEqual([
      ['courier', 14.5, 0xff0080],
      [undefined, 20, undefined],
      [undefined, undefined, 0xffff00],
    ]);
    expect(annotations).toMatchObject([{ style: { font: 'courier', sizePt: 20, color: yellow } }]);
  });

  it('passes recolour, retext and removal through by id', async () => {
    const { core, edits, applied } = fakeCore();
    const engine = documentEngine(core, upright, edits);
    const { handle } = await engine.open(new Uint8Array([10]));
    await engine.applyEdit(handle, { kind: 'addFreeText', page: 0, rect: box, contents: 'old' });
    await engine.applyEdit(handle, { kind: 'recolorAnnotation', id: 0, color: { r: 300, g: -4, b: 127.6 } });
    await engine.applyEdit(handle, { kind: 'retextAnnotation', id: 0, contents: 'new' });
    const removed = await engine.applyEdit(handle, { kind: 'removeAnnotation', id: 0 });
    expect(applied.slice(1).map((edit) => edit.kind === 'annotation' && [edit.op, ...edit.args])).toEqual([
      ['recolorAnnotation', 0, 0xff0080],
      ['retextAnnotation', 0, 'new'],
      ['removeAnnotation', 0],
    ]);
    expect(removed.annotations).toEqual([]);
  });

  it('passes what is done to a comment thread through by the id of its comment', async () => {
    const { core, edits, applied } = fakeCore();
    const engine = documentEngine(core, upright, edits);
    const { handle } = await engine.open(new Uint8Array([10]));
    await engine.applyEdit(handle, { kind: 'addNote', page: 0, rect: box, contents: 'old' });
    await engine.applyEdit(handle, { kind: 'addCommentReply', id: 0, contents: 'Yes\nand no' });
    await engine.applyEdit(handle, { kind: 'setCommentResolved', id: 0, resolved: true });
    const { annotations } = await engine.applyEdit(handle, { kind: 'setCommentText', id: 0, contents: 'new' });
    expect(annotations).toMatchObject([{ kind: 'note', contents: 'new' }]);
    await engine.applyEdit(handle, { kind: 'removeCommentThread', id: 0 });
    expect(applied.slice(1).map((edit) => edit.kind === 'annotation' && [edit.op, ...edit.args])).toEqual([
      ['addCommentReply', 0, 'Yes\nand no'],
      ['setCommentResolved', 0, true],
      ['setCommentText', 0, 'new'],
      ['removeCommentThread', 0],
    ]);
  });

  it("leaves the order of refusals to the core: the permission before the page or the id", async () => {
    const { core, edits, freed, applied, refreshed } = fakeCore({ annotate: false });
    const engine = documentEngine(core, upright, edits);
    const { handle, info } = await engine.open(new Uint8Array([10]));
    expect(info.annotationEditingAllowed).toBe(false);
    await expect(
      engine.applyEdit(handle, { kind: 'addMarkup', page: 9, markup: 'highlight', rect: box, color: yellow }),
    ).rejects.toMatchObject({ name: 'EditNotPermitted' });
    expect(freed).toContain('edit:addHighlight');
    expect(applied).toHaveLength(1);
    expect(refreshed).toEqual([]);
  });

  it('sends a page past the end or an unknown id as given, for the core to name', async () => {
    const { core, edits, applied } = fakeCore();
    const engine = documentEngine(core, upright, edits);
    const { handle } = await engine.open(new Uint8Array([10]));
    await expect(
      engine.applyEdit(handle, { kind: 'addMarkup', page: 3, markup: 'highlight', rect: box, color: yellow }),
    ).rejects.toMatchObject({ name: 'PageIndexOutOfBounds' });
    expect(applied.at(-1)).toMatchObject({ args: [3, 72, 72, 120, 30, 0xffff00] });
    await expect(engine.applyEdit(handle, { kind: 'removeAnnotation', id: 9 })).rejects.toMatchObject({
      name: 'AnnotationNotFound',
    });
    expect(applied.at(-1)).toMatchObject({ args: [9] });
  });

  it('refuses to move, resize or duplicate an annotation the snapshot does not hold: its drawn geometry has no page', async () => {
    const { core, edits, applied } = fakeCore({ pages: 2 });
    const engine = documentEngine(core, upright, edits);
    const { handle } = await engine.open(new Uint8Array([10]));
    await engine.applyEdit(handle, { kind: 'addShape', page: 1, rect: box, color: yellow });
    // Its page goes; the core still holds the annotation for an undo.
    const removed = await engine.applyEdit(handle, { kind: 'remove', from: 1, count: 1 });
    expect(removed.annotations).toEqual([]);
    const sent = applied.length;

    await expect(engine.applyEdit(handle, { kind: 'moveAnnotation', id: 0, dx: 5, dy: 10 })).rejects.toMatchObject({
      name: 'AnnotationNotFound',
    });
    await expect(engine.applyEdit(handle, { kind: 'resizeAnnotation', id: 0, rect: box })).rejects.toMatchObject({
      name: 'AnnotationNotFound',
    });
    await expect(engine.applyEdit(handle, { kind: 'moveAnnotation', id: 9, dx: 5, dy: 10 })).rejects.toMatchObject({
      name: 'AnnotationNotFound',
    });
    await expect(engine.applyEdit(handle, { kind: 'duplicateAnnotation', id: 0, dx: 5, dy: 10 })).rejects.toMatchObject({
      name: 'AnnotationNotFound',
    });
    // Nothing reached the core, so nothing was recorded.
    expect(applied).toHaveLength(sent);
    const undone = await engine.undo(handle);
    expect(undone.info.pageIds).toEqual([100, 101]);
    expect(undone.annotations[0]).toMatchObject({ id: 0, rect: box });
  });

  it('leaves a move of an annotation it cannot place to the core on a document that refuses annotation edits', async () => {
    const { core, edits, applied } = fakeCore({ annotate: false });
    const engine = documentEngine(core, upright, edits);
    const { handle } = await engine.open(new Uint8Array([10]));
    await expect(engine.applyEdit(handle, { kind: 'moveAnnotation', id: 9, dx: 3, dy: 4 })).rejects.toMatchObject({
      name: 'EditNotPermitted',
    });
    await expect(engine.applyEdit(handle, { kind: 'resizeAnnotation', id: 9, rect: box })).rejects.toMatchObject({
      name: 'EditNotPermitted',
    });
    expect(applied).toHaveLength(2);
  });

  it('lists the comments on the page as drawn, an absent author or id as null', async () => {
    const { core, edits, freed } = fakeCore();
    const engine = documentEngine(core, upright, edits);
    const { handle } = await engine.open(new Uint8Array([10]));
    await engine.applyEdit(handle, { kind: 'addNote', page: 0, rect: box, contents: 'Mine' });

    expect(await engine.comments(handle)).toEqual([
      {
        pageIndex: 0,
        rect: { left: 40, top: 172, width: 20, height: 20 },
        contents: 'Check this',
        author: 'Ana',
        date: 'D:20261008',
        annotationId: null,
      },
      { pageIndex: 0, rect: box, contents: 'Mine', author: null, date: null, annotationId: 0 },
    ]);
    expect(freed.filter((entry) => entry === 'comment')).toHaveLength(2);
  });

  it('lists the comment threads on the page as drawn, and refuses a closed document', async () => {
    const { core, edits, freed } = fakeCore();
    const engine = documentEngine(core, upright, edits);
    const { handle } = await engine.open(new Uint8Array([10]));

    expect(await engine.commentThreads(handle)).toEqual([
      {
        pageIndex: 0,
        rect: { left: 40, top: 172, width: 20, height: 20 },
        subtype: 'Highlight',
        contents: 'Check this',
        author: 'Ana',
        date: 'D:20261210090500Z',
        fileDate: 'D:20261210',
        color: { r: 255, g: 230, b: 0 },
        resolved: true,
        status: 'Completed',
        annotationId: null,
        frozen: 'readOnly',
        textEditable: false,
        replies: [{ contents: 'Fixed', author: 'Ben', date: null, fileDate: null }],
        listed: [{ contents: 'Completed set by Ben', author: 'Ben' }],
      },
    ]);
    expect(freed.filter((entry) => ['thread', 'reply', 'listed'].includes(entry as string))).toEqual(['reply', 'listed', 'thread']);
    await engine.close(handle);
    await expect(engine.commentThreads(handle)).rejects.toMatchObject({ name: 'DocumentNotFound' });
  });

  it('answers the snapshot on request, and refuses a closed document', async () => {
    const { core, edits } = fakeCore();
    const engine = documentEngine(core, upright, edits);
    const { handle } = await engine.open(new Uint8Array([10]));
    expect(await engine.annotations(handle)).toEqual([]);
    await engine.applyEdit(handle, { kind: 'addShape', page: 0, rect: box, color: yellow });
    expect(await engine.annotations(handle)).toHaveLength(1);
    await engine.close(handle);
    await expect(engine.annotations(handle)).rejects.toMatchObject({ name: 'DocumentNotFound' });
    await expect(engine.comments(handle)).rejects.toMatchObject({ name: 'DocumentNotFound' });
  });

  it('lays out free text, and passes EncodingGap through', async () => {
    const { core, edits } = fakeCore();
    const engine = documentEngine(core, upright, edits);
    expect(await engine.freeTextLayout('Hi there', 100, 40)).toEqual({
      fontSizePt: 12,
      lines: [
        { text: 'Hi', xPt: 2, baselineFromTopPt: 11 },
        { text: 'there', xPt: 2, baselineFromTopPt: 25 },
      ],
      overflow: false,
    });
    await expect(engine.freeTextLayout('日', 100, 40)).rejects.toMatchObject({ name: 'EncodingGap' });
  });

  it("asks the core to place a stamp at the anchor in PDF space, and draws the core's box", async () => {
    const { core, edits } = fakeCore({ pages: 2 });
    const anchors: [number, number][] = [];
    const functions: CoreFunctions = {
      ...upright,
      stampPlacement: (image, x, y) => (anchors.push([x, y]), annotationFunctions.stampPlacement(image, x, y)),
    };
    const engine = documentEngine(core, functions, edits);
    const { handle } = await engine.open(new Uint8Array([10]));
    const image = new Uint8Array([1]);
    // The core's box hangs below the anchor in PDF space: drawn, below and right of it.
    expect(await engine.stampPlacement(handle, 0, image, { x: 50, y: 60 })).toEqual({
      left: 50,
      top: 60,
      width: 144,
      height: 72,
    });
    expect(anchors).toEqual([[50, 732]]);
    await expect(engine.stampPlacement(handle, 2, image, { x: 0, y: 0 })).rejects.toMatchObject({
      name: 'PageIndexOutOfBounds',
    });
  });
});

describe('documentEngine forms', () => {
  const name = (fields: readonly { name: string }[]) => fields.find((field) => field.name === 'name');

  it("lists the opened file's fields and says whether they may be filled in", async () => {
    const { core, edits, freed } = fakeCore({ form: true });
    const engine = documentEngine(core, upright, edits);
    const { handle, info } = await engine.open(new Uint8Array([10]));
    expect(info.formFillAllowed).toBe(true);

    const fields = await engine.formFields(handle);
    expect(fields).toEqual([
      {
        id: 0,
        pageIndex: 0,
        name: 'name',
        rect: { left: 72, top: 90, width: 240, height: 22 },
        existing: true,
        kind: 'text',
        multiline: false,
        maxLength: null,
        value: 'Ada',
      },
      {
        id: 1,
        pageIndex: 0,
        name: 'agree',
        rect: { left: 72, top: 90, width: 240, height: 22 },
        existing: true,
        kind: 'checkbox',
        checked: true,
      },
    ]);
    expect(freed).toEqual(['field:0', 'field:1']);
  });

  it('reads the signatures with the trust list packed for the core, and frees what it handed over', async () => {
    const { core, edits, freed } = fakeCore();
    const engine = documentEngine(core, upright, edits);
    const { handle } = await engine.open(new Uint8Array([10]));
    const read = await engine.readSignatures(handle, [new Uint8Array([1, 2]), new Uint8Array([3])]);
    expect(read).toEqual({
      pendingEdits: false,
      signatures: [
        {
          fieldName: '1.2.3|2.1',
          pageIndex: 0,
          signerName: 'Ana',
          reason: null,
          location: null,
          signedAt: 1_000,
          signedAtSource: 'signer',
          status: 'valid',
          problem: null,
          unsupportedReason: null,
          identity: 'trusted',
          identityProblem: null,
          signerCertificate: new Uint8Array([0x30]),
        },
      ],
    });
    expect(freed).toEqual(expect.arrayContaining(['signature', 'signatures']));
    expect((await engine.readSignatures(handle, [])).signatures[0]!.identity).toBe('notTrusted');
    await expect(engine.readSignatures(99, [])).rejects.toMatchObject({ name: 'DocumentNotFound' });
  });

  it('describes a certificate for the trust list, or answers null', async () => {
    const { core, edits } = fakeCore();
    const engine = documentEngine(core, upright, edits);
    expect(await engine.describeCertificate(new Uint8Array([0x30, 0]))).toEqual({
      commonName: 'CN 2',
      subject: 'CN=x',
      notAfter: 5_000,
      der: new Uint8Array([0x30, 0]),
    });
    expect(await engine.describeCertificate(new Uint8Array([1]))).toBeNull();
  });

  it("reads the document's properties with absent keys as null, and frees the core's entry", async () => {
    const { core, edits, freed } = fakeCore();
    const engine = documentEngine(core, upright, edits);
    const { handle } = await engine.open(new Uint8Array([10]));
    expect(await engine.documentProperties(handle)).toEqual({
      title: 'Report',
      author: null,
      subject: 'Q3',
      keywords: null,
      creator: null,
      producer: 'Vitela',
    });
    expect(freed).toContain('properties');
    expect(await engine.metadataRefusal(handle)).toBeNull();
    await expect(engine.documentProperties(99)).rejects.toMatchObject({ name: 'DocumentNotFound' });
  });

  it("answers the core's watermark defaults as plain values", async () => {
    const { core, edits } = fakeCore();
    const engine = documentEngine(core, upright, edits);
    expect(await engine.watermarkDefaults()).toEqual({
      fontSize: 60,
      textOpacity: 0.3,
      textRotationDegrees: 45,
      textBehind: false,
      pictureScale: 0.5,
      pictureOpacity: 0.3,
      pictureRotationDegrees: 0,
      pictureBehind: true,
    });
  });

  it('records a text and a picture watermark as one step each, refreshing the preview', async () => {
    const { core, edits, applied, freed, refreshed } = fakeCore();
    const engine = documentEngine(core, upright, edits);
    const { handle } = await engine.open(new Uint8Array([10]));
    expect(await engine.watermarkRefusal(handle)).toBeNull();
    const edited = await engine.applyEdit(handle, {
      kind: 'addWatermark',
      pages: [0, 2],
      mark: { kind: 'text', text: 'DRAFT', fontSize: 72 },
      opacity: 0.4,
      rotationDegrees: 30,
      behind: false,
    });
    const last = applied.at(-1) as Extract<FakeEdit, { kind: 'watermark' }>;
    expect(last.op).toBe('addTextWatermark');
    expect(last.args).toEqual([new Uint32Array([0, 2]), 'DRAFT', 72, 0.4, 30, false]);
    expect(freed).toContain('edit:watermark');
    expect(edited).toMatchObject({ canUndo: true, addedAnnotationId: null });
    expect(edited.paintRevision).toBeGreaterThan(0);
    expect(refreshed).toEqual([handle]);
    // The undo goes back to the pixels the file had; the redo to the stamp's.
    expect((await engine.undo(handle)).paintRevision).toBe(0);
    expect((await engine.redo(handle)).paintRevision).toBe(edited.paintRevision);

    const image = new Uint8Array([0x89, 0x50, 0x4e, 0x47]);
    await engine.applyEdit(handle, {
      kind: 'addWatermark',
      pages: [1],
      mark: { kind: 'picture', image, scale: 0.6 },
      opacity: 0.3,
      rotationDegrees: 0,
      behind: true,
    });
    const picture = applied.at(-1) as Extract<FakeEdit, { kind: 'watermark' }>;
    expect(picture.op).toBe('addPictureWatermark');
    expect(picture.args).toEqual([new Uint32Array([1]), image, 0.6, 0.3, 0, true]);
  });

  it("refuses a watermark in the core's words when the document withholds modification", async () => {
    const { core, edits } = fakeCore({ restricted: true });
    const engine = documentEngine(core, upright, edits);
    const { handle } = await engine.open(new Uint8Array([10]));
    expect(await engine.watermarkRefusal(handle)).toBe('content editing is not permitted');
    await expect(
      engine.applyEdit(handle, {
        kind: 'addWatermark',
        pages: [0],
        mark: { kind: 'text', text: 'DRAFT', fontSize: 60 },
        opacity: 0.3,
        rotationDegrees: 45,
        behind: false,
      }),
    ).rejects.toMatchObject({ name: 'EditNotPermitted' });
    expect(core.canUndo(handle)).toBe(false);
    await expect(engine.watermarkRefusal(99)).rejects.toMatchObject({ name: 'DocumentNotFound' });
  });

  it('reads a page\'s content on the page as drawn, freeing every entry', async () => {
    const { core, edits, freed } = fakeCore();
    const engine = documentEngine(core, upright, edits);
    const { handle } = await engine.open(new Uint8Array([10]));
    expect(await engine.contentEditingRefusal(handle)).toBeNull();
    expect(await engine.contentBaseGeneration(handle)).toBe(3);

    const content = await engine.readPageContent(handle, 0);
    expect(content.runs).toEqual([
      {
        kind: 'run',
        id: 0,
        pageIndex: 0,
        rect: { left: 72, top: 80, width: 30, height: 12 },
        fontName: 'F1',
        fontKind: 'standard14',
        text: 'Hello',
        editable: true,
        pending: false,
      },
      expect.objectContaining({ id: 1, fontKind: 'embeddedComposite', editable: false }),
    ]);
    expect(content.images).toEqual([
      { kind: 'image', id: 0, pageIndex: 0, rect: { left: 72, top: 242, width: 100, height: 50 }, inline: false, pending: true },
    ]);
    expect(content.paths).toEqual([
      { kind: 'path', id: 0, pageIndex: 0, rect: { left: 72, top: 392, width: 200, height: 0 }, paint: 'stroke', pending: false },
    ]);
    expect(freed).toEqual(expect.arrayContaining(['run:0', 'run:1', 'image:0', 'path:0', 'content']));
  });

  it('reads lines, paragraphs, a style and the fonts as plain values', async () => {
    const { core, edits, freed } = fakeCore();
    const engine = documentEngine(core, upright, edits);
    const { handle } = await engine.open(new Uint8Array([10]));

    expect(await engine.readTextBlocks(handle, 0)).toEqual([
      {
        runIds: [0],
        rect: { left: 72, top: 80, width: 30, height: 12 },
        text: 'Hello',
        lines: [{ runIds: [0], rect: { left: 72, top: 80, width: 30, height: 12 }, text: 'Hello' }],
        leadingPt: null,
        alignment: 'left',
      },
    ]);
    const [paragraph] = await engine.readParagraphBlocks(handle, 0);
    expect(paragraph).toMatchObject({ runIds: [0, 1], leadingPt: 14, alignment: 'center' });
    expect(await engine.textRunStyle(handle, 0, 0)).toEqual({
      baseFont: 'Helvetica',
      fontSizePt: 12,
      color: { r: 255, g: 128, b: 0 },
      charSpacingPt: 0,
      horizontalScale: 1,
      bold: false,
      italic: true,
      renderMode: 0,
    });
    expect(await engine.textRunStyle(handle, 0, 1)).toBeNull();
    await expect(engine.textRunStyle(handle, 0, 7)).rejects.toMatchObject({ name: 'UnsupportedOperation' });
    expect(await engine.pageFontFamilies(handle, 0)).toEqual({ F1: 'Helvetica', F2: 'ABCDEF+Vera' });
    expect(freed).toEqual(expect.arrayContaining(['block', 'line', 'paragraph', 'style']));
  });

  it("passes the content gates' refusals through by name", async () => {
    const { core, edits } = fakeCore({ restricted: true });
    const engine = documentEngine(core, upright, edits);
    const { handle } = await engine.open(new Uint8Array([10]));
    expect(await engine.contentEditingRefusal(handle)).toBe('content editing is not permitted');
    await expect(engine.readPageContent(handle, 0)).rejects.toMatchObject({ name: 'TextExtractionDenied' });
    await expect(engine.readParagraphBlocks(handle, 0)).rejects.toMatchObject({ name: 'TextExtractionDenied' });
    await expect(engine.readPageContent(handle, 4)).rejects.toMatchObject({ name: 'PageIndexOutOfBounds' });
    await expect(engine.readPageContent(99, 0)).rejects.toMatchObject({ name: 'DocumentNotFound' });
    await expect(engine.contentBaseGeneration(99)).rejects.toMatchObject({ name: 'DocumentNotFound' });
  });

  it('answers every step with the content base generation', async () => {
    const { core, edits } = fakeCore({ pages: 2 });
    const engine = documentEngine(core, upright, edits);
    const { handle } = await engine.open(new Uint8Array([10]));
    const edited = await engine.applyEdit(handle, { kind: 'move', from: 0, count: 1, to: 1 });
    expect(edited.contentBaseGeneration).toBe(3);
    expect((await engine.undo(handle)).contentBaseGeneration).toBe(3);
  });

  it('records each text-run edit as one repainting step, a drawn move crossing as a PDF delta', async () => {
    const { core, edits, applied, freed, refreshed } = fakeCore();
    const engine = documentEngine(core, upright, edits);
    const { handle } = await engine.open(new Uint8Array([10]));
    const edited = await engine.applyEdit(handle, { kind: 'retypeTextRun', page: 0, runId: 4, text: 'Howdy' });
    expect(applied.at(-1)).toMatchObject({ kind: 'textRun', op: 'retypeTextRun', args: [0, 4, 'Howdy'] });
    expect(edited).toMatchObject({ canUndo: true, addedAnnotationId: null });
    expect(edited.paintRevision).toBeGreaterThan(0);
    expect(refreshed).toEqual([handle]);
    expect(freed).toContain('edit:textRun');

    // Drawn y grows down, PDF y up.
    await engine.applyEdit(handle, { kind: 'moveTextRun', page: 0, runId: 4, dx: 5, dy: 10 });
    expect(applied.at(-1)).toMatchObject({ op: 'moveTextRun', args: [0, 4, 5, -10] });
    await engine.applyEdit(handle, { kind: 'removeTextRun', page: 0, runId: 4 });
    expect(applied.at(-1)).toMatchObject({ op: 'removeTextRun', args: [0, 4] });
    await engine.applyEdit(handle, {
      kind: 'restyleTextRuns',
      page: 0,
      runIds: [4, 5],
      look: { bold: true, italic: false, underline: true, strike: false },
    });
    expect(applied.at(-1)).toMatchObject({ op: 'restyleTextRuns', args: [0, new Float64Array([4, 5]), true, false, true, false] });
    expect((await engine.undo(handle)).canUndo).toBe(true);
  });

  it('records each image edit as one repainting step, drawn geometry crossing in PDF space', async () => {
    const { core, edits, applied, freed, refreshed } = fakeCore();
    const engine = documentEngine(core, upright, edits);
    const { handle } = await engine.open(new Uint8Array([10]));
    const edited = await engine.applyEdit(handle, { kind: 'moveImage', page: 0, imageId: 2, dx: 5, dy: 10 });
    // Drawn y grows down, PDF y up.
    expect(applied.at(-1)).toMatchObject({ kind: 'image', op: 'moveImage', args: [0, 2, 5, -10] });
    expect(edited).toMatchObject({ canUndo: true, addedAnnotationId: null });
    expect(edited.paintRevision).toBeGreaterThan(0);
    expect(refreshed).toEqual([handle]);
    expect(freed).toContain('edit:image');

    await engine.applyEdit(handle, { kind: 'resizeImage', page: 0, imageId: 2, rect: { left: 72, top: 242, width: 200, height: 100 } });
    expect(applied.at(-1)).toMatchObject({ op: 'resizeImage', args: [0, 2, 72, 450, 200, 100] });
    await engine.applyEdit(handle, { kind: 'removeImage', page: 0, imageId: 2 });
    expect(applied.at(-1)).toMatchObject({ op: 'removeImage', args: [0, 2] });
    const bytes = new Uint8Array([137, 80]);
    await engine.applyEdit(handle, { kind: 'replaceImage', page: 0, imageId: 2, bytes });
    expect(applied.at(-1)).toMatchObject({ op: 'replaceImage', args: [0, 2, bytes] });
    await engine.applyEdit(handle, { kind: 'insertImage', page: 0, at: { x: 300, y: 92 }, bytes });
    expect(applied.at(-1)).toMatchObject({ op: 'insertImage', args: [0, 300, 700, bytes] });
  });

  it('records each path edit as one repainting step, drawn geometry crossing in PDF space', async () => {
    const { core, edits, applied, freed, refreshed } = fakeCore();
    const engine = documentEngine(core, upright, edits);
    const { handle } = await engine.open(new Uint8Array([10]));
    const edited = await engine.applyEdit(handle, { kind: 'movePath', page: 0, pathId: 3, dx: 5, dy: 10 });
    // Drawn y grows down, PDF y up.
    expect(applied.at(-1)).toMatchObject({ kind: 'path', op: 'movePath', args: [0, 3, 5, -10] });
    expect(edited).toMatchObject({ canUndo: true, addedAnnotationId: null });
    expect(edited.paintRevision).toBeGreaterThan(0);
    expect(refreshed).toEqual([handle]);
    expect(freed).toContain('edit:path');

    await engine.applyEdit(handle, { kind: 'resizePath', page: 0, pathId: 3, rect: { left: 72, top: 392, width: 200, height: 0 } });
    expect(applied.at(-1)).toMatchObject({ op: 'resizePath', args: [0, 3, 72, 400, 200, 0] });
    await engine.applyEdit(handle, { kind: 'removePath', page: 0, pathId: 3 });
    expect(applied.at(-1)).toMatchObject({ op: 'removePath', args: [0, 3] });
  });

  it('records a block retype and an insertion as repainting steps, the insertion point crossing in PDF space', async () => {
    const { core, edits, applied, freed, refreshed } = fakeCore();
    const engine = documentEngine(core, upright, edits);
    const { handle } = await engine.open(new Uint8Array([10]));
    const edited = await engine.applyEdit(handle, { kind: 'retypeTextBlock', page: 0, runIds: [4, 5], text: 'One\nTwo' });
    expect(applied.at(-1)).toMatchObject({ kind: 'textBlock', op: 'retypeTextBlock', args: [0, new Float64Array([4, 5]), 'One\nTwo'] });
    expect(edited).toMatchObject({ canUndo: true, addedAnnotationId: null });
    expect(edited.paintRevision).toBeGreaterThan(0);
    expect(refreshed).toEqual([handle]);
    expect(freed).toContain('edit:textBlock');

    // Drawn y grows down, PDF y up: the top-left corner at drawn y 92 is PDF y 700.
    await engine.applyEdit(handle, { kind: 'insertText', page: 0, at: { x: 300, y: 92 }, text: 'Added', sizePt: 14 });
    expect(applied.at(-1)).toMatchObject({ op: 'insertText', args: [0, 300, 700, 'Added', 14] });
  });

  it('records a selection move, a removal and a paste as repainting steps, geometry crossing in PDF space', async () => {
    const { core, edits, applied, freed, refreshed } = fakeCore();
    const engine = documentEngine(core, upright, edits);
    const { handle } = await engine.open(new Uint8Array([10]));
    const members = { runIds: [4], imageIds: [2, 3], pathIds: [] };
    const edited = await engine.applyEdit(handle, { kind: 'moveContentSelection', page: 0, members, dx: 5, dy: 10 });
    // Drawn y grows down, PDF y up.
    expect(applied.at(-1)).toMatchObject({
      kind: 'selection',
      op: 'moveContentSelection',
      args: [0, new Float64Array([4]), new Float64Array([2, 3]), new Float64Array([]), 5, -10],
    });
    expect(edited).toMatchObject({ canUndo: true, addedAnnotationId: null });
    expect(edited.paintRevision).toBeGreaterThan(0);
    expect(refreshed).toEqual([handle]);
    expect(freed).toContain('edit:selection');

    await engine.applyEdit(handle, { kind: 'removeContentSelection', page: 0, members });
    expect(applied.at(-1)).toMatchObject({ op: 'removeContentSelection', args: [0, new Float64Array([4]), new Float64Array([2, 3]), new Float64Array([])] });

    // The clip goes back exactly as the core handed it out; the drawn point crosses into PDF space.
    const clip = { pdf: new Uint8Array([1, 2]), bbox: [72, 500, 100, 50] as const, rect: { left: 72, top: 242, width: 100, height: 50 }, fromEncrypted: true };
    await engine.applyEdit(handle, { kind: 'pasteContent', page: 0, clip, at: { x: 300, y: 92 } });
    expect(applied.at(-1)).toMatchObject({ op: 'pasteContent', args: [0, clip.pdf, new Float64Array([72, 500, 100, 50]), true, 300, 700] });
  });

  it('reads how text looks and what of it can change, an unreadable colour as none, freeing it all', async () => {
    const { core, edits, freed } = fakeCore();
    const engine = documentEngine(core, upright, edits);
    const { handle } = await engine.open(new Uint8Array([10]));
    expect(await engine.textOffer(handle, 0, [0, 1])).toEqual({
      runs: [
        { sizePt: 12, letterSpacingPt: 0, color: { r: 255, g: 128, b: 0 }, sizeRefusal: null, colorRefusal: null },
        // A refusal this side has no word for is still one.
        { sizePt: 14, letterSpacingPt: -0.5, color: null, sizeRefusal: 'noSize', colorRefusal: 'other' },
      ],
      paragraph: null,
    });
    expect(freed).toEqual(expect.arrayContaining(['offer', 'runOffer', 'runOffer']));
    expect(await engine.textOffer(handle, 0, [9])).toBeNull();
    await expect(engine.textOffer(handle, 4, [0])).rejects.toMatchObject({ name: 'PageIndexOutOfBounds' });
    await expect(engine.textOffer(99, 0, [0])).rejects.toMatchObject({ name: 'DocumentNotFound' });
  });

  it('sets a size and a colour as one repainting step that says what the selection is called now', async () => {
    const { core, edits, styled, freed, refreshed } = fakeCore();
    const engine = documentEngine(core, upright, edits);
    const { handle } = await engine.open(new Uint8Array([10]));
    const members = { runIds: [4, 2], imageIds: [1], pathIds: [] };
    const color = { r: 1, g: 2, b: 3 };
    const edited = await engine.applyEdit(handle, { kind: 'setTextStyle', page: 0, members, change: { sizePt: 18, color } });
    expect(styled).toEqual([[0, [4, 2], [1], [], { size: 18, fill: [1, 2, 3] }]]);
    expect(edited).toMatchObject({ canUndo: true, addedAnnotationId: null, styledMembers: { runIds: [104, 102], imageIds: [101], pathIds: [] } });
    expect(edited.paintRevision).toBeGreaterThan(0);
    expect(refreshed).toEqual([handle]);
    expect(freed).toEqual(expect.arrayContaining(['textStyleRequest', 'members']));

    // What is not asked for is not said, and a selection that cannot be told is `null`.
    const lost = await engine.applyEdit(handle, { kind: 'setTextStyle', page: 0, members: { ...members, runIds: [9] }, change: { color } });
    expect(styled.at(-1)!.at(-1)).toEqual({ fill: [1, 2, 3] });
    expect(lost.styledMembers).toBeNull();
    expect((await engine.undo(handle)).styledMembers).toBeUndefined();
  });

  it('sets the space between the letters, none and less than that too, alone and with the rest', async () => {
    const { core, edits, styled } = fakeCore();
    const engine = documentEngine(core, upright, edits);
    const { handle } = await engine.open(new Uint8Array([10]));
    const members = { runIds: [0], imageIds: [], pathIds: [] };
    for (const letterSpacingPt of [1.5, 0, -0.5]) {
      await engine.applyEdit(handle, { kind: 'setTextStyle', page: 0, members, change: { letterSpacingPt } });
      expect(styled.at(-1)!.at(-1)).toEqual({ letters: letterSpacingPt });
    }
    await engine.applyEdit(handle, { kind: 'setTextStyle', page: 0, members, change: { sizePt: 18, letterSpacingPt: 2 } });
    expect(styled.at(-1)!.at(-1)).toEqual({ size: 18, letters: 2 });
  });

  it('reads how the lines of a paragraph are arranged, freeing it, and arranges them as one step', async () => {
    const { core, edits, styled, freed } = fakeCore();
    const engine = documentEngine(core, upright, edits);
    const { handle } = await engine.open(new Uint8Array([10]));
    expect((await engine.textOffer(handle, 0, [0, 1, 2]))!.paragraph).toEqual({
      alignedAs: ['center'],
      leadingPt: 14.5,
      evenlySpaced: false,
      refusal: null,
      spacingRefusal: 'textBeside',
      justifyRefusal: 'gapsTooWide',
      edgeRefusal: null,
    });
    expect(freed).toEqual(expect.arrayContaining(['paragraphOffer', 'offer']));
    const members = { runIds: [0, 1, 2], imageIds: [], pathIds: [] };
    await engine.applyEdit(handle, { kind: 'setTextStyle', page: 0, members, change: { alignment: 'justified' } });
    expect(styled.at(-1)!.at(-1)).toEqual({ align: 'justified' });
    const edited = await engine.applyEdit(handle, { kind: 'setTextStyle', page: 0, members, change: { leadingPt: 18 } });
    expect(styled.at(-1)!.at(-1)).toEqual({ leading: 18 });
    expect(edited.styledMembers?.runIds).toEqual([100, 101, 102]);
  });

  it('frees the request of a text style the core refuses, and takes back one that cannot be drawn', async () => {
    const restricted = fakeCore({ restricted: true });
    const refusing = documentEngine(restricted.core, upright, restricted.edits);
    const opened = await refusing.open(new Uint8Array([10]));
    const edit = { kind: 'setTextStyle', page: 0, members: { runIds: [0], imageIds: [], pathIds: [] }, change: { sizePt: 9 } } as const;
    await expect(refusing.applyEdit(opened.handle, edit)).rejects.toMatchObject({ name: 'EditNotPermitted' });
    expect(restricted.freed).toContain('textStyleRequest');

    const { core, edits } = fakeCore({ failRefresh: true });
    const engine = documentEngine(core, upright, edits);
    const { handle } = await engine.open(new Uint8Array([10]));
    await expect(engine.applyEdit(handle, edit)).rejects.toThrow();
    expect(core.canUndo(handle)).toBe(false);
  });

  it('copies the format of a text, saying only what it has all along, and frees it', async () => {
    const { core, edits, freed } = fakeCore();
    const engine = documentEngine(core, upright, edits);
    const { handle } = await engine.open(new Uint8Array([10]));
    expect(await engine.copyTextFormat(handle, 0, [0])).toEqual({
      sizePt: 12.5,
      letterSpacingPt: 0,
      color: { r: 1, g: 2, b: 3 },
      bold: false,
      italic: true,
      underline: false,
    });
    expect(freed).toEqual(['format']);
    expect(Object.keys(await engine.copyTextFormat(handle, 0, [9]))).toEqual(['bold']);
    await expect(engine.copyTextFormat(handle, 0, [0, 1])).rejects.toMatchObject({ name: 'FormatMixed' });
    await expect(engine.copyTextFormat(handle, 4, [0])).rejects.toMatchObject({ name: 'PageIndexOutOfBounds' });
    await expect(engine.copyTextFormat(99, 0, [0])).rejects.toMatchObject({ name: 'DocumentNotFound' });
  });

  it('gives a format as one repainting step that says what the selection is called now', async () => {
    const { core, edits, formatted, freed, refreshed } = fakeCore();
    const engine = documentEngine(core, upright, edits);
    const { handle } = await engine.open(new Uint8Array([10]));
    const members = { runIds: [4, 2], imageIds: [1], pathIds: [] };
    const format = { sizePt: 18, letterSpacingPt: -0.5, color: { r: 1, g: 2, b: 3 }, bold: true, italic: false, underline: false };
    const edited = await engine.applyEdit(handle, { kind: 'giveTextFormat', page: 0, members, format });
    expect(formatted).toEqual([[0, [4, 2], [1], [], { size: 18, letterSpacing: -0.5, fill: [1, 2, 3], bold: true, italic: false, underline: false }]]);
    expect(edited).toMatchObject({
      canUndo: true,
      addedAnnotationId: null,
      formatGiven: { changed: true, members: { runIds: [104, 102], imageIds: [101], pathIds: [] } },
    });
    expect(edited.paintRevision).toBeGreaterThan(0);
    expect(refreshed).toEqual([handle]);
    expect(freed).toEqual(expect.arrayContaining(['format', 'members', 'given']));

    // What the format does not say is not said, and a selection that cannot be told is `null`.
    const lost = await engine.applyEdit(handle, { kind: 'giveTextFormat', page: 0, members: { ...members, runIds: [9] }, format: { bold: false } });
    expect(formatted.at(-1)!.at(-1)).toEqual({ bold: false });
    expect(lost.formatGiven).toEqual({ changed: true, members: null });
    expect((await engine.undo(handle)).formatGiven).toBeUndefined();
  });

  it('says when a text has the format already, which is no step and draws nothing again', async () => {
    const { core, edits, refreshed } = fakeCore();
    const engine = documentEngine(core, upright, edits);
    const { handle } = await engine.open(new Uint8Array([10]));
    const members = { runIds: [4], imageIds: [], pathIds: [] };
    const same = await engine.applyEdit(handle, { kind: 'giveTextFormat', page: 0, members, format: { sizePt: 12 } });
    expect(same).toMatchObject({ canUndo: false, formatGiven: { changed: false } });
    expect(refreshed).toEqual([]);
  });

  it('frees a format the core refuses to give, and takes back one that cannot be drawn', async () => {
    const edit = { kind: 'giveTextFormat', page: 0, members: { runIds: [0], imageIds: [], pathIds: [] }, format: { sizePt: 9 } } as const;
    const restricted = fakeCore({ restricted: true });
    const refusing = documentEngine(restricted.core, upright, restricted.edits);
    const opened = await refusing.open(new Uint8Array([10]));
    await expect(refusing.applyEdit(opened.handle, edit)).rejects.toMatchObject({ name: 'EditNotPermitted' });
    expect(restricted.freed).toContain('format');

    const { core, edits } = fakeCore({ failRefresh: true });
    const engine = documentEngine(core, upright, edits);
    const { handle } = await engine.open(new Uint8Array([10]));
    await expect(engine.applyEdit(handle, edit)).rejects.toThrow();
    expect(core.canUndo(handle)).toBe(false);
  });

  it('reads which ways a selection can go in the order of its page, freeing the answer', async () => {
    const { core, edits, freed } = fakeCore();
    const engine = documentEngine(core, upright, edits);
    const { handle } = await engine.open(new Uint8Array([10]));
    const members = { runIds: [1], imageIds: [], pathIds: [] };
    expect(await engine.restackOffer(handle, 0, members)).toEqual({ forward: 'RestackNothingAbove', backward: null, toFront: 'RestackAlreadyFront', toBack: null });
    expect(freed).toContain('restackOffer');
    expect(await engine.restackOffer(handle, 0, { ...members, runIds: [9] })).toBeNull();
    await expect(engine.restackOffer(handle, 4, members)).rejects.toMatchObject({ name: 'PageIndexOutOfBounds' });
    await expect(engine.restackOffer(99, 0, members)).rejects.toMatchObject({ name: 'DocumentNotFound' });
  });

  it('changes the order as one repainting step that says what the selection is called now', async () => {
    const { core, edits, restacked, freed, refreshed } = fakeCore();
    const engine = documentEngine(core, upright, edits);
    const { handle } = await engine.open(new Uint8Array([10]));
    const edit = { kind: 'restackContent', page: 0, members: { runIds: [4], imageIds: [1], pathIds: [7, 5] }, to: 'toBack' } as const;
    const edited = await engine.applyEdit(handle, edit);
    expect(restacked).toEqual([[0, [4], [1], [7, 5], 'toBack']]);
    expect(edited).toMatchObject({ canUndo: true, addedAnnotationId: null, restackedMembers: { runIds: [104], imageIds: [101], pathIds: [107, 105] } });
    expect(edited.paintRevision).toBeGreaterThan(0);
    expect(refreshed).toEqual([handle]);
    expect(freed).toContain('members');
    const undone = await engine.undo(handle);
    expect(undone.restackedMembers).toBeUndefined();
    expect(undone.canUndo).toBe(false);

    // The core's own name for why it cannot is what the caller goes by.
    const refused = await engine.applyEdit(handle, { ...edit, to: 'forward' }).catch((error: unknown) => error);
    expect(refused).toMatchObject({ name: 'RestackNothingAbove' });
    expect(core.canUndo(handle)).toBe(false);
  });

  it('takes back a change of order that cannot be drawn', async () => {
    const { core, edits } = fakeCore({ failRefresh: true });
    const engine = documentEngine(core, upright, edits);
    const { handle } = await engine.open(new Uint8Array([10]));
    const members = { runIds: [], imageIds: [], pathIds: [1] };
    await expect(engine.applyEdit(handle, { kind: 'restackContent', page: 0, members, to: 'toFront' })).rejects.toThrow();
    expect(core.canUndo(handle)).toBe(false);
  });

  it('reads whether a selection can be mirrored and turned, and how an image lies, freeing the answer', async () => {
    const { core, edits, freed } = fakeCore();
    const engine = documentEngine(core, upright, edits);
    const { handle } = await engine.open(new Uint8Array([10]));
    const image = { runIds: [], imageIds: [3], pathIds: [] };
    expect(await engine.transformOffer(handle, 0, image)).toEqual({ refusal: null, angle: -12.5, oblique: true });
    expect(freed).toContain('transformOffer');
    expect(await engine.transformOffer(handle, 0, { ...image, runIds: [1] })).toEqual({ refusal: 'TransformText', angle: null, oblique: false });
    await expect(engine.transformOffer(handle, 4, image)).rejects.toMatchObject({ name: 'PageIndexOutOfBounds' });
    await expect(engine.transformOffer(99, 0, image)).rejects.toMatchObject({ name: 'DocumentNotFound' });
  });

  it('mirrors and turns as one repainting step each that says what the selection is called now', async () => {
    const { core, edits, transformed, freed, refreshed } = fakeCore();
    const engine = documentEngine(core, upright, edits);
    const { handle } = await engine.open(new Uint8Array([10]));
    const members = { runIds: [], imageIds: [1], pathIds: [7, 5] };
    const edit = { kind: 'transformContent', page: 0, members } as const;
    const edited = await engine.applyEdit(handle, { ...edit, change: { mirror: 'horizontal' } });
    expect(edited).toMatchObject({ canUndo: true, addedAnnotationId: null, transformedMembers: { runIds: [], imageIds: [101], pathIds: [107, 105] } });
    expect(refreshed).toEqual([handle]);
    expect(freed).toContain('members');
    const turned = await engine.applyEdit(handle, { ...edit, change: { turn: -12.5 } });
    expect(turned.paintRevision).toBeGreaterThan(edited.paintRevision!);
    await engine.applyEdit(handle, { ...edit, change: { mirror: 'vertical' } });
    expect(transformed).toEqual([
      [0, [], [1], [7, 5], 'horizontal'],
      [0, [], [1], [7, 5], -12.5],
      [0, [], [1], [7, 5], 'vertical'],
    ]);
    expect((await engine.undo(handle)).transformedMembers).toBeUndefined();

    // The core's own name for why it cannot is what the caller goes by.
    const text = { ...edit, members: { ...members, runIds: [4] }, change: { turn: 90 } } as const;
    const refused = await engine.applyEdit(handle, text).catch((error: unknown) => error);
    expect(refused).toMatchObject({ name: 'TransformText' });
    expect(transformed).toHaveLength(3);
  });

  it('reads how an image is cropped, on the page as drawn, freeing the answer', async () => {
    const { core, edits, freed } = fakeCore();
    const engine = documentEngine(core, upright, edits);
    const { handle } = await engine.open(new Uint8Array([10]));
    const height = 792;
    expect(await engine.cropOffer(handle, 0, 3)).toEqual({
      refusal: null,
      hidden: { left: 10, top: 0, right: 5, bottom: 0 },
      corners: [{ x: 100, y: height - 700 }, { x: 300, y: height - 700 }, { x: 300, y: height - 600 }, { x: 100, y: height - 600 }],
      least: 0.01,
    });
    expect(freed).toContain('cropOffer');
    expect(await engine.cropOffer(handle, 0, 4)).toMatchObject({ refusal: 'CropInline', corners: null });
    await expect(engine.cropOffer(handle, 4, 3)).rejects.toMatchObject({ name: 'PageIndexOutOfBounds' });
    await expect(engine.cropOffer(99, 0, 3)).rejects.toMatchObject({ name: 'DocumentNotFound' });
  });

  it('crops as one repainting step that says what the image is called now', async () => {
    const { core, edits, cropped, freed, refreshed } = fakeCore();
    const engine = documentEngine(core, upright, edits);
    const { handle } = await engine.open(new Uint8Array([10]));
    const edit = { kind: 'cropImage', page: 0, imageId: 3, hidden: { left: 1, top: 2, right: 3, bottom: 4.5 } } as const;
    const edited = await engine.applyEdit(handle, edit);
    expect(edited).toMatchObject({ canUndo: true, croppedMembers: { runIds: [], imageIds: [103], pathIds: [] } });
    expect(cropped).toEqual([[0, 3, 1, 2, 3, 4.5]]);
    expect(refreshed).toEqual([handle]);
    expect(freed).toContain('members');
    expect((await engine.undo(handle)).croppedMembers).toBeUndefined();
    await expect(engine.applyEdit(handle, { ...edit, hidden: { ...edit.hidden, left: 200 } })).rejects.toMatchObject({ name: 'CropOutOfRange' });
    expect(core.canUndo(handle)).toBe(false);
  });

  it('takes back a crop that cannot be drawn', async () => {
    const { core, edits } = fakeCore({ failRefresh: true });
    const engine = documentEngine(core, upright, edits);
    const { handle } = await engine.open(new Uint8Array([10]));
    const hidden = { left: 1, top: 0, right: 0, bottom: 0 };
    await expect(engine.applyEdit(handle, { kind: 'cropImage', page: 0, imageId: 3, hidden })).rejects.toThrow();
    expect(core.canUndo(handle)).toBe(false);
  });

  it('draws the page with the whole image and leaves the preview alone', async () => {
    const { core, edits, freed, refreshed } = fakeCore();
    const engine = documentEngine(core, upright, edits);
    const { handle } = await engine.open(new Uint8Array([10]));
    const page = await engine.renderUncropped(handle, 0, 3, 96, { hideAnnotations: true });
    expect([page.width, page.height, ...page.rgba]).toEqual([1, 1, 0, 3, 96, 1]);
    expect([...(await engine.renderUncropped(handle, 0, 3, 72)).rgba]).toEqual([0, 3, 72, 0]);
    expect(freed.filter((what) => what === 'page')).toHaveLength(2);
    expect(refreshed).toEqual([]);
    await expect(engine.renderUncropped(99, 0, 3, 72)).rejects.toMatchObject({ name: 'DocumentNotFound' });
  });

  it('takes back a turn that cannot be drawn', async () => {
    const { core, edits } = fakeCore({ failRefresh: true });
    const engine = documentEngine(core, upright, edits);
    const { handle } = await engine.open(new Uint8Array([10]));
    const members = { runIds: [], imageIds: [], pathIds: [1] };
    await expect(engine.applyEdit(handle, { kind: 'transformContent', page: 0, members, change: { turn: 90 } })).rejects.toThrow();
    expect(core.canUndo(handle)).toBe(false);
  });

  it('copies a selection into a clip with its box drawn, a cut asking its own permission first', async () => {
    const { core, edits, freed } = fakeCore();
    const engine = documentEngine(core, upright, edits);
    const { handle } = await engine.open(new Uint8Array([10]));
    const members = { runIds: [0], imageIds: [0], pathIds: [] };
    const clip = await engine.copyContentSelection(handle, 0, members);
    expect(clip).toEqual({
      pdf: new Uint8Array([37, 80, 68, 70]),
      bbox: [72, 500, 100, 212],
      // 792 - (500 + 212) = 80.
      rect: { left: 72, top: 80, width: 100, height: 212 },
      fromEncrypted: false,
    });
    expect(freed).toContain('clip');
    await expect(engine.copyContentSelection(handle, 0, { runIds: [], imageIds: [], pathIds: [] })).rejects.toMatchObject({
      name: 'UnsupportedOperation',
    });
    await expect(engine.copyContentSelection(handle, 7, members)).rejects.toMatchObject({ name: 'PageIndexOutOfBounds' });
    await expect(engine.copyContentSelection(99, 0, members)).rejects.toMatchObject({ name: 'DocumentNotFound' });

    const restricted = fakeCore({ restricted: true });
    const refusing = documentEngine(restricted.core, upright, restricted.edits);
    const opened = await refusing.open(new Uint8Array([10]));
    await expect(refusing.copyContentSelection(opened.handle, 9, members, true)).rejects.toMatchObject({ name: 'EditNotPermitted' });
  });

  it('asks whether an image can be replaced, its permission before its page', async () => {
    const { core, edits } = fakeCore();
    const engine = documentEngine(core, upright, edits);
    const { handle } = await engine.open(new Uint8Array([10]));
    await expect(engine.checkImageReplacement(handle, 0, 0)).resolves.toBeUndefined();
    await expect(engine.checkImageReplacement(handle, 0, 9)).rejects.toMatchObject({ name: 'UnsupportedOperation' });
    await expect(engine.checkImageReplacement(99, 0, 0)).rejects.toMatchObject({ name: 'DocumentNotFound' });

    const restricted = fakeCore({ restricted: true });
    const refusing = documentEngine(restricted.core, upright, restricted.edits);
    const opened = await refusing.open(new Uint8Array([10]));
    await expect(refusing.checkImageReplacement(opened.handle, 9, 0)).rejects.toMatchObject({ name: 'EditNotPermitted' });
  });

  it('moves a run on a page past the end untransformed, for the core to refuse', async () => {
    const { core, edits, applied } = fakeCore();
    const engine = documentEngine(core, upright, edits);
    const { handle } = await engine.open(new Uint8Array([10]));
    await engine.applyEdit(handle, { kind: 'moveTextRun', page: 9, runId: 4, dx: 5, dy: 10 });
    expect(applied.at(-1)).toMatchObject({ op: 'moveTextRun', args: [9, 4, 5, 10] });
  });

  it("refuses a text-run edit in the core's words when the document withholds modification", async () => {
    const { core, edits } = fakeCore({ restricted: true });
    const engine = documentEngine(core, upright, edits);
    const { handle } = await engine.open(new Uint8Array([10]));
    await expect(engine.applyEdit(handle, { kind: 'removeTextRun', page: 0, runId: 0 })).rejects.toMatchObject({
      name: 'EditNotPermitted',
    });
    expect(core.canUndo(handle)).toBe(false);
  });

  it("reads a run's look and its font program as plain values, freeing them", async () => {
    const { core, edits, freed } = fakeCore();
    const engine = documentEngine(core, upright, edits);
    const { handle } = await engine.open(new Uint8Array([10]));
    expect(await engine.textRunLook(handle, 0, 0)).toEqual({
      bold: true,
      italic: false,
      underline: false,
      strike: false,
      canRemoveBold: false,
      canRemoveItalic: true,
    });
    expect(await engine.textRunLook(handle, 0, 1)).toBeNull();
    await expect(engine.textRunLook(handle, 0, 7)).rejects.toMatchObject({ name: 'UnsupportedOperation' });
    expect(await engine.textRunFontProgram(handle, 0, 0)).toBeNull();
    expect(await engine.textRunFontProgram(handle, 0, 1)).toEqual({ format: 'trueType', bytes: new Uint8Array([0, 1, 0, 0]) });
    expect(freed).toEqual(expect.arrayContaining(['look', 'program']));
    await expect(engine.textRunLook(handle, 4, 0)).rejects.toMatchObject({ name: 'PageIndexOutOfBounds' });
  });

  it('records a properties change as one step, in the core order of its keys, null as absent', async () => {
    const { core, edits, applied, freed, refreshed } = fakeCore();
    const engine = documentEngine(core, upright, edits);
    const { handle } = await engine.open(new Uint8Array([10]));
    const edited = await engine.applyEdit(handle, {
      kind: 'setDocumentProperties',
      properties: { title: 'Annual', author: 'Ana', subject: null, keywords: 'k', creator: null, producer: 'p' },
    });
    expect(applied.at(-1)).toMatchObject({ kind: 'metadata', keys: ['Annual', 'Ana', undefined, 'k', undefined, 'p'] });
    expect(freed).toContain('edit:metadata');
    expect(edited).toMatchObject({ canUndo: true, canRedo: false, addedAnnotationId: null });
    expect(refreshed).toEqual([handle]);
  });

  it("refuses a properties change in the core's words when the document withholds modification", async () => {
    const { core, edits } = fakeCore({ restricted: true });
    const engine = documentEngine(core, upright, edits);
    const { handle } = await engine.open(new Uint8Array([10]));
    expect(await engine.metadataRefusal(handle)).toBe('this document does not permit metadata changes');
    await expect(
      engine.applyEdit(handle, {
        kind: 'setDocumentProperties',
        properties: { title: 'x', author: null, subject: null, keywords: null, creator: null, producer: null },
      }),
    ).rejects.toMatchObject({ name: 'EditNotPermitted' });
    expect(core.canUndo(handle)).toBe(false);
  });

  it('fills a field as one step, refreshes the preview inside the request, and answers with the fields', async () => {
    const { core, edits, applied, freed, refreshed } = fakeCore({ form: true });
    const engine = documentEngine(core, upright, edits);
    const { handle } = await engine.open(new Uint8Array([10]));

    const filled = await engine.applyEdit(handle, {
      kind: 'setFieldValue',
      fieldId: 0,
      value: { kind: 'text', text: 'José Peña' },
    });

    expect(applied.at(-1)).toMatchObject({ kind: 'fill', op: 'setFieldText', id: 0, value: 'José Peña' });
    // pdfium paints the field: the pixels the next render shows must have it.
    expect(refreshed).toEqual([handle]);
    expect(filled).toMatchObject({ canUndo: true, canRedo: false, addedAnnotationId: null, annotations: [] });
    expect(name(filled.formFields)).toMatchObject({ kind: 'text', value: 'José Peña' });
    expect(freed).toContain('edit:setFieldText');

    await engine.applyEdit(handle, { kind: 'setFieldValue', fieldId: 1, value: { kind: 'checked', checked: false } });
    await engine.applyEdit(handle, { kind: 'setFieldValue', fieldId: 1, value: { kind: 'choice', option: null } }).catch(() => {});
    expect(applied.slice(-2).map((edit) => edit.kind === 'fill' && [edit.op, edit.value])).toEqual([
      ['setFieldChecked', false],
      ['setFieldChoice', undefined],
    ]);
  });

  it('refreshes on the undo and the redo of a fill, which bring the old value back and forth', async () => {
    const { core, edits, refreshed } = fakeCore({ form: true });
    const engine = documentEngine(core, upright, edits);
    const { handle } = await engine.open(new Uint8Array([10]));
    await engine.applyEdit(handle, { kind: 'setFieldValue', fieldId: 0, value: { kind: 'text', text: 'Grace' } });

    const undone = await engine.undo(handle);
    expect(refreshed).toHaveLength(2);
    expect(name(undone.formFields)).toMatchObject({ value: 'Ada' });
    const redone = await engine.redo(handle);
    expect(refreshed).toHaveLength(3);
    expect(name(redone.formFields)).toMatchObject({ value: 'Grace' });
  });

  it('takes a fill back when the preview cannot show it', async () => {
    const { core, edits } = fakeCore({ form: true, failRefresh: true });
    const engine = documentEngine(core, upright, edits);
    const { handle } = await engine.open(new Uint8Array([10]));
    await expect(
      engine.applyEdit(handle, { kind: 'setFieldValue', fieldId: 0, value: { kind: 'text', text: 'Grace' } }),
    ).rejects.toThrow('preview failed');
    expect(core.canUndo(handle)).toBe(false);
    expect(name(await engine.formFields(handle))).toMatchObject({ value: 'Ada' });
  });

  it("passes the core's refusals through by name, in its order, recording and refreshing nothing", async () => {
    const { core, edits, refreshed } = fakeCore({ form: true });
    const engine = documentEngine(core, upright, edits);
    const { handle } = await engine.open(new Uint8Array([10]));
    await expect(
      engine.applyEdit(handle, { kind: 'setFieldValue', fieldId: 9, value: { kind: 'text', text: 'x' } }),
    ).rejects.toMatchObject({ name: 'FormFieldNotFound' });
    await expect(
      engine.applyEdit(handle, { kind: 'setFieldValue', fieldId: 1, value: { kind: 'text', text: 'x' } }),
    ).rejects.toMatchObject({ name: 'UnsupportedOperation' });
    expect(refreshed).toEqual([]);
    expect(core.canUndo(handle)).toBe(false);

    const locked = fakeCore({ form: true, annotate: false });
    const readOnly = documentEngine(locked.core, upright, locked.edits);
    const opened = await readOnly.open(new Uint8Array([10]));
    expect(opened.info.formFillAllowed).toBe(false);
    // The permission is asked before the id.
    await expect(
      readOnly.applyEdit(opened.handle, { kind: 'setFieldValue', fieldId: 9, value: { kind: 'text', text: 'x' } }),
    ).rejects.toMatchObject({ name: 'EditNotPermitted' });
    // Reading needs no permission.
    expect(await readOnly.formFields(opened.handle)).toHaveLength(2);
  });

  it("places a field with its box in PDF space and moves one on its own page's frame, refreshing the preview", async () => {
    const { core, edits, applied, refreshed, freed } = fakeCore({ form: true, pages: 2 });
    const engine = documentEngine(core, upright, edits);
    const { handle } = await engine.open(new Uint8Array([10]));
    expect(await engine.formFieldEditingRefusal(handle)).toBeNull();
    const rect = { left: 72, top: 90, width: 144, height: 36 };

    const placed = await engine.applyEdit(handle, { kind: 'addFormField', page: 1, fieldKind: 'radio', rect, name: null });
    expect(applied.at(-1)).toMatchObject({ kind: 'authoring', op: 'addRadioGroup', args: [1, 72, 666, 144, 36, undefined] });
    expect(refreshed).toEqual([handle]);
    expect(placed.canUndo).toBe(true);
    expect(freed).toContain('edit:addRadioGroup');

    await engine.applyEdit(handle, { kind: 'moveFormField', fieldId: 0, rect });
    expect(applied.at(-1)).toMatchObject({ kind: 'authoring', op: 'moveFormField', args: [0, 72, 666, 144, 36] });
    await expect(engine.applyEdit(handle, { kind: 'resizeFormField', fieldId: 9, rect })).rejects.toMatchObject({
      name: 'FormFieldNotFound',
    });
    await engine.applyEdit(handle, { kind: 'renameFormField', fieldId: 0, name: 'Signatory' });
    await engine.applyEdit(handle, { kind: 'removeFormField', fieldId: 0 });
    expect(applied.slice(-2).map((edit) => edit.kind === 'authoring' && [edit.op, ...edit.args])).toEqual([
      ['renameFormField', 0, 'Signatory'],
      ['removeFormField', 0],
    ]);
  });

  it('says why a document refuses authoring, and leaves the refusal to the core', async () => {
    const { core, edits } = fakeCore({ form: true, restricted: true });
    const engine = documentEngine(core, upright, edits);
    const { handle } = await engine.open(new Uint8Array([10]));
    expect(await engine.formFieldEditingRefusal(handle)).toBe('this document does not permit creating or modifying its form fields');
    // An unknown id is not named first: the permission is.
    await expect(
      engine.applyEdit(handle, { kind: 'moveFormField', fieldId: 9, rect: { left: 0, top: 0, width: 10, height: 10 } }),
    ).rejects.toMatchObject({ name: 'EditNotPermitted' });
    expect(core.canUndo(handle)).toBe(false);
    await expect(engine.formFieldEditingRefusal(99)).rejects.toMatchObject({ name: 'DocumentNotFound' });
  });

  it('moves the fields with their page, drops those of a removed page, and refuses a closed document', async () => {
    const { core, edits } = fakeCore({ form: true, pages: 2 });
    const engine = documentEngine(core, upright, edits);
    const { handle } = await engine.open(new Uint8Array([10]));
    const moved = await engine.applyEdit(handle, { kind: 'move', from: 0, count: 1, to: 1 });
    expect(moved.formFields.map((field) => field.pageIndex)).toEqual([1, 1]);
    const removed = await engine.applyEdit(handle, { kind: 'remove', from: 1, count: 1 });
    expect(removed.formFields).toEqual([]);
    await engine.close(handle);
    await expect(engine.formFields(handle)).rejects.toMatchObject({ name: 'DocumentNotFound' });
  });
});
