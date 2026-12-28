import { describe, expect, it } from 'vitest';
import { EngineClient } from './client.js';
import { EngineError } from './errors.js';
import { textStyleRefusal } from './textStyleRefusal.js';
import type { EngineResults, MessagePortLike, RequestEnvelope, WorkerMessage } from './protocol.js';

/** A port whose sent messages are recorded and whose replies the test drives. */
function fakePort() {
  const sent: { message: RequestEnvelope; transfer?: Transferable[] }[] = [];
  const listeners: ((event: MessageEvent<WorkerMessage>) => void)[] = [];
  const port: MessagePortLike<WorkerMessage, RequestEnvelope> = {
    postMessage: (message, transfer) => sent.push({ message, transfer }),
    addEventListener: (_type, listener) => listeners.push(listener),
  };
  const reply = (data: WorkerMessage) =>
    listeners.forEach((listener) => listener(new MessageEvent('message', { data })));
  return { port, sent, reply };
}

describe('EngineClient', () => {
  it('resolves ready when the worker reports ready', async () => {
    const { port, reply } = fakePort();
    const client = new EngineClient(port);
    reply({ type: 'ready' });
    await expect(client.ready).resolves.toBeUndefined();
  });

  it('rejects ready and every later call when the worker reports a fatal error', async () => {
    const { port, sent, reply } = fakePort();
    const client = new EngineClient(port);
    reply({ type: 'fatal', message: 'pdfium runtime aborted' });
    await expect(client.ready).rejects.toThrow('pdfium runtime aborted');
    await expect(client.open(new Uint8Array([1]))).rejects.toThrow('pdfium runtime aborted');
    expect(sent).toHaveLength(0);
  });

  it('transfers the document bytes and resolves open with the matching reply', async () => {
    const { port, sent, reply } = fakePort();
    const client = new EngineClient(port);
    const bytes = new Uint8Array([37, 80, 68, 70]);
    const opened = client.open(bytes);

    expect(sent).toHaveLength(1);
    const [{ message, transfer }] = sent as [(typeof sent)[number]];
    expect(message.request).toEqual({ kind: 'open', bytes, password: undefined });
    expect(transfer).toEqual([bytes.buffer]);

    const pages = [{ widthPt: 612, heightPt: 792, rotationDegrees: 0 }];
    const value = {
      handle: 3,
      info: {
        pageCount: 1,
        pages,
        pageIds: [0],
        textExtractionAllowed: true,
        documentAssemblyAllowed: true,
        blocks: [],
        importRefusal: null,
        annotationEditingAllowed: true,
        formFillAllowed: true,
        printAllowed: true,
      },
    };
    reply({ type: 'result', id: message.id, value });
    await expect(opened).resolves.toEqual(value);
  });

  it('correlates out-of-order replies by request id', async () => {
    const { port, sent, reply } = fakePort();
    const client = new EngineClient(port);
    const first = client.renderPage(0, 0, 100);
    const second = client.renderPage(0, 1, 200);
    const [a, b] = sent.map((s) => s.message.id) as [number, number];
    expect(a).not.toBe(b);

    const page = { width: 2, height: 1, rgba: new Uint8ClampedArray(8) };
    reply({ type: 'error', id: b, name: 'PageIndexOutOfBounds', message: 'page 1: out of range' });
    reply({ type: 'result', id: a, value: page });

    await expect(first).resolves.toBe(page);
    await expect(second).rejects.toThrow('page 1: out of range');
  });

  it('fails pending and future requests when the worker dies', async () => {
    const { port, sent } = fakePort();
    const client = new EngineClient(port);
    const pending = client.renderPage(0, 0, 100);
    client.fail('worker script did not load');
    await expect(pending).rejects.toThrow('worker script did not load');
    await expect(client.ready).rejects.toThrow('worker script did not load');
    await expect(client.renderPage(0, 0, 100)).rejects.toThrow('worker script did not load');
    expect(sent).toHaveLength(1);
  });

  it('terminates the worker: pending and later requests fail, and a ready still pending rejects', async () => {
    const { port, sent } = fakePort();
    let terminated = 0;
    const client = new EngineClient({ ...port, terminate: () => void terminated++ });
    const pending = client.renderPage(0, 0, 100);
    client.terminate();
    expect(terminated).toBe(1);
    await expect(pending).rejects.toThrow('the engine was terminated');
    await expect(client.ready).rejects.toThrow('the engine was terminated');
    await expect(client.close(0)).rejects.toThrow('the engine was terminated');
    expect(sent).toHaveLength(1);
    // A second terminate does nothing more.
    client.terminate();
    expect(terminated).toBe(1);
  });

  it('terminating a port that cannot be terminated still stops the client', async () => {
    const { port } = fakePort();
    const client = new EngineClient(port);
    client.terminate();
    await expect(client.open(new Uint8Array([1]))).rejects.toThrow('the engine was terminated');
  });

  it('ignores replies for ids it never sent', () => {
    const { port, reply } = fakePort();
    new EngineClient(port);
    expect(() => reply({ type: 'result', id: 999, value: undefined })).not.toThrow();
  });

  it('sends the password with an open request', () => {
    const { port, sent } = fakePort();
    const client = new EngineClient(port);
    const bytes = new Uint8Array([1]);
    void client.open(bytes, 'user-aes-pass');
    expect(sent[0]!.message.request).toEqual({ kind: 'open', bytes, password: 'user-aes-pass' });
  });

  it('names the document in every render and close request', async () => {
    const { port, sent, reply } = fakePort();
    const client = new EngineClient(port);
    void client.renderPage(4, 2, 96);
    const closed = client.close(4);
    expect(sent.map((s) => s.message.request)).toEqual([
      { kind: 'renderPage', document: 4, pageIndex: 2, dpi: 96 },
      { kind: 'close', document: 4 },
    ]);
    reply({ type: 'result', id: sent[1]!.message.id, value: undefined });
    await expect(closed).resolves.toBeUndefined();
  });

  it('sends how to draw a page only when asked', () => {
    const { port, sent } = fakePort();
    const client = new EngineClient(port);
    void client.renderPage(4, 2, 96);
    void client.renderPage(4, 2, 96, { hideAnnotations: true });
    expect(sent[0]!.message.request).toEqual({ kind: 'renderPage', document: 4, pageIndex: 2, dpi: 96 });
    expect(sent[1]!.message.request).toEqual({
      kind: 'renderPage',
      document: 4,
      pageIndex: 2,
      dpi: 96,
      options: { hideAnnotations: true },
    });
  });

  it('names the document and page in every text request', async () => {
    const { port, sent, reply } = fakePort();
    const client = new EngineClient(port);
    const found = client.search(4, 'beta');
    void client.search(4, 'beta', { matchCase: false });
    void client.selectText(4, 1, { x: 1, y: 2 }, { x: 3, y: 4 });
    void client.selectWord(4, 2, { x: 5, y: 6 });
    expect(sent.map((s) => s.message.request)).toEqual([
      { kind: 'search', document: 4, query: 'beta' },
      { kind: 'search', document: 4, query: 'beta', options: { matchCase: false } },
      { kind: 'selectText', document: 4, pageIndex: 1, anchor: { x: 1, y: 2 }, focus: { x: 3, y: 4 } },
      { kind: 'selectWord', document: 4, pageIndex: 2, point: { x: 5, y: 6 } },
    ]);
    const hits = [{ pageIndex: 0, rects: new Float32Array([1, 2, 3, 4]) }];
    reply({ type: 'result', id: sent[0]!.message.id, value: hits });
    await expect(found).resolves.toBe(hits);
  });

  it('rejects a text read of a restricted document as TextExtractionDenied', async () => {
    const { port, sent, reply } = fakePort();
    const client = new EngineClient(port);
    const found = client.search(4, 'beta');
    reply({ type: 'error', id: sent[0]!.message.id, name: 'TextExtractionDenied', message: 'text extraction is not permitted' });
    await expect(found).rejects.toMatchObject({ name: 'TextExtractionDenied' });
  });

  it('rejects with an EngineError that carries the forwarded name', async () => {
    const { port, sent, reply } = fakePort();
    const client = new EngineClient(port);
    const opened = client.open(new Uint8Array([1]));
    reply({ type: 'error', id: sent[0]!.message.id, name: 'PasswordRequired', message: 'needs a password' });

    const error = await opened.catch((reason: unknown) => reason);
    expect(error).toBeInstanceOf(EngineError);
    expect(error).toMatchObject({ name: 'PasswordRequired', message: 'needs a password' });
  });

  it('asks for the saved bytes of a document, saying whether signatures may be invalidated', async () => {
    const { port, sent, reply } = fakePort();
    const client = new EngineClient(port);
    const saved = client.saveToBytes(4, true);
    expect(sent[0]!.message.request).toEqual({ kind: 'save', document: 4, invalidateSignatures: true });
    const bytes = new Uint8Array([37, 80, 68, 70]);
    reply({ type: 'result', id: sent[0]!.message.id, value: bytes });
    await expect(saved).resolves.toBe(bytes);
  });

  it('asks whether a document holds anything from an encrypted PDF', async () => {
    const { port, sent, reply } = fakePort();
    const client = new EngineClient(port);
    const held = client.holdsEncryptedContent(4);
    expect(sent[0]!.message.request).toEqual({ kind: 'holdsEncryptedContent', document: 4 });
    reply({ type: 'result', id: sent[0]!.message.id, value: true });
    await expect(held).resolves.toBe(true);
  });

  it('sends the compress requests and resolves with their replies', async () => {
    const { port, sent, reply } = fakePort();
    const client = new EngineClient(port);
    const presets = client.compressPresets();
    const refusal = client.compressionRefusal(4);
    const signed = client.compressionInvalidatesSignatures(4);
    const compressed = client.saveCompressedToBytes(4, 'small', true);
    expect(sent.map(({ message }) => message.request)).toEqual([
      { kind: 'compressPresets' },
      { kind: 'compressionRefusal', document: 4 },
      { kind: 'compressionInvalidatesSignatures', document: 4 },
      { kind: 'saveCompressed', document: 4, preset: 'small', invalidateSignatures: true },
    ]);
    const document = {
      bytes: new Uint8Array([37]),
      beforeBytes: 10,
      afterBytes: 1,
      savedBytes: 9,
      reduced: true,
      refusals: [],
    };
    const ids = sent.map(({ message }) => message.id);
    reply({ type: 'result', id: ids[0]!, value: ['lossless', 'balanced', 'small'] });
    reply({ type: 'result', id: ids[1]!, value: null });
    reply({ type: 'result', id: ids[2]!, value: true });
    reply({ type: 'result', id: ids[3]!, value: document });
    await expect(presets).resolves.toEqual(['lossless', 'balanced', 'small']);
    await expect(refusal).resolves.toBeNull();
    await expect(signed).resolves.toBe(true);
    await expect(compressed).resolves.toBe(document);
  });

  it('sends the protect requests and resolves with their replies', async () => {
    const { port, sent, reply } = fakePort();
    const client = new EngineClient(port);
    const refusal = client.protectionRefusal(4);
    const signed = client.protectionInvalidatesSignatures(4);
    const protectedBytes = client.protectToBytes(4, { openPassword: 'open-pw', permissionsPassword: 'perm-pw' }, true);
    expect(sent.map(({ message }) => message.request)).toEqual([
      { kind: 'protectionRefusal', document: 4 },
      { kind: 'protectionInvalidatesSignatures', document: 4 },
      { kind: 'protect', document: 4, openPassword: 'open-pw', permissionsPassword: 'perm-pw', invalidateSignatures: true },
    ]);
    const bytes = new Uint8Array([37, 80, 68, 70]);
    const ids = sent.map(({ message }) => message.id);
    reply({ type: 'result', id: ids[0]!, value: null });
    reply({ type: 'result', id: ids[1]!, value: true });
    reply({ type: 'result', id: ids[2]!, value: bytes });
    await expect(refusal).resolves.toBeNull();
    await expect(signed).resolves.toBe(true);
    await expect(protectedBytes).resolves.toBe(bytes);
  });

  it('sends the remove-password requests and resolves with their replies', async () => {
    const { port, sent, reply } = fakePort();
    const client = new EngineClient(port);
    const needs = client.unprotectionNeedsPermissionsPassword(4);
    const signed = client.unprotectionInvalidatesSignatures(4);
    const unprotected = client.unprotectToBytes(4, 'owner-pw', true);
    expect(sent.map(({ message }) => message.request)).toEqual([
      { kind: 'unprotectionNeedsPermissionsPassword', document: 4 },
      { kind: 'unprotectionInvalidatesSignatures', document: 4 },
      { kind: 'unprotect', document: 4, permissionsPassword: 'owner-pw', invalidateSignatures: true },
    ]);
    const bytes = new Uint8Array([37, 80, 68, 70]);
    const ids = sent.map(({ message }) => message.id);
    reply({ type: 'result', id: ids[0]!, value: true });
    reply({ type: 'result', id: ids[1]!, value: false });
    reply({ type: 'result', id: ids[2]!, value: bytes });
    await expect(needs).resolves.toBe(true);
    await expect(signed).resolves.toBe(false);
    await expect(unprotected).resolves.toBe(bytes);
  });

  it('transfers the certificate bytes and sends the signing requests', async () => {
    const { port, sent, reply } = fakePort();
    const client = new EngineClient(port);
    const pfx = new Uint8Array([0x30, 0x82]);
    const opened = client.openSigningCertificate(pfx, 'pw');
    const refusal = client.signingRefusal(4);
    const placement = { pageIndex: 0, rect: null, lines: [] };
    const signedBytes = client.signToBytes(4, 3, 'k', placement);
    const closed = client.closeSigningCertificate(3);
    expect(sent[0]?.transfer).toEqual([pfx.buffer]);
    expect(sent.map(({ message }) => message.request)).toEqual([
      { kind: 'openSigningCertificate', bytes: pfx, password: 'pw' },
      { kind: 'signingRefusal', document: 4 },
      { kind: 'sign', document: 4, certificate: 3, identityId: 'k', placement },
      { kind: 'closeSigningCertificate', id: 3 },
    ]);
    const certificate = { id: 3, identities: [] };
    const bytes = new Uint8Array([37, 80, 68, 70]);
    const ids = sent.map(({ message }) => message.id);
    reply({ type: 'result', id: ids[0]!, value: certificate });
    reply({ type: 'result', id: ids[1]!, value: null });
    reply({ type: 'result', id: ids[2]!, value: bytes });
    reply({ type: 'result', id: ids[3]!, value: true });
    await expect(opened).resolves.toBe(certificate);
    await expect(refusal).resolves.toBeNull();
    await expect(signedBytes).resolves.toBe(bytes);
    await expect(closed).resolves.toBe(true);
  });

  it('sends the page-content requests and resolves with their replies', async () => {
    const { port, sent, reply } = fakePort();
    const client = new EngineClient(port);
    const refusal = client.contentEditingRefusal(4);
    const authoring = client.formFieldEditingRefusal(4);
    const content = client.readPageContent(4, 1);
    const lines = client.readTextBlocks(4, 1);
    const paragraphs = client.readParagraphBlocks(4, 1);
    const style = client.textRunStyle(4, 1, 7);
    const fonts = client.pageFontFamilies(4, 1);
    const generation = client.contentBaseGeneration(4);
    expect(sent.map(({ message }) => message.request)).toEqual([
      { kind: 'contentEditingRefusal', document: 4 },
      { kind: 'formFieldEditingRefusal', document: 4 },
      { kind: 'readPageContent', document: 4, pageIndex: 1 },
      { kind: 'readTextBlocks', document: 4, pageIndex: 1 },
      { kind: 'readParagraphBlocks', document: 4, pageIndex: 1 },
      { kind: 'textRunStyle', document: 4, pageIndex: 1, runId: 7 },
      { kind: 'pageFontFamilies', document: 4, pageIndex: 1 },
      { kind: 'contentBaseGeneration', document: 4 },
    ]);
    const page = { runs: [], images: [], paths: [] };
    const refused = 'this document does not permit creating or modifying its form fields';
    const values: EngineResults[keyof EngineResults][] = [null, refused, page, [], [], null, { F1: 'Helvetica' }, 2];
    sent.forEach(({ message }, index) => reply({ type: 'result', id: message.id, value: values[index] }));
    await expect(refusal).resolves.toBeNull();
    await expect(authoring).resolves.toBe(refused);
    await expect(content).resolves.toEqual(page);
    await expect(lines).resolves.toEqual([]);
    await expect(paragraphs).resolves.toEqual([]);
    await expect(style).resolves.toBeNull();
    await expect(fonts).resolves.toEqual({ F1: 'Helvetica' });
    await expect(generation).resolves.toBe(2);
  });

  it("sends the text-run editor's reads and resolves with their replies", async () => {
    const { port, sent, reply } = fakePort();
    const client = new EngineClient(port);
    const look = client.textRunLook(4, 1, 7);
    const program = client.textRunFontProgram(4, 1, 7);
    expect(sent.map(({ message }) => message.request)).toEqual([
      { kind: 'textRunLook', document: 4, pageIndex: 1, runId: 7 },
      { kind: 'textRunFontProgram', document: 4, pageIndex: 1, runId: 7 },
    ]);
    const state = { bold: true, italic: false, underline: false, strike: false, canRemoveBold: true, canRemoveItalic: true };
    const bytes = { format: 'trueType' as const, bytes: new Uint8Array([1]) };
    reply({ type: 'result', id: sent[0]!.message.id, value: state });
    reply({ type: 'result', id: sent[1]!.message.id, value: bytes });
    await expect(look).resolves.toEqual(state);
    await expect(program).resolves.toEqual(bytes);
  });

  it('asks which ways a selection can go and resolves with the reply', async () => {
    const { port, sent, reply } = fakePort();
    const members = { runIds: [7], imageIds: [], pathIds: [8] };
    const offer = new EngineClient(port).restackOffer(4, 1, members);
    expect(sent.map(({ message }) => message.request)).toEqual([{ kind: 'restackOffer', document: 4, pageIndex: 1, members }]);
    reply({ type: 'result', id: sent[0]!.message.id, value: null });
    await expect(offer).resolves.toBeNull();
  });

  it('asks whether a selection can be mirrored and turned and resolves with the reply', async () => {
    const { port, sent, reply } = fakePort();
    const members = { runIds: [], imageIds: [7], pathIds: [] };
    const offer = new EngineClient(port).transformOffer(4, 1, members);
    expect(sent.map(({ message }) => message.request)).toEqual([{ kind: 'transformOffer', document: 4, pageIndex: 1, members }]);
    const value = { refusal: null, angle: 30, oblique: true };
    reply({ type: 'result', id: sent[0]!.message.id, value });
    await expect(offer).resolves.toEqual(value);
  });

  it('asks how an image is cropped, and for the page with the whole of it', async () => {
    const { port, sent, reply } = fakePort();
    const client = new EngineClient(port);
    const offer = client.cropOffer(4, 1, 7);
    void client.renderUncropped(4, 1, 7, 96, { hideAnnotations: true });
    expect(sent.map(({ message }) => message.request)).toEqual([
      { kind: 'cropOffer', document: 4, pageIndex: 1, imageId: 7 },
      { kind: 'renderUncropped', document: 4, pageIndex: 1, imageId: 7, dpi: 96, options: { hideAnnotations: true } },
    ]);
    const value = { refusal: null, hidden: { left: 0, top: 0, right: 0, bottom: 0 }, corners: null, least: 0.01 };
    reply({ type: 'result', id: sent[0]!.message.id, value });
    await expect(offer).resolves.toEqual(value);
  });

  it('asks how text looks and resolves with the reply', async () => {
    const { port, sent, reply } = fakePort();
    const offer = new EngineClient(port).textOffer(4, 1, [7, 8]);
    expect(sent.map(({ message }) => message.request)).toEqual([{ kind: 'textOffer', document: 4, pageIndex: 1, runIds: [7, 8] }]);
    const value = { runs: [{ sizePt: 12, letterSpacingPt: 0, color: null, sizeRefusal: null, colorRefusal: 'borrowedColor' as const }], paragraph: null };
    reply({ type: 'result', id: sent[0]!.message.id, value });
    await expect(offer).resolves.toEqual(value);
  });

  it('copies the format of a text and resolves with the reply', async () => {
    const { port, sent, reply } = fakePort();
    const copied = new EngineClient(port).copyTextFormat(4, 1, [7, 8]);
    expect(sent.map(({ message }) => message.request)).toEqual([{ kind: 'copyTextFormat', document: 4, pageIndex: 1, runIds: [7, 8] }]);
    const value = { sizePt: 12, bold: true };
    reply({ type: 'result', id: sent[0]!.message.id, value });
    await expect(copied).resolves.toEqual(value);
  });

  it('rejects with the reason the core gave for text that cannot be changed, when there is one', async () => {
    const { port, sent, reply } = fakePort();
    const client = new EngineClient(port);
    const refused = client.undo(4).catch((error: unknown) => error);
    reply({ type: 'error', id: sent[0]!.message.id, name: 'UnsupportedOperation', message: 'in the way', reason: 'inTheWay' });
    expect(await refused).toBeInstanceOf(EngineError);
    expect(textStyleRefusal(await refused)).toBe('inTheWay');
    expect(textStyleRefusal(new EngineError('UnsupportedOperation', 'too wide', 'letterSpacingOutOfRange'))).toBe('letterSpacingOutOfRange');
    const other = client.undo(4).catch((error: unknown) => error);
    reply({ type: 'error', id: sent[1]!.message.id, name: 'UnsupportedOperation', message: 'save first' });
    expect(textStyleRefusal(await other)).toBeNull();
  });

  it('copies a selection, a plain copy unless it is for a cut', async () => {
    const { port, sent, reply } = fakePort();
    const client = new EngineClient(port);
    const members = { runIds: [1], imageIds: [2], pathIds: [] };
    const copied = client.copyContentSelection(4, 1, members);
    const cut = client.copyContentSelection(4, 1, members, true);
    expect(sent.map(({ message }) => message.request)).toEqual([
      { kind: 'copyContentSelection', document: 4, pageIndex: 1, members, forCut: false },
      { kind: 'copyContentSelection', document: 4, pageIndex: 1, members, forCut: true },
    ]);
    const clip = { pdf: new Uint8Array([1]), bbox: [0, 0, 1, 1] as const, rect: { left: 0, top: 0, width: 1, height: 1 }, fromEncrypted: false };
    reply({ type: 'result', id: sent[0]!.message.id, value: clip });
    reply({ type: 'error', id: sent[1]!.message.id, name: 'EditNotPermitted', message: 'cutting content is not permitted' });
    await expect(copied).resolves.toEqual(clip);
    await expect(cut).rejects.toMatchObject({ name: 'EditNotPermitted' });
  });

  it('asks whether an image can be replaced, and rejects with its refusal', async () => {
    const { port, sent, reply } = fakePort();
    const client = new EngineClient(port);
    const allowed = client.checkImageReplacement(4, 1, 7);
    const refused = client.checkImageReplacement(4, 1, 8);
    expect(sent.map(({ message }) => message.request)).toEqual([
      { kind: 'checkImageReplacement', document: 4, pageIndex: 1, imageId: 7 },
      { kind: 'checkImageReplacement', document: 4, pageIndex: 1, imageId: 8 },
    ]);
    reply({ type: 'result', id: sent[0]!.message.id, value: undefined });
    reply({ type: 'error', id: sent[1]!.message.id, name: 'EditNotPermitted', message: 'image replacement is not permitted' });
    await expect(allowed).resolves.toBeUndefined();
    await expect(refused).rejects.toMatchObject({ name: 'EditNotPermitted' });
  });

  it('sends the watermark requests and resolves with their replies', async () => {
    const { port, sent, reply } = fakePort();
    const client = new EngineClient(port);
    const defaults = client.watermarkDefaults();
    const refusal = client.watermarkRefusal(4);
    expect(sent.map(({ message }) => message.request)).toEqual([
      { kind: 'watermarkDefaults' },
      { kind: 'watermarkRefusal', document: 4 },
    ]);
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
    const ids = sent.map(({ message }) => message.id);
    reply({ type: 'result', id: ids[0]!, value: look });
    reply({ type: 'result', id: ids[1]!, value: null });
    await expect(defaults).resolves.toEqual(look);
    await expect(refusal).resolves.toBeNull();
  });

  it('sends the signature requests with the trust list and resolves with their replies', async () => {
    const { port, sent, reply } = fakePort();
    const client = new EngineClient(port);
    const trusted = [new Uint8Array([0x30, 1])];
    const read = client.readSignatures(4, trusted);
    const described = client.describeCertificate(new Uint8Array([0x30, 2]));
    expect(sent.map(({ message }) => message.request)).toEqual([
      { kind: 'readSignatures', document: 4, trusted },
      { kind: 'describeCertificate', der: new Uint8Array([0x30, 2]) },
    ]);
    const signatures = { signatures: [], pendingEdits: false };
    const ids = sent.map(({ message }) => message.id);
    reply({ type: 'result', id: ids[0]!, value: signatures });
    reply({ type: 'result', id: ids[1]!, value: null });
    await expect(read).resolves.toEqual(signatures);
    await expect(described).resolves.toBeNull();
  });

  it('sends the document-properties requests and resolves with their replies', async () => {
    const { port, sent, reply } = fakePort();
    const client = new EngineClient(port);
    const read = client.documentProperties(4);
    const refusal = client.metadataRefusal(4);
    expect(sent.map(({ message }) => message.request)).toEqual([
      { kind: 'documentProperties', document: 4 },
      { kind: 'metadataRefusal', document: 4 },
    ]);
    const properties = { title: 'Report', author: null, subject: null, keywords: null, creator: null, producer: null };
    const ids = sent.map(({ message }) => message.id);
    reply({ type: 'result', id: ids[0]!, value: properties });
    reply({ type: 'result', id: ids[1]!, value: 'no' });
    await expect(read).resolves.toEqual(properties);
    await expect(refusal).resolves.toBe('no');
  });

  it('transfers the images of an images-to-PDF request and resolves with its outcome', async () => {
    const { port, sent, reply } = fakePort();
    const client = new EngineClient(port);
    const first = new Uint8Array([0x89, 0x50]);
    const second = new Uint8Array([0xff, 0xd8]);
    const made = client.imagesToPdf([first, second], { pageSize: 'a4', margin: 'small' });
    expect(sent[0]!.message.request).toEqual({ kind: 'imagesToPdf', images: [first, second], pageSize: 'a4', margin: 'small' });
    expect(sent[0]!.transfer).toEqual([first.buffer, second.buffer]);
    const outcome = { kind: 'created', bytes: new Uint8Array([37, 80, 68, 70]) } as const;
    reply({ type: 'result', id: sent[0]!.message.id, value: outcome });
    await expect(made).resolves.toBe(outcome);
  });

  it('sends the extract and split requests and resolves with their replies', async () => {
    const { port, sent, reply } = fakePort();
    const client = new EngineClient(port);
    const refusal = client.extractionRefusal(4);
    const signed = client.extractSourceIsSigned(4);
    const extracted = client.extractPages(4, [1, 2]);
    const plan = client.planSplit('2,4', 5, 'report.pdf');
    expect(sent.map(({ message }) => message.request)).toEqual([
      { kind: 'extractionRefusal', document: 4 },
      { kind: 'extractSourceIsSigned', document: 4 },
      { kind: 'extract', document: 4, pages: [1, 2] },
      { kind: 'planSplit', cuts: '2,4', totalPages: 5, documentName: 'report.pdf' },
    ]);
    const bytes = new Uint8Array([37, 80, 68, 70]);
    const parts = [{ first: 0, last: 1, fileName: 'report-part1.pdf' }];
    const ids = sent.map(({ message }) => message.id);
    reply({ type: 'result', id: ids[0]!, value: null });
    reply({ type: 'result', id: ids[1]!, value: false });
    reply({ type: 'result', id: ids[2]!, value: bytes });
    reply({ type: 'result', id: ids[3]!, value: parts });
    await expect(refusal).resolves.toBeNull();
    await expect(signed).resolves.toBe(false);
    await expect(extracted).resolves.toBe(bytes);
    await expect(plan).resolves.toBe(parts);
  });

  it('sends the flatten requests and resolves with their replies', async () => {
    const { port, sent, reply } = fakePort();
    const client = new EngineClient(port);
    const refusal = client.flattenRefusal(4);
    const flattened = client.flattenToBytes(4);
    expect(sent.map(({ message }) => message.request)).toEqual([
      { kind: 'flattenRefusal', document: 4 },
      { kind: 'flatten', document: 4 },
    ]);
    const copy = { bytes: new Uint8Array([37, 80, 68, 70]), flattened: 2, keptWithoutAppearance: 0, keptHidden: 0, signed: false };
    reply({ type: 'result', id: sent[0]!.message.id, value: 'not permitted' });
    reply({ type: 'result', id: sent[1]!.message.id, value: copy });
    await expect(refusal).resolves.toBe('not permitted');
    await expect(flattened).resolves.toBe(copy);
  });

  it('sends the image-export requests and resolves with their replies', async () => {
    const { port, sent, reply } = fakePort();
    const client = new EngineClient(port);
    const requests = [
      client.imageExportFormats(),
      client.parsePageSelection('1-2', 3),
      client.pageImageFileNames('r.pdf', [0, 1], 3, 'png'),
      client.firstPageTooLargeToExport(4, [0, 1], 150),
      client.openImageExport(4),
      client.exportPageImage(7, 1, 150, 'jpeg'),
      client.closeImageExport(7),
      client.openPrintSnapshot(4),
    ];
    expect(sent.map(({ message }) => message.request)).toEqual([
      { kind: 'imageExportFormats' },
      { kind: 'parsePageSelection', input: '1-2', totalPages: 3 },
      { kind: 'pageImageFileNames', documentName: 'r.pdf', pages: [0, 1], totalPages: 3, format: 'png' },
      { kind: 'firstPageTooLargeToExport', document: 4, pages: [0, 1], dpi: 150 },
      { kind: 'openImageExport', document: 4 },
      { kind: 'exportPageImage', export: 7, pageIndex: 1, dpi: 150, format: 'jpeg' },
      { kind: 'closeImageExport', export: 7 },
      { kind: 'openPrintSnapshot', document: 4 },
    ]);
    const image = new Uint8Array([0xff, 0xd8]);
    const values: EngineResults[keyof EngineResults][] = [['png', 'jpeg'], [0, 1], ['r-1.png', 'r-2.png'], null, { handle: 7, pageCount: 3 }, image, true, { handle: 8, pageCount: 3 }];
    sent.forEach(({ message }, i) => reply({ type: 'result', id: message.id, value: values[i] }));
    for (const [i, request] of requests.entries()) await expect(request).resolves.toEqual(values[i]);
  });

  it('rejects a save that would break a signature with that name', async () => {
    const { port, sent, reply } = fakePort();
    const client = new EngineClient(port);
    const saved = client.saveToBytes(4, false);
    reply({ type: 'error', id: sent[0]!.message.id, name: 'SignaturesWouldBeInvalidated', message: 'signed' });
    await expect(saved).rejects.toMatchObject({ name: 'SignaturesWouldBeInvalidated' });
  });

  it('names the document in every edit request and resolves with the edited document', async () => {
    const { port, sent, reply } = fakePort();
    const client = new EngineClient(port);
    const edited = client.applyEdit(4, { kind: 'rotate', from: 1, count: 2, degrees: 90 });
    void client.undo(4);
    void client.redo(4);
    expect(sent.map((s) => s.message.request)).toEqual([
      { kind: 'applyEdit', document: 4, edit: { kind: 'rotate', from: 1, count: 2, degrees: 90 } },
      { kind: 'undo', document: 4 },
      { kind: 'redo', document: 4 },
    ]);
    const info = {
      pageCount: 0,
      pages: [],
      pageIds: [],
      textExtractionAllowed: true,
      documentAssemblyAllowed: true,
      blocks: [],
      importRefusal: null,
      annotationEditingAllowed: true,
      formFillAllowed: true,
      printAllowed: true,
    };
    const value = { info, canUndo: true, canRedo: false, annotations: [], addedAnnotationId: null, formFields: [] };
    reply({ type: 'result', id: sent[0]!.message.id, value });
    await expect(edited).resolves.toBe(value);
  });

  it('transfers an import source, and names the document and sources it imports', async () => {
    const { port, sent, reply } = fakePort();
    const client = new EngineClient(port);
    const bytes = new Uint8Array([1, 2]);
    const prepared = client.prepareImport(bytes, 'pw');
    void client.discardImport(3);
    void client.importPrepared(4, [1, 2], 0);
    expect(sent.map((s) => s.message.request)).toEqual([
      { kind: 'prepareImport', bytes, password: 'pw' },
      { kind: 'discardImport', id: 3 },
      { kind: 'importPrepared', document: 4, ids: [1, 2], index: 0 },
    ]);
    expect(sent[0]!.transfer).toEqual([bytes.buffer]);
    reply({ type: 'error', id: sent[0]!.message.id, name: 'WrongPassword', message: 'wrong' });
    await expect(prepared).rejects.toMatchObject({ name: 'WrongPassword' });
  });

  it('names the document and the run of pages it duplicates', () => {
    const { port, sent } = fakePort();
    void new EngineClient(port).duplicatePages(4, 1, 2);
    expect(sent.map((s) => s.message.request)).toEqual([{ kind: 'duplicatePages', document: 4, from: 1, count: 2 }]);
  });

  it('sends an annotation edit and its stamp image as they are, copied rather than transferred', () => {
    const { port, sent } = fakePort();
    const client = new EngineClient(port);
    const image = new Uint8Array([1, 2, 3]);
    const edit = {
      kind: 'addStamp',
      page: 0,
      rect: { left: 1, top: 2, width: 3, height: 4 },
      image,
    } as const;
    void client.applyEdit(2, edit);
    void client.stampPlacement(2, 0, image, { x: 5, y: 6 });
    expect(sent.map((s) => s.message.request)).toEqual([
      { kind: 'applyEdit', document: 2, edit },
      { kind: 'stampPlacement', document: 2, pageIndex: 0, image, anchor: { x: 5, y: 6 } },
    ]);
    expect(sent.map((s) => s.transfer)).toEqual([[], []]);
    expect(image.byteLength).toBe(3);
  });

  it('asks for the form fields and sends a fill as it is', async () => {
    const { port, sent, reply } = fakePort();
    const client = new EngineClient(port);
    const listed = client.formFields(3);
    const edit = { kind: 'setFieldValue', fieldId: 0, value: { kind: 'text', text: 'José' } } as const;
    void client.applyEdit(3, edit);
    expect(sent.map((s) => s.message.request)).toEqual([
      { kind: 'formFields', document: 3 },
      { kind: 'applyEdit', document: 3, edit },
    ]);
    reply({ type: 'result', id: sent[0]!.message.id, value: [] });
    await expect(listed).resolves.toEqual([]);
  });

  it('asks for the annotations, the comments and a free-text layout', async () => {
    const { port, sent, reply } = fakePort();
    const client = new EngineClient(port);
    const listed = client.annotations(7);
    void client.comments(7);
    void client.commentThreads(7);
    const layout = client.freeTextLayout('Hello', 120, 30, { font: 'courier', sizePt: 20 });
    expect(sent.map((s) => s.message.request)).toEqual([
      { kind: 'annotations', document: 7 },
      { kind: 'comments', document: 7 },
      { kind: 'commentThreads', document: 7 },
      { kind: 'freeTextLayout', contents: 'Hello', widthPt: 120, heightPt: 30, style: { font: 'courier', sizePt: 20 } },
    ]);
    reply({ type: 'error', id: sent[3]!.message.id, name: 'EncodingGap', message: "'日' cannot be shown" });
    reply({ type: 'result', id: sent[0]!.message.id, value: [] });
    await expect(listed).resolves.toEqual([]);
    await expect(layout).rejects.toMatchObject({ name: 'EncodingGap' });
  });
});
