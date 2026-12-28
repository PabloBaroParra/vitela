import { describe, expect, it } from 'vitest';
import { handleRequest } from './handler.js';
import type { Engine } from '../core/types.js';

const page = { width: 2, height: 1, rgba: new Uint8ClampedArray(8) };
const info = {
  pageCount: 1,
  pages: [{ widthPt: 612, heightPt: 792, rotationDegrees: 0 }],
  pageIds: [0],
  textExtractionAllowed: true,
  documentAssemblyAllowed: true,
  blocks: [{ source: { kind: 'base' as const }, part: null, start: 0, count: 1 }],
  importRefusal: null,
  annotationEditingAllowed: true,
  formFillAllowed: true,
  printAllowed: true,
};
const edited = { info, canUndo: true, canRedo: false, annotations: [], addedAnnotationId: null, formFields: [] };
const opened = { handle: 5, info };
const compressed = {
  bytes: new Uint8Array([37, 80, 68, 70]),
  beforeBytes: 10,
  afterBytes: 4,
  savedBytes: 6,
  reduced: true,
  refusals: [],
};
const look = {
  fontSize: 60,
  textOpacity: 0.3,
  textRotationDegrees: 45,
  textBehind: false,
  pictureScale: 0.5,
  pictureOpacity: 0.3,
  pictureRotationDegrees: 0,
  pictureBehind: true,
};

function fakeEngine(overrides: Partial<Engine> = {}): Engine {
  return {
    open: async () => opened,
    renderPage: async () => page,
    close: async () => {},
    search: async () => [],
    selectText: async () => ({ text: '', rects: new Float32Array(0) }),
    selectWord: async () => ({ text: '', rects: new Float32Array(0) }),
    saveToBytes: async () => new Uint8Array(0),
    holdsEncryptedContent: async () => false,
    applyEdit: async () => edited,
    undo: async () => edited,
    redo: async () => edited,
    prepareImport: async () => ({ id: 1, pageCount: 1, warnings: [] }),
    discardImport: async () => {},
    importPrepared: async () => ({ ...edited, sourceIds: [1] }),
    duplicatePages: async () => ({ ...edited, notes: [] }),
    annotations: async () => [],
    comments: async () => [],
    commentThreads: async () => [],
    formFields: async () => [],
    freeTextLayout: async () => ({ fontSizePt: 12, lines: [], overflow: false }),
    stampPlacement: async () => ({ left: 0, top: 0, width: 144, height: 144 }),
    compressPresets: async () => ['lossless', 'balanced', 'small'],
    compressionRefusal: async () => null,
    compressionInvalidatesSignatures: async () => false,
    saveCompressedToBytes: async () => compressed,
    imageExportFormats: async () => ['png', 'jpeg'],
    parsePageSelection: async () => [0, 2],
    pageImageFileNames: async () => ['a-1.png'],
    firstPageTooLargeToExport: async () => null,
    openImageExport: async () => ({ handle: 9, pageCount: 3 }),
    openPrintSnapshot: async () => ({ handle: 10, pageCount: 3 }),
    exportPageImage: async () => new Uint8Array([0x89, 0x50]),
    closeImageExport: async () => true,
    protectionRefusal: async () => null,
    protectionInvalidatesSignatures: async () => false,
    protectToBytes: async () => new Uint8Array(0),
    unprotectionNeedsPermissionsPassword: async () => false,
    unprotectionInvalidatesSignatures: async () => false,
    unprotectToBytes: async () => new Uint8Array(0),
    openSigningCertificate: async () => ({ id: 1, identities: [] }),
    closeSigningCertificate: async () => true,
    signingRefusal: async () => null,
    signToBytes: async () => new Uint8Array(0),
    extractionRefusal: async () => null,
    extractSourceIsSigned: async () => false,
    extractPages: async () => new Uint8Array(0),
    flattenRefusal: async () => null,
    flattenToBytes: async () => ({ bytes: new Uint8Array(0), flattened: 0, keptWithoutAppearance: 0, keptHidden: 0, signed: false }),
    planSplit: async () => [],
    imagesToPdf: async () => ({ kind: 'unreadable', index: 0, reason: '' }),
    readSignatures: async () => ({ signatures: [], pendingEdits: false }),
    describeCertificate: async () => null,
    documentProperties: async () => ({ title: null, author: null, subject: null, keywords: null, creator: null, producer: null }),
    metadataRefusal: async () => null,
    watermarkDefaults: async () => look,
    watermarkRefusal: async () => null,
    contentEditingRefusal: async () => null,
    formFieldEditingRefusal: async () => null,
    readPageContent: async () => ({ runs: [], images: [], paths: [] }),
    readTextBlocks: async () => [],
    readParagraphBlocks: async () => [],
    textRunStyle: async () => null,
    pageFontFamilies: async () => ({}),
    contentBaseGeneration: async () => 0,
    textRunLook: async () => null,
    textRunFontProgram: async () => null,
    textOffer: async () => null,
    copyTextFormat: async () => ({}),
    restackOffer: async () => null,
    transformOffer: async () => ({ refusal: null, angle: null, oblique: false }),
    cropOffer: async () => ({ refusal: null, hidden: { left: 0, top: 0, right: 0, bottom: 0 }, corners: null, least: 0.01 }),
    renderUncropped: async () => page,
    checkImageReplacement: async () => {},
    copyContentSelection: async () => ({ pdf: new Uint8Array(), bbox: [0, 0, 0, 0], rect: { left: 0, top: 0, width: 0, height: 0 }, fromEncrypted: false }),
    ...overrides,
  };
}

describe('handleRequest', () => {
  it('answers open with the handle and document info and transfers nothing', async () => {
    const reply = await handleRequest(fakeEngine(), {
      id: 7,
      request: { kind: 'open', bytes: new Uint8Array([1]) },
    });
    expect(reply).toEqual({ message: { type: 'result', id: 7, value: opened }, transfer: [] });
  });

  it('answers renderPage and transfers the pixel buffer instead of copying it', async () => {
    const calls: [number, number, number][] = [];
    const engine = fakeEngine({
      renderPage: async (document, index, dpi) => {
        calls.push([document, index, dpi]);
        return page;
      },
    });
    const reply = await handleRequest(engine, {
      id: 8,
      request: { kind: 'renderPage', document: 5, pageIndex: 2, dpi: 96 },
    });
    expect(calls).toEqual([[5, 2, 96]]);
    expect(reply.message).toEqual({ type: 'result', id: 8, value: page });
    expect(reply.transfer).toEqual([page.rgba.buffer]);
  });

  it('hands renderPage its options', async () => {
    const asked: unknown[] = [];
    const engine = fakeEngine({
      renderPage: async (_document, _index, _dpi, options) => {
        asked.push(options);
        return page;
      },
    });
    const request = { kind: 'renderPage', document: 5, pageIndex: 2, dpi: 96 } as const;
    await handleRequest(engine, { id: 8, request });
    await handleRequest(engine, { id: 9, request: { ...request, options: { hideAnnotations: true } } });
    expect(asked).toEqual([undefined, { hideAnnotations: true }]);
  });

  it('turns an engine failure into an error reply for that request', async () => {
    const engine = fakeEngine({
      open: async () => {
        throw new Error('open: PdfiumLibraryInternalError(FormatError)');
      },
    });
    const reply = await handleRequest(engine, {
      id: 9,
      request: { kind: 'open', bytes: new Uint8Array() },
    });
    expect(reply).toEqual({
      message: { type: 'error', id: 9, name: 'Error', message: 'open: PdfiumLibraryInternalError(FormatError)' },
      transfer: [],
    });
  });

  it('passes the password of an open request to the engine', async () => {
    const seen: (string | undefined)[] = [];
    const engine = fakeEngine({
      open: async (_bytes, password) => {
        seen.push(password);
        return opened;
      },
    });
    await handleRequest(engine, { id: 1, request: { kind: 'open', bytes: new Uint8Array(), password: 'secret' } });
    await handleRequest(engine, { id: 2, request: { kind: 'open', bytes: new Uint8Array() } });
    expect(seen).toEqual(['secret', undefined]);
  });

  it('forwards the name of a typed engine error, not only its message', async () => {
    const failure = new Error('the password does not open this document');
    failure.name = 'WrongPassword';
    const engine = fakeEngine({
      open: async () => {
        throw failure;
      },
    });
    const reply = await handleRequest(engine, { id: 3, request: { kind: 'open', bytes: new Uint8Array() } });
    expect(reply.message).toEqual({
      type: 'error',
      id: 3,
      name: 'WrongPassword',
      message: 'the password does not open this document',
    });
  });

  it('names a thrown non-Error value generically', async () => {
    const engine = fakeEngine({
      renderPage: async () => {
        throw 'pdfium aborted';
      },
    });
    const reply = await handleRequest(engine, { id: 4, request: { kind: 'renderPage', document: 5, pageIndex: 0, dpi: 72 } });
    expect(reply.message).toEqual({ type: 'error', id: 4, name: 'Error', message: 'pdfium aborted' });
  });

  it('closes the document a close request names', async () => {
    const closed: number[] = [];
    const engine = fakeEngine({
      close: async (document) => {
        closed.push(document);
      },
    });
    const reply = await handleRequest(engine, { id: 6, request: { kind: 'close', document: 5 } });
    expect(closed).toEqual([5]);
    expect(reply).toEqual({ message: { type: 'result', id: 6, value: undefined }, transfer: [] });
  });

  it('answers the text requests with what the engine found for that document and page', async () => {
    const hits = [{ pageIndex: 1, rects: new Float32Array([1, 2, 3, 4]) }];
    const selection = { text: 'beta', rects: new Float32Array([5, 6, 7, 8]) };
    const calls: unknown[][] = [];
    const engine = fakeEngine({
      search: async (...args) => (calls.push(['search', ...args]), hits),
      selectText: async (...args) => (calls.push(['selectText', ...args]), selection),
      selectWord: async (...args) => (calls.push(['selectWord', ...args]), selection),
    });
    const a = { x: 1, y: 2 };
    const b = { x: 3, y: 4 };
    expect((await handleRequest(engine, { id: 1, request: { kind: 'search', document: 5, query: 'beta', options: { matchCase: false } } })).message).toEqual({
      type: 'result',
      id: 1,
      value: hits,
    });
    const selected = await handleRequest(engine, {
      id: 2,
      request: { kind: 'selectText', document: 5, pageIndex: 1, anchor: a, focus: b },
    });
    expect(selected.message).toEqual({ type: 'result', id: 2, value: selection });
    await handleRequest(engine, { id: 3, request: { kind: 'selectWord', document: 5, pageIndex: 2, point: a } });
    expect(calls).toEqual([
      ['search', 5, 'beta', { matchCase: false }],
      ['selectText', 5, 1, a, b],
      ['selectWord', 5, 2, a],
    ]);
  });

  it('forwards TextExtractionDenied by name, like the password failures', async () => {
    const failure = new Error('text extraction is not permitted');
    failure.name = 'TextExtractionDenied';
    const engine = fakeEngine({
      search: async () => {
        throw failure;
      },
    });
    const reply = await handleRequest(engine, { id: 7, request: { kind: 'search', document: 5, query: 'x' } });
    expect(reply.message).toMatchObject({ type: 'error', id: 7, name: 'TextExtractionDenied' });
  });

  it('answers save with the bytes, transferred instead of copied', async () => {
    const bytes = new Uint8Array([37, 80, 68, 70]);
    const calls: [number, boolean][] = [];
    const engine = fakeEngine({
      saveToBytes: async (document, invalidate) => {
        calls.push([document, invalidate]);
        return bytes;
      },
    });
    const reply = await handleRequest(engine, {
      id: 4,
      request: { kind: 'save', document: 5, invalidateSignatures: true },
    });
    expect(calls).toEqual([[5, true]]);
    expect(reply).toEqual({ message: { type: 'result', id: 4, value: bytes }, transfer: [bytes.buffer] });
  });

  it('answers whether a document holds encrypted content, for the document it names', async () => {
    const calls: number[] = [];
    const engine = fakeEngine({ holdsEncryptedContent: async (document) => (calls.push(document), true) });
    const reply = await handleRequest(engine, { id: 6, request: { kind: 'holdsEncryptedContent', document: 5 } });
    expect(calls).toEqual([5]);
    expect(reply).toEqual({ message: { type: 'result', id: 6, value: true }, transfer: [] });
  });

  it('answers the compress questions for the document they name, copied', async () => {
    const calls: unknown[][] = [];
    const engine = fakeEngine({
      compressionRefusal: async (document) => (calls.push(['refusal', document]), { kind: 'other', message: 'no' }),
      compressionInvalidatesSignatures: async (document) => (calls.push(['signed', document]), true),
    });
    expect(await handleRequest(engine, { id: 1, request: { kind: 'compressPresets' } })).toEqual({
      message: { type: 'result', id: 1, value: ['lossless', 'balanced', 'small'] },
      transfer: [],
    });
    expect(await handleRequest(engine, { id: 2, request: { kind: 'compressionRefusal', document: 5 } })).toEqual({
      message: { type: 'result', id: 2, value: { kind: 'other', message: 'no' } },
      transfer: [],
    });
    expect(
      await handleRequest(engine, { id: 3, request: { kind: 'compressionInvalidatesSignatures', document: 5 } }),
    ).toEqual({ message: { type: 'result', id: 3, value: true }, transfer: [] });
    expect(calls).toEqual([
      ['refusal', 5],
      ['signed', 5],
    ]);
  });

  it('answers a compressed save with its report, the PDF transferred instead of copied', async () => {
    const calls: unknown[][] = [];
    const engine = fakeEngine({
      saveCompressedToBytes: async (...args) => (calls.push(args), compressed),
    });
    const reply = await handleRequest(engine, {
      id: 6,
      request: { kind: 'saveCompressed', document: 5, preset: 'balanced', invalidateSignatures: true },
    });
    expect(calls).toEqual([[5, 'balanced', true]]);
    expect(reply).toEqual({
      message: { type: 'result', id: 6, value: compressed },
      transfer: [compressed.bytes.buffer],
    });
  });

  it('answers the page-content questions for the page they name, copied', async () => {
    const calls: unknown[][] = [];
    const page = {
      runs: [
        {
          kind: 'run' as const,
          id: 3,
          pageIndex: 1,
          rect: { left: 1, top: 2, width: 3, height: 4 },
          fontName: 'F1',
          fontKind: 'standard14' as const,
          text: 'Hi',
          editable: true,
          pending: false,
        },
      ],
      images: [],
      paths: [],
    };
    const engine = fakeEngine({
      readPageContent: async (...args) => (calls.push(args), page),
      textRunStyle: async (...args) => (calls.push(args), null),
      pageFontFamilies: async (...args) => (calls.push(args), { F1: 'Helvetica' }),
      contentBaseGeneration: async (...args) => (calls.push(args), 2),
    });
    expect(await handleRequest(engine, { id: 1, request: { kind: 'readPageContent', document: 5, pageIndex: 1 } })).toEqual({
      message: { type: 'result', id: 1, value: page },
      transfer: [],
    });
    await handleRequest(engine, { id: 2, request: { kind: 'textRunStyle', document: 5, pageIndex: 1, runId: 3 } });
    expect(await handleRequest(engine, { id: 3, request: { kind: 'pageFontFamilies', document: 5, pageIndex: 0 } })).toEqual({
      message: { type: 'result', id: 3, value: { F1: 'Helvetica' } },
      transfer: [],
    });
    await handleRequest(engine, { id: 4, request: { kind: 'contentBaseGeneration', document: 5 } });
    expect(calls).toEqual([[5, 1], [5, 1, 3], [5, 0], [5]]);
  });

  it('answers how text looks, copied', async () => {
    const calls: unknown[] = [];
    const offer = { runs: [{ sizePt: 12, letterSpacingPt: 0, color: null, sizeRefusal: null, colorRefusal: null }], paragraph: null };
    const engine = fakeEngine({ textOffer: async (...args) => (calls.push(args), offer) });
    expect(await handleRequest(engine, { id: 1, request: { kind: 'textOffer', document: 5, pageIndex: 1, runIds: [3] } })).toEqual({
      message: { type: 'result', id: 1, value: offer },
      transfer: [],
    });
    expect(calls).toEqual([[5, 1, [3]]]);
  });

  it('answers the format of a text, copied', async () => {
    const calls: unknown[] = [];
    const format = { sizePt: 12, color: { r: 1, g: 2, b: 3 }, italic: false };
    const engine = fakeEngine({ copyTextFormat: async (...args) => (calls.push(args), format) });
    expect(await handleRequest(engine, { id: 1, request: { kind: 'copyTextFormat', document: 5, pageIndex: 1, runIds: [3] } })).toEqual({
      message: { type: 'result', id: 1, value: format },
      transfer: [],
    });
    expect(calls).toEqual([[5, 1, [3]]]);
  });

  it('answers which ways a selection can go, copied', async () => {
    const calls: unknown[] = [];
    const offer = { forward: null, backward: 'RestackNothingBelow', toFront: null, toBack: 'RestackAlreadyBack' } as const;
    const engine = fakeEngine({ restackOffer: async (...args) => (calls.push(args), offer) });
    const members = { runIds: [], imageIds: [2], pathIds: [3] };
    expect(await handleRequest(engine, { id: 1, request: { kind: 'restackOffer', document: 5, pageIndex: 1, members } })).toEqual({
      message: { type: 'result', id: 1, value: offer },
      transfer: [],
    });
    expect(calls).toEqual([[5, 1, members]]);
  });

  it('forwards why some text cannot be changed as asked', async () => {
    const refusal = Object.assign(new Error('other text is in the way'), { name: 'UnsupportedOperation', reason: 'inTheWay' });
    const engine = fakeEngine({ undo: async () => Promise.reject(refusal) });
    expect((await handleRequest(engine, { id: 1, request: { kind: 'undo', document: 5 } })).message).toEqual({
      type: 'error',
      id: 1,
      name: 'UnsupportedOperation',
      message: 'other text is in the way',
      reason: 'inTheWay',
    });
  });

  it('answers whether a selection can be mirrored and turned, copied', async () => {
    const calls: unknown[] = [];
    const offer = { refusal: 'TransformText', angle: null, oblique: false } as const;
    const engine = fakeEngine({ transformOffer: async (...args) => (calls.push(args), offer) });
    const members = { runIds: [1], imageIds: [2], pathIds: [] };
    expect(await handleRequest(engine, { id: 1, request: { kind: 'transformOffer', document: 5, pageIndex: 1, members } })).toEqual({
      message: { type: 'result', id: 1, value: offer },
      transfer: [],
    });
    expect(calls).toEqual([[5, 1, members]]);
  });

  it('answers how an image is cropped copied, and the page with the whole of it transferred', async () => {
    const calls: unknown[] = [];
    const offer = { refusal: 'CropInForm', hidden: { left: 1, top: 2, right: 3, bottom: 4 }, corners: null, least: 0.01 } as const;
    const engine = fakeEngine({
      cropOffer: async (...args) => (calls.push(args), offer),
      renderUncropped: async (...args) => (calls.push(args), page),
    });
    expect(await handleRequest(engine, { id: 1, request: { kind: 'cropOffer', document: 5, pageIndex: 1, imageId: 7 } })).toEqual({
      message: { type: 'result', id: 1, value: offer },
      transfer: [],
    });
    const options = { hideAnnotations: true };
    const drawn = await handleRequest(engine, { id: 2, request: { kind: 'renderUncropped', document: 5, pageIndex: 1, imageId: 7, dpi: 96, options } });
    expect(drawn).toEqual({ message: { type: 'result', id: 2, value: page }, transfer: [page.rgba.buffer] });
    expect(calls).toEqual([[5, 1, 7], [5, 1, 7, 96, options]]);
  });

  it("answers a run's look copied and its font program's bytes transferred", async () => {
    const calls: unknown[] = [];
    const state = { bold: false, italic: true, underline: false, strike: false, canRemoveBold: true, canRemoveItalic: false };
    const bytes = new Uint8Array([0, 1, 0, 0]);
    const engine = fakeEngine({
      textRunLook: async (...args) => (calls.push(args), state),
      textRunFontProgram: async (...args) => (calls.push(args), { format: 'trueType', bytes }),
    });
    expect(await handleRequest(engine, { id: 1, request: { kind: 'textRunLook', document: 5, pageIndex: 1, runId: 3 } })).toEqual({
      message: { type: 'result', id: 1, value: state },
      transfer: [],
    });
    expect(
      await handleRequest(engine, { id: 2, request: { kind: 'textRunFontProgram', document: 5, pageIndex: 1, runId: 3 } }),
    ).toEqual({
      message: { type: 'result', id: 2, value: { format: 'trueType', bytes } },
      transfer: [bytes.buffer],
    });
    const none = fakeEngine();
    expect(await handleRequest(none, { id: 3, request: { kind: 'textRunFontProgram', document: 5, pageIndex: 1, runId: 3 } })).toEqual({
      message: { type: 'result', id: 3, value: null },
      transfer: [],
    });
    expect(calls).toEqual([[5, 1, 3], [5, 1, 3]]);
  });

  it('answers whether an image can be replaced, and relays its refusal', async () => {
    const calls: unknown[] = [];
    const engine = fakeEngine({
      checkImageReplacement: async (...args) => {
        calls.push(args);
        if (args[2] === 9) throw Object.assign(new Error('save before replacing an image with a pending edit'), { name: 'UnsupportedOperation' });
      },
    });
    expect(await handleRequest(engine, { id: 1, request: { kind: 'checkImageReplacement', document: 5, pageIndex: 1, imageId: 3 } })).toEqual({
      message: { type: 'result', id: 1, value: undefined },
      transfer: [],
    });
    const refused = await handleRequest(engine, { id: 2, request: { kind: 'checkImageReplacement', document: 5, pageIndex: 1, imageId: 9 } });
    expect(refused.message).toMatchObject({ type: 'error', id: 2, name: 'UnsupportedOperation' });
    expect(calls).toEqual([[5, 1, 3], [5, 1, 9]]);
  });

  it('copies a selection into a clip whose PDF moves to the page', async () => {
    const calls: unknown[] = [];
    const clip = { pdf: new Uint8Array([37, 80]), bbox: [1, 2, 3, 4] as const, rect: { left: 1, top: 2, width: 3, height: 4 }, fromEncrypted: true };
    const engine = fakeEngine({
      copyContentSelection: async (...args) => (calls.push(args), clip),
    });
    const members = { runIds: [1], imageIds: [], pathIds: [2] };
    expect(
      await handleRequest(engine, { id: 1, request: { kind: 'copyContentSelection', document: 5, pageIndex: 1, members, forCut: true } }),
    ).toEqual({ message: { type: 'result', id: 1, value: clip }, transfer: [clip.pdf.buffer] });
    expect(calls).toEqual([[5, 1, members, true]]);
  });

  it('answers the watermark questions, copied', async () => {
    const calls: unknown[] = [];
    const engine = fakeEngine({
      watermarkRefusal: async (document) => (calls.push(document), 'content editing is not permitted'),
    });
    expect(await handleRequest(engine, { id: 1, request: { kind: 'watermarkDefaults' } })).toEqual({
      message: { type: 'result', id: 1, value: look },
      transfer: [],
    });
    expect(await handleRequest(engine, { id: 2, request: { kind: 'watermarkRefusal', document: 5 } })).toEqual({
      message: { type: 'result', id: 2, value: 'content editing is not permitted' },
      transfer: [],
    });
    expect(calls).toEqual([5]);
  });

  it('reads the signatures of the document named, against the trust list given', async () => {
    const calls: unknown[][] = [];
    const read = { signatures: [], pendingEdits: true };
    const info = { commonName: 'Ana', subject: 'CN=Ana', notAfter: 1, der: new Uint8Array([1]) };
    const engine = fakeEngine({
      readSignatures: async (document, trusted) => (calls.push(['read', document, trusted.length]), read),
      describeCertificate: async (der) => (calls.push(['describe', der.length]), info),
    });
    const trusted = [new Uint8Array([1]), new Uint8Array([2])];
    expect(await handleRequest(engine, { id: 1, request: { kind: 'readSignatures', document: 5, trusted } })).toEqual({
      message: { type: 'result', id: 1, value: read },
      transfer: [],
    });
    expect(await handleRequest(engine, { id: 2, request: { kind: 'describeCertificate', der: new Uint8Array([1, 2]) } })).toEqual({
      message: { type: 'result', id: 2, value: info },
      transfer: [],
    });
    expect(calls).toEqual([
      ['read', 5, 2],
      ['describe', 2],
    ]);
  });

  it('answers the document-properties questions for the document they name, copied', async () => {
    const calls: unknown[][] = [];
    const properties = { title: 'Report', author: 'Ana', subject: null, keywords: null, creator: null, producer: null };
    const engine = fakeEngine({
      documentProperties: async (document) => (calls.push(['read', document]), properties),
      metadataRefusal: async (document) => (calls.push(['refusal', document]), 'no'),
    });
    expect(await handleRequest(engine, { id: 1, request: { kind: 'documentProperties', document: 5 } })).toEqual({
      message: { type: 'result', id: 1, value: properties },
      transfer: [],
    });
    expect(await handleRequest(engine, { id: 2, request: { kind: 'metadataRefusal', document: 5 } })).toEqual({
      message: { type: 'result', id: 2, value: 'no' },
      transfer: [],
    });
    expect(calls).toEqual([
      ['read', 5],
      ['refusal', 5],
    ]);
  });

  it('answers the protect questions for the document they name, copied', async () => {
    const calls: unknown[][] = [];
    const engine = fakeEngine({
      protectionRefusal: async (document) => (calls.push(['refusal', document]), 'no'),
      protectionInvalidatesSignatures: async (document) => (calls.push(['signed', document]), true),
    });
    expect(await handleRequest(engine, { id: 1, request: { kind: 'protectionRefusal', document: 5 } })).toEqual({
      message: { type: 'result', id: 1, value: 'no' },
      transfer: [],
    });
    expect(
      await handleRequest(engine, { id: 2, request: { kind: 'protectionInvalidatesSignatures', document: 5 } }),
    ).toEqual({ message: { type: 'result', id: 2, value: true }, transfer: [] });
    expect(calls).toEqual([
      ['refusal', 5],
      ['signed', 5],
    ]);
  });

  it('answers a protect request with the protected PDF, transferred instead of copied', async () => {
    const calls: unknown[][] = [];
    const bytes = new Uint8Array([37, 80, 68, 70]);
    const engine = fakeEngine({ protectToBytes: async (...args) => (calls.push(args), bytes) });
    const reply = await handleRequest(engine, {
      id: 7,
      request: { kind: 'protect', document: 5, openPassword: 'o', permissionsPassword: 'p', invalidateSignatures: true },
    });
    expect(calls).toEqual([[5, { openPassword: 'o', permissionsPassword: 'p' }, true]]);
    expect(reply).toEqual({ message: { type: 'result', id: 7, value: bytes }, transfer: [bytes.buffer] });
  });

  it('answers the remove-password questions copied, and the copy transferred', async () => {
    const calls: unknown[][] = [];
    const bytes = new Uint8Array([37, 80, 68, 70]);
    const engine = fakeEngine({
      unprotectionNeedsPermissionsPassword: async (document) => (calls.push(['needs', document]), true),
      unprotectionInvalidatesSignatures: async (document) => (calls.push(['signed', document]), true),
      unprotectToBytes: async (...args) => (calls.push(['unprotect', ...args]), bytes),
    });
    expect(await handleRequest(engine, { id: 1, request: { kind: 'unprotectionNeedsPermissionsPassword', document: 5 } })).toEqual({
      message: { type: 'result', id: 1, value: true },
      transfer: [],
    });
    expect(
      await handleRequest(engine, { id: 2, request: { kind: 'unprotectionInvalidatesSignatures', document: 5 } }),
    ).toEqual({ message: { type: 'result', id: 2, value: true }, transfer: [] });
    expect(
      await handleRequest(engine, {
        id: 3,
        request: { kind: 'unprotect', document: 5, permissionsPassword: 'owner-pw', invalidateSignatures: true },
      }),
    ).toEqual({ message: { type: 'result', id: 3, value: bytes }, transfer: [bytes.buffer] });
    expect(calls).toEqual([
      ['needs', 5],
      ['signed', 5],
      ['unprotect', 5, 'owner-pw', true],
    ]);
  });

  it('answers the certificate requests with ids and names only, copied', async () => {
    const calls: unknown[][] = [];
    const certificate = { id: 3, identities: [{ id: 'k', displayName: 'alias', signerName: 'Ana' }] };
    const engine = fakeEngine({
      openSigningCertificate: async (...args) => (calls.push(['open', ...args]), certificate),
      closeSigningCertificate: async (id) => (calls.push(['close', id]), true),
      signingRefusal: async (document) => (calls.push(['refusal', document]), null),
    });
    const pfx = new Uint8Array([0x30]);
    const opened = await handleRequest(engine, { id: 1, request: { kind: 'openSigningCertificate', bytes: pfx, password: 'pw' } });
    expect(opened).toEqual({ message: { type: 'result', id: 1, value: certificate }, transfer: [] });
    expect(JSON.stringify(opened)).not.toContain('pw');
    expect(await handleRequest(engine, { id: 2, request: { kind: 'closeSigningCertificate', id: 3 } })).toEqual({
      message: { type: 'result', id: 2, value: true },
      transfer: [],
    });
    expect(await handleRequest(engine, { id: 3, request: { kind: 'signingRefusal', document: 5 } })).toEqual({
      message: { type: 'result', id: 3, value: null },
      transfer: [],
    });
    expect(calls).toEqual([
      ['open', pfx, 'pw'],
      ['close', 3],
      ['refusal', 5],
    ]);
  });

  it('answers a sign request with the signed PDF, transferred instead of copied', async () => {
    const calls: unknown[][] = [];
    const bytes = new Uint8Array([37, 80, 68, 70]);
    const engine = fakeEngine({ signToBytes: async (...args) => (calls.push(args), bytes) });
    const placement = { pageIndex: 0, rect: { left: 1, top: 2, width: 3, height: 4 }, lines: ['Signed'] };
    const reply = await handleRequest(engine, {
      id: 7,
      request: { kind: 'sign', document: 5, certificate: 3, identityId: 'k', placement },
    });
    expect(calls).toEqual([[5, 3, 'k', placement]]);
    expect(reply).toEqual({ message: { type: 'result', id: 7, value: bytes }, transfer: [bytes.buffer] });
  });

  it('answers an images-to-PDF request with the new PDF transferred, and an unreadable image copied', async () => {
    const calls: unknown[][] = [];
    const bytes = new Uint8Array([37, 80, 68, 70]);
    const image = new Uint8Array([0x89]);
    const engine = fakeEngine({
      imagesToPdf: async (images, options) => (
        calls.push([images, options]),
        images.length > 1 ? { kind: 'created', bytes } : { kind: 'unreadable', index: 0, reason: 'bad' }
      ),
    });
    const request = { kind: 'imagesToPdf', images: [image, image], pageSize: 'fit', margin: 'none' } as const;
    expect(await handleRequest(engine, { id: 4, request })).toEqual({
      message: { type: 'result', id: 4, value: { kind: 'created', bytes } },
      transfer: [bytes.buffer],
    });
    expect(await handleRequest(engine, { id: 5, request: { ...request, images: [image] } })).toEqual({
      message: { type: 'result', id: 5, value: { kind: 'unreadable', index: 0, reason: 'bad' } },
      transfer: [],
    });
    expect(calls[0]).toEqual([[image, image], { pageSize: 'fit', margin: 'none' }]);
  });

  it('answers the extract questions and a split plan, copied', async () => {
    const calls: unknown[][] = [];
    const parts = [{ first: 0, last: 1, fileName: 'a-part1.pdf' }];
    const engine = fakeEngine({
      extractionRefusal: async (document) => (calls.push(['refusal', document]), 'no'),
      extractSourceIsSigned: async (document) => (calls.push(['signed', document]), true),
      planSplit: async (...args) => (calls.push(['split', ...args]), parts),
    });
    expect(await handleRequest(engine, { id: 1, request: { kind: 'extractionRefusal', document: 5 } })).toEqual({
      message: { type: 'result', id: 1, value: 'no' },
      transfer: [],
    });
    expect(await handleRequest(engine, { id: 2, request: { kind: 'extractSourceIsSigned', document: 5 } })).toEqual({
      message: { type: 'result', id: 2, value: true },
      transfer: [],
    });
    expect(
      await handleRequest(engine, { id: 3, request: { kind: 'planSplit', cuts: '2', totalPages: 3, documentName: 'a.pdf' } }),
    ).toEqual({ message: { type: 'result', id: 3, value: parts }, transfer: [] });
    expect(calls).toEqual([
      ['refusal', 5],
      ['signed', 5],
      ['split', '2', 3, 'a.pdf'],
    ]);
  });

  it('answers an extract request with the new PDF, transferred instead of copied', async () => {
    const calls: unknown[][] = [];
    const bytes = new Uint8Array([37, 80, 68, 70]);
    const engine = fakeEngine({ extractPages: async (...args) => (calls.push(args), bytes) });
    const reply = await handleRequest(engine, { id: 7, request: { kind: 'extract', document: 5, pages: [1, 2] } });
    expect(calls).toEqual([[5, [1, 2]]]);
    expect(reply).toEqual({ message: { type: 'result', id: 7, value: bytes }, transfer: [bytes.buffer] });
  });

  it('answers the flatten question copied, and the flattened copy with its bytes transferred', async () => {
    const calls: unknown[][] = [];
    const copy = { bytes: new Uint8Array([37, 80, 68, 70]), flattened: 2, keptWithoutAppearance: 1, keptHidden: 0, signed: true };
    const engine = fakeEngine({
      flattenRefusal: async (document) => (calls.push(['refusal', document]), 'no'),
      flattenToBytes: async (document) => (calls.push(['flatten', document]), copy),
    });
    expect(await handleRequest(engine, { id: 1, request: { kind: 'flattenRefusal', document: 5 } })).toEqual({
      message: { type: 'result', id: 1, value: 'no' },
      transfer: [],
    });
    expect(await handleRequest(engine, { id: 2, request: { kind: 'flatten', document: 5 } })).toEqual({
      message: { type: 'result', id: 2, value: copy },
      transfer: [copy.bytes.buffer],
    });
    expect(calls).toEqual([
      ['refusal', 5],
      ['flatten', 5],
    ]);
  });

  it('forwards InvalidPasswords by name, and its reply carries no password', async () => {
    const engine = fakeEngine({
      protectToBytes: async () => {
        throw Object.assign(new Error('the open and permissions passwords must be different'), { name: 'InvalidPasswords' });
      },
    });
    const reply = await handleRequest(engine, {
      id: 8,
      request: { kind: 'protect', document: 5, openPassword: 'secret-1', permissionsPassword: 'secret-1', invalidateSignatures: false },
    });
    expect(reply.message).toEqual({
      type: 'error',
      id: 8,
      name: 'InvalidPasswords',
      message: 'the open and permissions passwords must be different',
    });
    expect(JSON.stringify(reply)).not.toContain('secret-1');
  });

  it('answers the image-export questions with what the engine says, copied', async () => {
    const calls: unknown[][] = [];
    const engine = fakeEngine({
      parsePageSelection: async (...args) => (calls.push(['parse', ...args]), [0, 2]),
      pageImageFileNames: async (...args) => (calls.push(['names', ...args]), ['r-1.png', 'r-3.png']),
      firstPageTooLargeToExport: async (...args) => (calls.push(['ceiling', ...args]), 2),
      openImageExport: async (...args) => (calls.push(['open', ...args]), { handle: 9, pageCount: 3 }),
      closeImageExport: async (...args) => (calls.push(['close', ...args]), true),
      openPrintSnapshot: async (...args) => (calls.push(['print', ...args]), { handle: 10, pageCount: 2 }),
    });
    const value = async (id: number, request: Parameters<typeof handleRequest>[1]['request']) =>
      (await handleRequest(engine, { id, request })).message;
    expect(await value(1, { kind: 'imageExportFormats' })).toEqual({ type: 'result', id: 1, value: ['png', 'jpeg'] });
    expect(await value(2, { kind: 'parsePageSelection', input: '1,3', totalPages: 3 })).toEqual({
      type: 'result',
      id: 2,
      value: [0, 2],
    });
    expect(
      await value(3, { kind: 'pageImageFileNames', documentName: 'r.pdf', pages: [0, 2], totalPages: 3, format: 'png' }),
    ).toEqual({ type: 'result', id: 3, value: ['r-1.png', 'r-3.png'] });
    expect(await value(4, { kind: 'firstPageTooLargeToExport', document: 5, pages: [0, 2], dpi: 600 })).toEqual({
      type: 'result',
      id: 4,
      value: 2,
    });
    expect(await value(5, { kind: 'openImageExport', document: 5 })).toEqual({
      type: 'result',
      id: 5,
      value: { handle: 9, pageCount: 3 },
    });
    expect(await value(6, { kind: 'closeImageExport', export: 9 })).toEqual({ type: 'result', id: 6, value: true });
    expect(await value(7, { kind: 'openPrintSnapshot', document: 5 })).toEqual({
      type: 'result',
      id: 7,
      value: { handle: 10, pageCount: 2 },
    });
    expect(calls).toEqual([
      ['parse', '1,3', 3],
      ['names', 'r.pdf', [0, 2], 3, 'png'],
      ['ceiling', 5, [0, 2], 600],
      ['open', 5],
      ['close', 9],
      ['print', 5],
    ]);
  });

  it('answers an exported page with its bytes transferred instead of copied', async () => {
    const image = new Uint8Array([0x89, 0x50, 0x4e, 0x47]);
    const calls: unknown[][] = [];
    const engine = fakeEngine({ exportPageImage: async (...args) => (calls.push(args), image) });
    const reply = await handleRequest(engine, {
      id: 7,
      request: { kind: 'exportPageImage', export: 9, pageIndex: 1, dpi: 150, format: 'jpeg' },
    });
    expect(calls).toEqual([[9, 1, 150, 'jpeg']]);
    expect(reply).toEqual({ message: { type: 'result', id: 7, value: image }, transfer: [image.buffer] });
  });

  it("forwards InvalidPageSelection by name with the core's sentence", async () => {
    const failure = new Error('Page 9 does not exist');
    failure.name = 'InvalidPageSelection';
    const engine = fakeEngine({
      parsePageSelection: async () => {
        throw failure;
      },
    });
    const reply = await handleRequest(engine, { id: 8, request: { kind: 'parsePageSelection', input: '9', totalPages: 3 } });
    expect(reply.message).toMatchObject({ type: 'error', id: 8, name: 'InvalidPageSelection', message: 'Page 9 does not exist' });
  });

  it('forwards SignaturesWouldBeInvalidated by name', async () => {
    const failure = new Error('the document is signed');
    failure.name = 'SignaturesWouldBeInvalidated';
    const engine = fakeEngine({
      saveToBytes: async () => {
        throw failure;
      },
    });
    const reply = await handleRequest(engine, {
      id: 9,
      request: { kind: 'save', document: 5, invalidateSignatures: false },
    });
    expect(reply.message).toMatchObject({ type: 'error', id: 9, name: 'SignaturesWouldBeInvalidated' });
  });

  it('answers the edit requests with the edited document, for the document they name', async () => {
    const calls: unknown[][] = [];
    const engine = fakeEngine({
      applyEdit: async (...args) => (calls.push(['applyEdit', ...args]), edited),
      undo: async (...args) => (calls.push(['undo', ...args]), edited),
      redo: async (...args) => (calls.push(['redo', ...args]), edited),
    });
    const edit = { kind: 'move', from: 0, count: 2, to: 3 } as const;
    expect(await handleRequest(engine, { id: 1, request: { kind: 'applyEdit', document: 5, edit } })).toEqual({
      message: { type: 'result', id: 1, value: edited },
      transfer: [],
    });
    await handleRequest(engine, { id: 2, request: { kind: 'undo', document: 5 } });
    await handleRequest(engine, { id: 3, request: { kind: 'redo', document: 5 } });
    expect(calls).toEqual([
      ['applyEdit', 5, edit],
      ['undo', 5],
      ['redo', 5],
    ]);
  });

  it('answers the import requests for the document and sources they name', async () => {
    const calls: unknown[][] = [];
    const prepared = { id: 3, pageCount: 2, warnings: ['w'] };
    const imported = { ...edited, sourceIds: [7] };
    const engine = fakeEngine({
      prepareImport: async (...args) => (calls.push(['prepareImport', ...args]), prepared),
      discardImport: async (...args) => void calls.push(['discardImport', ...args]),
      importPrepared: async (...args) => (calls.push(['importPrepared', ...args]), imported),
    });
    const bytes = new Uint8Array([1]);
    expect(await handleRequest(engine, { id: 1, request: { kind: 'prepareImport', bytes, password: 'pw' } })).toEqual({
      message: { type: 'result', id: 1, value: prepared },
      transfer: [],
    });
    expect(await handleRequest(engine, { id: 2, request: { kind: 'discardImport', id: 3 } })).toEqual({
      message: { type: 'result', id: 2, value: undefined },
      transfer: [],
    });
    expect(
      await handleRequest(engine, { id: 3, request: { kind: 'importPrepared', document: 5, ids: [3, 4], index: 1 } }),
    ).toEqual({ message: { type: 'result', id: 3, value: imported }, transfer: [] });
    expect(calls).toEqual([
      ['prepareImport', bytes, 'pw'],
      ['discardImport', 3],
      ['importPrepared', 5, [3, 4], 1],
    ]);
  });

  it('answers a duplicate with the edited document, and forwards its refusal by name', async () => {
    const calls: unknown[][] = [];
    const duplicated = { ...edited, notes: ['tags' as const] };
    const engine = fakeEngine({ duplicatePages: async (...args) => (calls.push(args), duplicated) });
    const request = { kind: 'duplicatePages', document: 5, from: 1, count: 2 } as const;
    expect(await handleRequest(engine, { id: 1, request })).toEqual({
      message: { type: 'result', id: 1, value: duplicated },
      transfer: [],
    });
    expect(calls).toEqual([[5, 1, 2]]);

    const refusal = Object.assign(new Error('save it first'), { name: 'UnsavedPageEdits' });
    const refusing = fakeEngine({ duplicatePages: async () => Promise.reject(refusal) });
    expect((await handleRequest(refusing, { id: 2, request })).message).toMatchObject({
      type: 'error',
      name: 'UnsavedPageEdits',
      message: 'save it first',
    });
  });

  it('forwards a password failure of an import source by name', async () => {
    const failure = new Error('password needed');
    failure.name = 'PasswordRequired';
    const engine = fakeEngine({
      prepareImport: async () => {
        throw failure;
      },
    });
    const reply = await handleRequest(engine, { id: 6, request: { kind: 'prepareImport', bytes: new Uint8Array([1]) } });
    expect(reply.message).toMatchObject({ type: 'error', id: 6, name: 'PasswordRequired' });
  });

  it('answers the annotation requests for the document they name', async () => {
    const calls: unknown[][] = [];
    const highlight = {
      kind: 'highlight' as const,
      id: 0,
      pageIndex: 0,
      rect: { left: 1, top: 2, width: 3, height: 4 },
      color: { r: 255, g: 255, b: 0 },
    };
    const note = {
      pageIndex: 0,
      rect: { left: 1, top: 2, width: 3, height: 4 },
      contents: 'Hi',
      author: 'Ana',
      date: null,
      annotationId: null,
    };
    const thread = {
      pageIndex: 0,
      rect: note.rect,
      subtype: 'Text',
      contents: 'Hi',
      author: 'Ana',
      date: null,
      color: null,
      resolved: false,
      status: null,
      annotationId: null,
      replies: [],
      listed: [],
    };
    const layout = { fontSizePt: 12, lines: [{ text: 'Hi', xPt: 2, baselineFromTopPt: 11 }], overflow: false };
    const box = { left: 5, top: 6, width: 144, height: 72 };
    const engine = fakeEngine({
      annotations: async (...args) => (calls.push(['annotations', ...args]), [highlight]),
      comments: async (...args) => (calls.push(['comments', ...args]), [note]),
      commentThreads: async (...args) => (calls.push(['commentThreads', ...args]), [thread]),
      freeTextLayout: async (...args) => (calls.push(['freeTextLayout', ...args]), layout),
      stampPlacement: async (...args) => (calls.push(['stampPlacement', ...args]), box),
    });
    const image = new Uint8Array([9]);
    const replies = [
      await handleRequest(engine, { id: 1, request: { kind: 'annotations', document: 5 } }),
      await handleRequest(engine, { id: 2, request: { kind: 'comments', document: 5 } }),
      await handleRequest(engine, { id: 3, request: { kind: 'freeTextLayout', contents: 'Hi', widthPt: 50, heightPt: 20, style: { sizePt: 9 } } }),
      await handleRequest(engine, {
        id: 4,
        request: { kind: 'stampPlacement', document: 5, pageIndex: 1, image, anchor: { x: 5, y: 6 } },
      }),
      await handleRequest(engine, { id: 5, request: { kind: 'commentThreads', document: 5 } }),
    ];
    expect(replies).toEqual([
      { message: { type: 'result', id: 1, value: [highlight] }, transfer: [] },
      { message: { type: 'result', id: 2, value: [note] }, transfer: [] },
      { message: { type: 'result', id: 3, value: layout }, transfer: [] },
      { message: { type: 'result', id: 4, value: box }, transfer: [] },
      { message: { type: 'result', id: 5, value: [thread] }, transfer: [] },
    ]);
    expect(calls).toEqual([
      ['annotations', 5],
      ['comments', 5],
      ['freeTextLayout', 'Hi', 50, 20, { sizePt: 9 }],
      ['stampPlacement', 5, 1, image, { x: 5, y: 6 }],
      ['commentThreads', 5],
    ]);
  });

  it('answers the form fields of the document it names, and forwards a fill and its refusal', async () => {
    const field = {
      kind: 'checkbox' as const,
      id: 1,
      pageIndex: 0,
      name: 'agree',
      rect: { left: 1, top: 2, width: 3, height: 4 },
      existing: true,
      checked: true,
    };
    const calls: unknown[][] = [];
    const failure = new Error('no form field with id 9');
    failure.name = 'FormFieldNotFound';
    const engine = fakeEngine({
      formFields: async (...args) => (calls.push(['formFields', ...args]), [field]),
      applyEdit: async (...args) => {
        calls.push(['applyEdit', ...args]);
        throw failure;
      },
    });
    const listed = await handleRequest(engine, { id: 1, request: { kind: 'formFields', document: 5 } });
    expect(listed).toEqual({ message: { type: 'result', id: 1, value: [field] }, transfer: [] });
    const edit = { kind: 'setFieldValue', fieldId: 9, value: { kind: 'checked', checked: false } } as const;
    const refused = await handleRequest(engine, { id: 2, request: { kind: 'applyEdit', document: 5, edit } });
    expect(refused.message).toMatchObject({ type: 'error', id: 2, name: 'FormFieldNotFound' });
    expect(calls).toEqual([
      ['formFields', 5],
      ['applyEdit', 5, edit],
    ]);
  });

  it('forwards EncodingGap by name, so a dialog can stay open', async () => {
    const failure = new Error("'日' cannot be shown in this font (WinAnsi)");
    failure.name = 'EncodingGap';
    const engine = fakeEngine({
      freeTextLayout: async () => {
        throw failure;
      },
    });
    const reply = await handleRequest(engine, {
      id: 8,
      request: { kind: 'freeTextLayout', contents: '日', widthPt: 50, heightPt: 20 },
    });
    expect(reply.message).toMatchObject({ type: 'error', id: 8, name: 'EncodingGap' });
  });

  it('forwards EditNotPermitted by name', async () => {
    const failure = new Error('the document does not permit page assembly');
    failure.name = 'EditNotPermitted';
    const engine = fakeEngine({
      applyEdit: async () => {
        throw failure;
      },
    });
    const edit = { kind: 'remove', from: 0, count: 1 } as const;
    const reply = await handleRequest(engine, { id: 4, request: { kind: 'applyEdit', document: 5, edit } });
    expect(reply.message).toMatchObject({ type: 'error', id: 4, name: 'EditNotPermitted' });
  });
});
