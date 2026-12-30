// @vitest-environment node
//
// The init alias against the REAL pinned pdfium and the real core module,
// run under Node (Emscripten's glue supports it). Needs `npm run build:wasm`
// first; CI runs it before Vitest.

import { readFileSync } from 'node:fs';
import { createRequire } from 'node:module';
import { dirname, resolve } from 'node:path';
import { fileURLToPath } from 'node:url';
import { beforeAll, describe, expect, it } from 'vitest';
import { documentEngine } from './documentEngine.js';
import { coreEdits, coreFunctions } from './engine.js';
import { pageArguments } from './pageText.js';
import { instantiatePdfium, type PdfiumModule } from './pdfium.js';
import { FORM_FIELD_NOT_FOUND, TEXT_BOX_TOO_NARROW } from '../core/errors.js';
import type { ContentMembers, FormField, TransformChange } from '../core/types.js';
import * as core from '../generated/engine/pdf_wasm.js';

const here = dirname(fileURLToPath(import.meta.url));
const generated = resolve(here, '../generated');
const fixture = resolve(here, '../../../../tests/fixtures/forms/reportlab_acroform.pdf');

describe('real pdfium chromium/7763 + core/pdf-wasm', () => {
  let pdfium: PdfiumModule;
  let coreExports: unknown;
  const glueSource = readFileSync(resolve(generated, 'pdfium/pdfium.js'), 'utf8');

  beforeAll(async () => {
    // Under Node, Emscripten's glue reads the .wasm with require('fs').
    const scope = globalThis as Record<string, unknown>;
    scope.require = createRequire(import.meta.url);
    scope.__dirname = resolve(generated, 'pdfium');
    pdfium = await instantiatePdfium(glueSource, resolve(generated, 'pdfium/pdfium.wasm'));
    coreExports = core.initSync({ module: readFileSync(resolve(generated, 'engine/pdf_wasm_bg.wasm')) });
  });

  it('exports only _FPDF_InitLibrary, none of the names pdfium-render looks up', () => {
    // pdfium-render 0.9.5 calls `PDF_InitLibrary` when `FPDF_InitLibrary`
    // exists, else `PDFium_Init`. If this build ever starts exporting one of
    // those, the alias in pdfium.ts is obsolete (or shadowing something).
    expect(typeof pdfium._FPDF_InitLibrary).toBe('function');
    expect(pdfium.FPDF_InitLibrary).toBeUndefined();
    expect(pdfium._PDF_InitLibrary).toBeUndefined();
    expect(glueSource).not.toMatch(/\b_?(PDFium_Init|PDF_InitLibrary)\b/);
    // instantiatePdfium applied the alias.
    expect(pdfium._PDFium_Init).toBe(pdfium._FPDF_InitLibrary);
  });

  it('opens a repo fixture and renders non-blank pixels through the alias', () => {
    expect(core.initialize_pdfium_render(pdfium, coreExports, false)).toBe(true);
    const engine = new core.Engine();
    const doc = engine.open(readFileSync(fixture));
    expect(engine.pageCount(doc)).toBe(1);
    // US Letter at 72 dpi: one pixel per point.
    const page = engine.renderPage(doc, 0, 72, false);
    const rgba = page.takeRgba();
    expect(rgba.length).toBe(page.width * page.height * 4);
    expect([page.width, page.height]).toEqual([612, 792]);
    let inked = 0;
    for (let i = 0; i < rgba.length; i += 4) {
      if (rgba[i]! < 128 && rgba[i + 1]! < 128 && rgba[i + 2]! < 128) inked++;
    }
    expect(inked).toBeGreaterThan(100);
    page.free();
    expect(engine.close(doc)).toBe(true);
    engine.free();
  });

  it('renders by handle and refuses a closed document, as documentEngine relies on', async () => {
    expect(core.initialize_pdfium_render(pdfium, coreExports, false)).toBe(true);
    const engine = documentEngine(new core.Engine(), coreFunctions, coreEdits);
    const a = await engine.open(readFileSync(fixture));
    const b = await engine.open(readFileSync(fixture));
    expect(a.handle).not.toBe(b.handle);
    await engine.close(b.handle);
    expect((await engine.renderPage(a.handle, 0, 72)).width).toBe(612);
    await expect(engine.renderPage(b.handle, 0, 72)).rejects.toMatchObject({ name: 'DocumentNotFound' });
  });

  it("searches and selects through the core's placement, on the page as drawn", async () => {
    expect(core.initialize_pdfium_render(pdfium, coreExports, false)).toBe(true);
    const engine = documentEngine(new core.Engine(), coreFunctions, coreEdits);
    const { handle, info } = await engine.open(readFileSync(fixture));
    expect(info.textExtractionAllowed).toBe(true);

    // The title line, "Vitela AcroForm interop fixture", is drawn at x 72 pt
    // on a 792 pt tall page, about 40 pt from its top.
    const [hit, ...rest] = await engine.search(handle, 'AcroForm');
    expect(rest).toEqual([]);
    expect(hit!.pageIndex).toBe(0);
    const [left, top, width, height] = hit!.rects;
    expect(hit!.rects).toHaveLength(4);
    expect(left).toBeGreaterThan(72);
    expect(top).toBeGreaterThan(30);
    expect(top).toBeLessThan(60);
    expect(width).toBeGreaterThan(height!);
    expect(await engine.search(handle, 'acroform')).toEqual([]);
    expect(await engine.search(handle, 'acroform', { matchCase: false })).toEqual([hit]);

    // The middle of that match is on the word, and dragging across it reads it.
    const middle = { x: left! + width! / 2, y: top! + height! / 2 };
    expect((await engine.selectWord(handle, 0, middle)).text).toBe('AcroForm');
    const across = await engine.selectText(handle, 0, { x: left! - 1, y: middle.y }, { x: left! + width!, y: middle.y });
    expect(across.text).toBe('AcroForm');
    await engine.close(handle);
  });

  it('places what is on a page that does not start at 0,0 where it is drawn', async () => {
    expect(core.initialize_pdfium_render(pdfium, coreExports, false)).toBe(true);
    const engine = documentEngine(new core.Engine(), coreFunctions, coreEdits);
    // The same page with its box moved and the same size: `[-9 8 603 800 ]`
    // written over `[ 0 0 612 792 ]`, byte for byte, so no offset changes.
    const bytes = readFileSync(fixture);
    const at = bytes.indexOf('/MediaBox [ 0 0 612 792 ]');
    expect(at).toBeGreaterThan(0);
    const { handle: whole } = await engine.open(readFileSync(fixture));
    const [upright] = await engine.search(whole, 'AcroForm');
    bytes.write('/MediaBox [-9 8 603 800 ]', at, 'latin1');
    const { handle, info } = await engine.open(bytes);
    expect(info.pages[0]).toMatchObject({ widthPt: 612, heightPt: 792, originXPt: -9, originYPt: 8 });

    // The box is 9 to the left and 8 up, so what is on the page is drawn 9
    // further right and 8 lower.
    const [hit] = await engine.search(handle, 'AcroForm');
    expect(hit!.rects[0]! - upright!.rects[0]!).toBeCloseTo(9, 2);
    expect(hit!.rects[1]! - upright!.rects[1]!).toBeCloseTo(8, 2);
    const middle = { x: hit!.rects[0]! + hit!.rects[2]! / 2, y: hit!.rects[1]! + hit!.rects[3]! / 2 };
    expect((await engine.selectWord(handle, 0, middle)).text).toBe('AcroForm');
    await engine.close(whole);
    await engine.close(handle);
  });

  it("answers the core's encrypted-content rule: a plain file holds none, a password-protected one does", async () => {
    expect(core.initialize_pdfium_render(pdfium, coreExports, false)).toBe(true);
    const engine = documentEngine(new core.Engine(), coreFunctions, coreEdits);
    const plain = await engine.open(readFileSync(fixture));
    expect(await engine.holdsEncryptedContent(plain.handle)).toBe(false);
    const locked = await engine.open(
      readFileSync(resolve(here, '../../../../tests/fixtures/encrypted/aes_128_user_and_owner.pdf')),
      'user-aes-pass',
    );
    expect(await engine.holdsEncryptedContent(locked.handle)).toBe(true);
  });

  it('edits pages through the real EditCommand and renders the edit at once', async () => {
    expect(core.initialize_pdfium_render(pdfium, coreExports, false)).toBe(true);
    const engine = documentEngine(new core.Engine(), coreFunctions, coreEdits);
    const { handle, info } = await engine.open(readFileSync(fixture));
    expect(info.documentAssemblyAllowed).toBe(true);
    expect(info.printAllowed).toBe(true);
    expect(info.pageIds).toHaveLength(1);

    const turned = await engine.applyEdit(handle, { kind: 'rotate', from: 0, count: 1, degrees: 90 });
    expect(turned).toMatchObject({ canUndo: true, canRedo: false });
    expect(turned.info.pages[0]).toMatchObject({ widthPt: 792, heightPt: 612, rotationDegrees: 90 });
    expect(turned.info.pageIds).toEqual(info.pageIds);
    // No separate refresh: the next render already shows the turn.
    const page = await engine.renderPage(handle, 0, 72);
    expect([page.width, page.height]).toEqual([792, 612]);

    const undone = await engine.undo(handle);
    expect(undone).toMatchObject({ canUndo: false, canRedo: true });
    expect((await engine.renderPage(handle, 0, 72)).width).toBe(612);
    await expect(engine.applyEdit(handle, { kind: 'remove', from: 3, count: 1 })).rejects.toMatchObject({
      name: 'PageIndexOutOfBounds',
    });
    await engine.close(handle);
  });

  it('inserts a blank A4 page through the real core: its own id and block, drawn empty, saved', async () => {
    expect(core.initialize_pdfium_render(pdfium, coreExports, false)).toBe(true);
    const engine = documentEngine(new core.Engine(), coreFunctions, coreEdits);
    const { handle, info } = await engine.open(readFileSync(fixture));

    const inserted = await engine.applyEdit(handle, { kind: 'insertBlank', at: 1, orientation: 'portrait' });
    expect(inserted.info.pageCount).toBe(2);
    expect(inserted.info.pageIds[0]).toBe(info.pageIds[0]);
    expect(info.pageIds).not.toContain(inserted.info.pageIds[1]);
    expect(inserted.info.pages[1]).toMatchObject({ widthPt: 595, heightPt: 842, rotationDegrees: 0 });
    expect(inserted.info.blocks.map((block) => block.source.kind)).toEqual(['base', 'blank']);
    const page = await engine.renderPage(handle, 1, 72);
    expect([page.width, page.height]).toEqual([595, 842]);
    expect(page.rgba.every((channel) => channel === 255)).toBe(true);

    const saved = await engine.saveToBytes(handle, false);
    const reopened = await engine.open(saved);
    expect(reopened.info.pages.map((size) => [size.widthPt, size.heightPt])).toEqual([
      [612, 792],
      [595, 842],
    ]);
    await expect(engine.applyEdit(handle, { kind: 'insertBlank', at: 3, orientation: 'landscape' })).rejects.toMatchObject({
      name: 'PageIndexOutOfBounds',
    });
    await engine.close(reopened.handle);
    await engine.close(handle);
  });

  it("changes the document's properties through the real core: read back, undone, redone and saved", async () => {
    expect(core.initialize_pdfium_render(pdfium, coreExports, false)).toBe(true);
    const engine = documentEngine(new core.Engine(), coreFunctions, coreEdits);
    const { handle } = await engine.open(readFileSync(fixture));
    const before = await engine.documentProperties(handle);
    expect(await engine.metadataRefusal(handle)).toBeNull();

    const properties = { ...before, title: 'Quarterly report', author: 'Ana Peña', keywords: '' };
    const edited = await engine.applyEdit(handle, { kind: 'setDocumentProperties', properties });
    expect(edited.canUndo).toBe(true);
    // The empty key is an absent one.
    expect(await engine.documentProperties(handle)).toEqual({ ...properties, keywords: null });
    await engine.undo(handle);
    expect(await engine.documentProperties(handle)).toEqual(before);
    await engine.redo(handle);

    const reopened = await engine.open(await engine.saveToBytes(handle, false));
    expect(await engine.documentProperties(reopened.handle)).toMatchObject({ title: 'Quarterly report', author: 'Ana Peña', keywords: null });
    await engine.close(reopened.handle);
    await engine.close(handle);
  });

  it('stamps a text watermark through the real core: undone, redone, saved with the text on every page', async () => {
    expect(core.initialize_pdfium_render(pdfium, coreExports, false)).toBe(true);
    const engine = documentEngine(new core.Engine(), coreFunctions, coreEdits);
    const { handle, info } = await engine.open(readFileSync(resolve(here, '../../../../tests/fixtures/compress/vector_only.pdf')));
    expect(await engine.watermarkRefusal(handle)).toBeNull();
    const look = await engine.watermarkDefaults();
    expect(look).toMatchObject({ fontSize: 60, textRotationDegrees: 45, textBehind: false, pictureBehind: true });
    const pages = Array.from({ length: info.pageCount }, (_, index) => index);
    const before = (await engine.renderPage(handle, 0, 36)).rgba;

    const edited = await engine.applyEdit(handle, {
      kind: 'addWatermark',
      pages,
      mark: { kind: 'text', text: 'VITELADRAFT', fontSize: look.fontSize },
      opacity: look.textOpacity,
      rotationDegrees: look.textRotationDegrees,
      behind: look.textBehind,
    });
    expect(edited.canUndo).toBe(true);
    expect(edited.paintRevision).toBeGreaterThan(0);
    // The preview was refreshed inside the request: the stamp is in the pixels.
    expect((await engine.renderPage(handle, 0, 36)).rgba).not.toEqual(before);
    expect((await engine.search(handle, 'VITELADRAFT')).length).toBe(info.pageCount);
    expect((await engine.undo(handle)).paintRevision).toBe(0);
    expect(await engine.search(handle, 'VITELADRAFT')).toEqual([]);
    await engine.redo(handle);

    const reopened = await engine.open(await engine.saveToBytes(handle, false));
    expect((await engine.search(reopened.handle, 'VITELADRAFT')).length).toBe(info.pageCount);
    await expect(
      engine.applyEdit(handle, {
        kind: 'addWatermark',
        pages: [0],
        mark: { kind: 'text', text: '日本', fontSize: 60 },
        opacity: 0.3,
        rotationDegrees: 45,
        behind: false,
      }),
    ).rejects.toMatchObject({ name: 'EncodingGap' });
    await engine.close(reopened.handle);
    await engine.close(handle);

    // A page whose content stream the core cannot rewrite (a chain of
    // filters) fails the preview refresh: the stamp is taken back out, not
    // left queued for a save that would fail the same way.
    const form = await engine.open(readFileSync(fixture));
    await expect(
      engine.applyEdit(form.handle, {
        kind: 'addWatermark',
        pages: [0],
        mark: { kind: 'text', text: 'DRAFT', fontSize: 60 },
        opacity: 0.3,
        rotationDegrees: 45,
        behind: false,
      }),
    ).rejects.toMatchObject({ name: 'SaveFailed' });
    expect(await engine.undo(form.handle)).toMatchObject({ canUndo: false });
    await engine.close(form.handle);
  });

  it('imports a PDF through the real core as one step, with its own block', async () => {
    expect(core.initialize_pdfium_render(pdfium, coreExports, false)).toBe(true);
    const engine = documentEngine(new core.Engine(), coreFunctions, coreEdits);
    const { handle, info } = await engine.open(readFileSync(fixture));
    expect(info.importRefusal).toBeNull();
    expect(info.blocks).toEqual([{ source: { kind: 'base' }, part: null, start: 0, count: 1 }]);

    const source = await engine.prepareImport(readFileSync(fixture));
    expect(source.pageCount).toBe(1);
    const imported = await engine.importPrepared(handle, [source.id], 0);
    expect(imported.sourceIds).toHaveLength(1);
    expect(imported.info.pageCount).toBe(2);
    expect(imported.info.blocks).toEqual([
      { source: { kind: 'imported', id: imported.sourceIds[0] }, part: null, start: 0, count: 1 },
      { source: { kind: 'base' }, part: null, start: 1, count: 1 },
    ]);
    // Refreshed inside the import: the imported page renders at once.
    expect((await engine.renderPage(handle, 0, 72)).width).toBe(612);

    const undone = await engine.undo(handle);
    expect(undone.info.pageCount).toBe(1);
    await expect(engine.importPrepared(handle, [source.id], 0)).rejects.toMatchObject({
      name: 'UnsupportedOperation',
    });
    await engine.close(handle);
  });

  it('duplicates a page with its unsaved highlight through the real core, drawn at once', async () => {
    expect(core.initialize_pdfium_render(pdfium, coreExports, false)).toBe(true);
    const engine = documentEngine(new core.Engine(), coreFunctions, coreEdits);
    const { handle } = await engine.open(readFileSync(fixture));
    const band = { left: 72, top: 30, width: 200, height: 20 };
    const yellow = { r: 255, g: 255, b: 0 };
    await engine.applyEdit(handle, { kind: 'addMarkup', page: 0, markup: 'highlight', rect: band, color: yellow });

    const duplicated = await engine.duplicatePages(handle, 0, 1);
    expect(duplicated.info.pageCount).toBe(2);
    expect(duplicated.info.blocks[1]!.source).toMatchObject({ kind: 'imported', copyOf: { kind: 'base' } });
    // The session draws the original's highlight; the copy's is on its page.
    expect(duplicated.annotations).toHaveLength(1);
    expect(yellowPixels(await engine.renderPage(handle, 0, 72), band)).toBe(0);
    expect(yellowPixels(await engine.renderPage(handle, 1, 72), band)).toBeGreaterThan(0);
    expect(highlights(await engine.saveToBytes(handle, false))).toBe(2);

    expect((await engine.undo(handle)).info.pageCount).toBe(1);
    await engine.close(handle);
  });

  it('highlights through the real core: no refresh, saved as /Highlight, painted on reopen, taken out by undo', async () => {
    expect(core.initialize_pdfium_render(pdfium, coreExports, false)).toBe(true);
    const engine = documentEngine(new core.Engine(), coreFunctions, coreEdits);
    const { handle, info } = await engine.open(readFileSync(fixture));
    expect(info.annotationEditingAllowed).toBe(true);
    const before = await engine.saveToBytes(handle, false);
    expect(highlights(before)).toBe(0);

    // A band across the title line, on the page as drawn (top-left origin).
    const band = { left: 72, top: 30, width: 200, height: 20 };
    const yellow = { r: 255, g: 255, b: 0 };
    const added = await engine.applyEdit(handle, { kind: 'addMarkup', page: 0, markup: 'highlight', rect: band, color: yellow });
    expect(added).toMatchObject({ canUndo: true, addedAnnotationId: 0 });
    expect(added.annotations).toHaveLength(1);
    const [highlight] = added.annotations;
    expect(highlight).toMatchObject({ kind: 'highlight', id: 0, pageIndex: 0, color: yellow });
    expectBox(highlight!.kind === 'highlight' ? highlight!.rect : null, band);
    // The session draws it: the preview leaves it out, so the page still renders unmarked.
    expect(yellowPixels(await engine.renderPage(handle, 0, 72), band)).toBe(0);

    const saved = await engine.saveToBytes(handle, false);
    expect(highlights(saved)).toBe(1);
    const reopened = await engine.open(saved);
    // Reopened, it is the file's own: pdfium paints it, and no session holds it.
    expect(yellowPixels(await engine.renderPage(reopened.handle, 0, 72), band)).toBeGreaterThan(100);
    expect(await engine.annotations(reopened.handle)).toEqual([]);
    // Left out for a reading view, form fields still drawn; only that picture changes.
    const unmarked = await engine.renderPage(reopened.handle, 0, 72, { hideAnnotations: true });
    expect(unmarked.rgba).toEqual((await engine.renderPage(handle, 0, 72)).rgba);
    expect(yellowPixels(await engine.renderPage(reopened.handle, 0, 72), band)).toBeGreaterThan(100);
    expect(highlights(await engine.saveToBytes(reopened.handle, false))).toBe(1);
    await engine.close(reopened.handle);

    const undone = await engine.undo(handle);
    expect(undone).toMatchObject({ canUndo: false, canRedo: true, annotations: [] });
    expect(highlights(await engine.saveToBytes(handle, false))).toBe(0);
    await engine.close(handle);
  });

  it('paints a saved ink stroke no further than its width past its points, as the viewer draws it', async () => {
    expect(core.initialize_pdfium_render(pdfium, coreExports, false)).toBe(true);
    const engine = documentEngine(new core.Engine(), coreFunctions, coreEdits);
    const { handle } = await engine.open(readFileSync(fixture));
    await engine.applyEdit(handle, { kind: 'insertBlank', at: 0, orientation: 'portrait' });
    // Corners this sharp would reach 30 pt past the points, uncut.
    const points = [100, 110, 120, 130, 140].map((x, index) => ({ x, y: index % 2 ? 150 : 200 }));
    const stroke = { widthPt: 12 };
    await engine.applyEdit(handle, { kind: 'addInk', page: 0, points, color: { r: 0, g: 0, b: 0 }, stroke });
    const reopened = await engine.open(await engine.saveToBytes(handle, false));
    const page = await engine.renderPage(reopened.handle, 0, 72);
    const around = (top: number, height: number) => inkIn(page, { left: 60, top, width: 120, height });
    expect([around(100, 38), around(212, 38)]).toEqual([0, 0]);
    expect(around(138, 1)).toBeGreaterThan(0);
    expect(around(211, 1)).toBeGreaterThan(0);
    await engine.close(reopened.handle);
    await engine.close(handle);
  });

  it('keeps a markup box where it was drawn on a page drawn turned, and lists a session note', async () => {
    expect(core.initialize_pdfium_render(pdfium, coreExports, false)).toBe(true);
    const engine = documentEngine(new core.Engine(), coreFunctions, coreEdits);
    const { handle } = await engine.open(readFileSync(fixture));
    await engine.applyEdit(handle, { kind: 'rotate', from: 0, count: 1, degrees: 90 });
    const band = { left: 100, top: 50, width: 30, height: 200 };
    const added = await engine.applyEdit(handle, {
      kind: 'addMarkup',
      page: 0,
      markup: 'underline',
      rect: band,
      color: { r: 0, g: 0, b: 255 },
    });
    const [underline] = added.annotations;
    expectBox(underline!.kind === 'underline' ? underline!.rect : null, band);

    const moved = await engine.applyEdit(handle, { kind: 'moveAnnotation', id: 0, dx: 10, dy: 20 });
    expectBox(moved.annotations[0]!.kind === 'underline' ? moved.annotations[0]!.rect : null, {
      ...band,
      left: band.left + 10,
      top: band.top + 20,
    });

    const copied = await engine.applyEdit(handle, { kind: 'duplicateAnnotation', id: 0, dx: 10, dy: 10 });
    expect(copied.addedAnnotationId).toBe(1);
    expect(copied.annotations[1]).toMatchObject({ id: 1, kind: 'underline', color: { r: 0, g: 0, b: 255 } });
    expectBox(copied.annotations[1]!.kind === 'underline' ? copied.annotations[1]!.rect : null, {
      ...band,
      left: band.left + 20,
      top: band.top + 30,
    });
    expect((await engine.undo(handle)).annotations).toEqual(moved.annotations);

    await engine.applyEdit(handle, { kind: 'addNote', page: 0, rect: { left: 300, top: 300, width: 20, height: 20 }, contents: 'Mine' });
    const comments = await engine.comments(handle);
    expect(comments.at(-1)).toMatchObject({ contents: 'Mine', author: null, date: null, annotationId: 2 });
    const [thread] = await engine.commentThreads(handle);
    expect(thread).toMatchObject({ pageIndex: 0, subtype: 'Text', contents: 'Mine', author: null, date: null, color: null, resolved: false, status: null, annotationId: 2, replies: [], listed: [{ contents: 'Mine', author: null }] });
    expectBox(thread!.rect, { left: 300, top: 300, width: 20, height: 20 });
    await expect(engine.freeTextLayout('日', 100, 40)).rejects.toMatchObject({ name: 'EncodingGap' });

    // The look of a text box, from its preview to the page and back out of the core.
    const style = { font: 'courier', sizePt: 18, color: { r: 200, g: 30, b: 10 } } as const;
    // The page is drawn a quarter turn over: the box's own width is its drawn height.
    const boxed = { left: 100, top: 400, width: 50, height: 200 };
    const placed = await engine.applyEdit(handle, { kind: 'addFreeText', page: 0, rect: boxed, contents: 'One line and another', style });
    const text = placed.annotations.at(-1)!;
    expect(text).toMatchObject({ kind: 'freeText', style, layout: await engine.freeTextLayout('One line and another', 200, 50, style) });
    const grown = await engine.applyEdit(handle, { kind: 'restyleFreeText', id: text.id, style: { sizePt: 40 } });
    const box = grown.annotations.at(-1)!;
    expect(box).toMatchObject({ style: { ...style, sizePt: 40 }, layout: { overflow: false } });
    if (box.kind !== 'freeText') throw new Error('no text box');
    expect(box.rect.width).toBeGreaterThan(50);
    // The edge its text starts from stays where it was.
    expect([box.rect.left, box.rect.left + box.rect.width].some((edge) => Math.abs(edge - 100) < 0.01 || Math.abs(edge - 150) < 0.01)).toBe(true);
    await expect(engine.applyEdit(handle, { kind: 'restyleFreeText', id: text.id, style: { sizePt: 400 } })).rejects.toMatchObject({
      name: TEXT_BOX_TOO_NARROW,
    });
    await engine.close(handle);
  });

  it('fills the four kinds through the real core: painted at once, saved, read back on reopen, taken back by undo', async () => {
    expect(core.initialize_pdfium_render(pdfium, coreExports, false)).toBe(true);
    const engine = documentEngine(new core.Engine(), coreFunctions, coreEdits);
    const { handle, info } = await engine.open(readFileSync(fixture));
    expect(info.formFillAllowed).toBe(true);
    const fields = await engine.formFields(handle);
    // The listbox is a kind the core does not model: not offered.
    expect(fields.map((field) => [field.name, field.kind])).toEqual(
      expect.arrayContaining([
        ['full_name', 'text'],
        ['notes', 'text'],
        ['subscribe', 'checkbox'],
        ['plan', 'radio'],
        ['country', 'dropdown'],
      ]),
    );
    expect(fields).toHaveLength(5);
    const byName = (list: readonly FormField[], name: string) => list.find((field) => field.name === name)!;
    const fullName = byName(fields, 'full_name');
    // reportlab's box, x=72 y=680 240x22 in PDF space, on the page as drawn.
    expectBox(fullName.rect, { left: 72, top: 90, width: 240, height: 22 });
    expect(fullName).toMatchObject({ kind: 'text', value: 'Ada Lovelace', existing: true });
    const plan = byName(fields, 'plan');
    expect(plan.kind === 'radio' && plan.buttons.map((button) => button.exportValue)).toEqual(['basic', 'pro']);
    expect(plan).toMatchObject({ selected: 'pro' });

    const before = inkIn(await engine.renderPage(handle, 0, 72), fullName.rect);
    const filled = await engine.applyEdit(handle, {
      kind: 'setFieldValue',
      fieldId: fullName.id,
      value: { kind: 'text', text: 'José Peña Núñez, Ingeniería' },
    });
    expect(filled).toMatchObject({ canUndo: true, addedAnnotationId: null });
    expect(byName(filled.formFields, 'full_name')).toMatchObject({ value: 'José Peña Núñez, Ingeniería' });
    // Refreshed inside the request: the very next render shows the new value.
    const after = inkIn(await engine.renderPage(handle, 0, 72), fullName.rect);
    expect(after).not.toBe(before);

    await engine.applyEdit(handle, { kind: 'setFieldValue', fieldId: byName(fields, 'subscribe').id, value: { kind: 'checked', checked: false } });
    await engine.applyEdit(handle, { kind: 'setFieldValue', fieldId: plan.id, value: { kind: 'choice', option: 'basic' } });
    await engine.applyEdit(handle, { kind: 'setFieldValue', fieldId: byName(fields, 'country').id, value: { kind: 'choice', option: 'Chile' } });
    await expect(
      engine.applyEdit(handle, { kind: 'setFieldValue', fieldId: byName(fields, 'country').id, value: { kind: 'choice', option: 'Atlantis' } }),
    ).rejects.toMatchObject({ name: 'UnsupportedOperation' });
    await expect(
      engine.applyEdit(handle, { kind: 'setFieldValue', fieldId: 999, value: { kind: 'text', text: 'x' } }),
    ).rejects.toMatchObject({ name: FORM_FIELD_NOT_FOUND });

    const reopened = await engine.open(await engine.saveToBytes(handle, false));
    const saved = await engine.formFields(reopened.handle);
    expect(byName(saved, 'full_name')).toMatchObject({ value: 'José Peña Núñez, Ingeniería' });
    expect(byName(saved, 'subscribe')).toMatchObject({ checked: false });
    expect(byName(saved, 'plan')).toMatchObject({ selected: 'basic' });
    expect(byName(saved, 'country')).toMatchObject({ selected: 'Chile' });
    await engine.close(reopened.handle);

    // Undo the last three: the text fill is the newest step left, and its undo repaints.
    for (let i = 0; i < 3; i++) await engine.undo(handle);
    const undone = await engine.undo(handle);
    expect(byName(undone.formFields, 'full_name')).toMatchObject({ value: 'Ada Lovelace' });
    expect(undone.canUndo).toBe(false);
    expect(inkIn(await engine.renderPage(handle, 0, 72), fullName.rect)).toBe(before);
    await engine.close(handle);
  });

  it('places a dropped stamp on a page drawn a quarter-turn round as pdf-ffi does', async () => {
    expect(core.initialize_pdfium_render(pdfium, coreExports, false)).toBe(true);
    const engine = documentEngine(new core.Engine(), coreFunctions, coreEdits);
    const { handle } = await engine.open(readFileSync(fixture));
    const turned = await engine.applyEdit(handle, { kind: 'rotate', from: 0, count: 1, degrees: 90 });
    const page = turned.info.pages[0]!;
    const drop = { x: 300, y: 200 };
    const placed = await engine.stampPlacement(handle, 0, WIDE_PNG, drop);

    // pdf-ffi's path: the drop point in PDF space, `stamp_placement` there,
    // the box it returns drawn on the page.
    const [ax, ay] = core.pointToPdf(drop.x, drop.y, ...pageArguments(page));
    const native = core.stampPlacement(WIDE_PNG, ax!, ay!);
    const [left, top, width, height] = core.placeRects(Float32Array.from(native), ...pageArguments(page));
    expectBox(placed, { left: left!, top: top!, width: width!, height: height! });
    // The 2:1 image shows turned, and the drop point is its drawn top-right
    // corner: the image's own top-left, turned with the page.
    expectBox(placed, { left: drop.x - 72, top: drop.y, width: 72, height: 144 });

    // Inserted at that box, the stamp is where the core placed it.
    const added = await engine.applyEdit(handle, { kind: 'addStamp', page: 0, image: WIDE_PNG, rect: placed });
    expectBox(added.annotations[0]!.kind === 'stamp' ? added.annotations[0]!.rect : null, placed);
    await engine.close(handle);
  });

  it('paints the thin border of a placed field while it is still empty, and its value once filled', async () => {
    expect(core.initialize_pdfium_render(pdfium, coreExports, false)).toBe(true);
    const engine = documentEngine(new core.Engine(), coreFunctions, coreEdits);
    const { handle } = await engine.open(readFileSync(fixture));
    const box = { left: 300, top: 400, width: 144, height: 36 };
    const before = inkIn(await engine.renderPage(handle, 0, 72), box);
    const placed = await engine.applyEdit(handle, { kind: 'addFormField', page: 0, fieldKind: 'text', rect: box, name: 'Blank' });
    const framed = inkIn(await engine.renderPage(handle, 0, 72), box);
    expect(framed).toBeGreaterThan(before);
    const field = placed.formFields.find((candidate) => candidate.name === 'Blank')!;
    await engine.applyEdit(handle, { kind: 'setFieldValue', fieldId: field.id, value: { kind: 'text', text: 'Grace' } });
    expect(inkIn(await engine.renderPage(handle, 0, 72), box)).toBeGreaterThan(framed);
    await engine.close(handle);
  });

  it('places, moves, resizes and removes a field on a quarter-turned page where it was drawn, and saves it fillable', async () => {
    expect(core.initialize_pdfium_render(pdfium, coreExports, false)).toBe(true);
    const engine = documentEngine(new core.Engine(), coreFunctions, coreEdits);
    const { handle } = await engine.open(readFileSync(fixture));
    expect(await engine.formFieldEditingRefusal(handle)).toBeNull();
    await engine.applyEdit(handle, { kind: 'rotate', from: 0, count: 1, degrees: 90 });
    const named = (fields: readonly FormField[], name: string) => fields.find((field) => field.name === name)!;

    // Drawn sideways on the turned page: 36 wide, 144 tall.
    const drawn = { left: 300, top: 200, width: 36, height: 144 };
    const placed = await engine.applyEdit(handle, { kind: 'addFormField', page: 0, fieldKind: 'text', rect: drawn, name: 'Turned' });
    const turned = named(placed.formFields, 'Turned');
    expect(turned).toMatchObject({ kind: 'text', existing: false, pageIndex: 0 });
    expectBox(turned.rect, drawn);

    const moved = await engine.applyEdit(handle, { kind: 'moveFormField', fieldId: turned.id, rect: { ...drawn, left: 100, top: 50 } });
    expectBox(named(moved.formFields, 'Turned').rect, { ...drawn, left: 100, top: 50 });
    const resized = await engine.applyEdit(handle, {
      kind: 'resizeFormField',
      fieldId: turned.id,
      rect: { left: 100, top: 50, width: 48, height: 200 },
    });
    expectBox(named(resized.formFields, 'Turned').rect, { left: 100, top: 50, width: 48, height: 200 });
    await engine.applyEdit(handle, { kind: 'addFormField', page: 0, fieldKind: 'checkbox', rect: { left: 20, top: 20, width: 18, height: 18 }, name: null });
    const removed = await engine.applyEdit(handle, { kind: 'removeFormField', fieldId: named(resized.formFields, 'Turned').id });
    expect(removed.formFields.map((field) => field.name)).not.toContain('Turned');
    const undone = await engine.undo(handle);
    expectBox(named(undone.formFields, 'Turned').rect, { left: 100, top: 50, width: 48, height: 200 });

    const reopened = await engine.open(await engine.saveToBytes(handle, false));
    const saved = await engine.formFields(reopened.handle);
    expect(named(saved, 'Turned')).toMatchObject({ existing: true });
    expectBox(named(saved, 'Turned').rect, { left: 100, top: 50, width: 48, height: 200 });
    expect(named(saved, 'Checkbox_1')).toMatchObject({ kind: 'checkbox', checked: false });
    const filled = await engine.applyEdit(reopened.handle, {
      kind: 'setFieldValue',
      fieldId: named(saved, 'Turned').id,
      value: { kind: 'text', text: 'Sideways' },
    });
    expect(named(filled.formFields, 'Turned')).toMatchObject({ value: 'Sideways' });
    await engine.close(handle);
    await engine.close(reopened.handle);
  });

  it('compresses the scan of the compress corpus through the real core: smaller, reopens, history untouched', async () => {
    expect(core.initialize_pdfium_render(pdfium, coreExports, false)).toBe(true);
    const engine = documentEngine(new core.Engine(), coreFunctions, coreEdits);
    expect(await engine.compressPresets()).toEqual(['lossless', 'balanced', 'small']);
    const scan = readFileSync(resolve(here, '../../../../tests/fixtures/compress/scan_200dpi.pdf'));
    const { handle } = await engine.open(new Uint8Array(scan));
    expect(await engine.compressionRefusal(handle)).toBeNull();
    expect(await engine.compressionInvalidatesSignatures(handle)).toBe(false);
    await engine.applyEdit(handle, { kind: 'rotate', from: 0, count: 1, degrees: 90 });

    const compressed = await engine.saveCompressedToBytes(handle, 'balanced', false);
    expect(compressed.reduced).toBe(true);
    expect(compressed.refusals).toEqual([]);
    expect(compressed.afterBytes).toBe(compressed.bytes.length);
    expect(compressed.savedBytes).toBe(compressed.beforeBytes - compressed.afterBytes);
    expect(compressed.bytes.length).toBeLessThan(scan.length);

    // The copy has the pending turn; the session still has it to undo.
    const copy = await engine.open(compressed.bytes);
    expect(copy.info.pages[0]!.rotationDegrees).toBe(90);
    expect((await engine.renderPage(copy.handle, 0, 36)).width).toBeGreaterThan(0);
    const undone = await engine.undo(handle);
    expect(undone.info.pages[0]!.rotationDegrees).toBe(0);
    await expect(engine.saveCompressedToBytes(handle, 'tiny' as never, false)).rejects.toMatchObject({
      name: 'UnsupportedOperation',
    });
    await engine.close(copy.handle);
    await engine.close(handle);
  });

  it('protects a copy through the real core: it needs a password, either one opens it, the edits are in, the session is not', async () => {
    expect(core.initialize_pdfium_render(pdfium, coreExports, false)).toBe(true);
    const engine = documentEngine(new core.Engine(), coreFunctions, coreEdits);
    const vector = readFileSync(resolve(here, '../../../../tests/fixtures/compress/vector_only.pdf'));
    const { handle, info } = await engine.open(new Uint8Array(vector));
    expect(info.pageCount).toBe(3);
    expect(await engine.protectionRefusal(handle)).toBeNull();
    expect(await engine.protectionInvalidatesSignatures(handle)).toBe(false);
    await engine.applyEdit(handle, { kind: 'remove', from: 0, count: 1 });

    const passwords = { openPassword: 'open-pw', permissionsPassword: 'permissions-pw' };
    await expect(engine.protectToBytes(handle, { ...passwords, permissionsPassword: 'open-pw' }, false)).rejects.toMatchObject({
      name: 'InvalidPasswords',
      message: 'the open and permissions passwords must be different',
    });
    const bytes = await engine.protectToBytes(handle, passwords, false);
    await expect(engine.open(bytes.slice())).rejects.toMatchObject({ name: 'PasswordRequired' });
    for (const password of [passwords.openPassword, passwords.permissionsPassword]) {
      const copy = await engine.open(bytes.slice(), password);
      expect(copy.info.pageCount).toBe(2);
      expect(copy.info.textExtractionAllowed).toBe(true);
      expect(copy.info.documentAssemblyAllowed).toBe(true);
      expect(copy.info.printAllowed).toBe(true);
      expect((await engine.renderPage(copy.handle, 0, 36)).width).toBeGreaterThan(0);
      await engine.close(copy.handle);
    }
    // Not an edit: the removal is still the one step to undo.
    const undone = await engine.undo(handle);
    expect(undone.info.pageCount).toBe(3);
    expect(undone.canUndo).toBe(false);
    await engine.close(handle);
  });

  it('removes the password through the real core: only with the permissions password, the session keeps its protection', async () => {
    expect(core.initialize_pdfium_render(pdfium, coreExports, false)).toBe(true);
    const engine = documentEngine(new core.Engine(), coreFunctions, coreEdits);
    const vector = readFileSync(resolve(here, '../../../../tests/fixtures/compress/vector_only.pdf'));
    const plain = await engine.open(new Uint8Array(vector));
    await expect(engine.unprotectionNeedsPermissionsPassword(plain.handle)).rejects.toMatchObject({
      name: 'UnsupportedOperation',
      message: 'this document is not password-protected',
    });
    const passwords = { openPassword: 'open-pw', permissionsPassword: 'permissions-pw' };
    const locked = await engine.protectToBytes(plain.handle, passwords, false);
    await engine.close(plain.handle);

    // Opened with the open password: the permissions password must be typed,
    // and the core checks it against the document's own encryption.
    const byOpen = await engine.open(locked.slice(), passwords.openPassword);
    expect(await engine.unprotectionNeedsPermissionsPassword(byOpen.handle)).toBe(true);
    await expect(engine.unprotectToBytes(byOpen.handle, null, false)).rejects.toMatchObject({ name: 'EditNotPermitted' });
    await expect(engine.unprotectToBytes(byOpen.handle, passwords.openPassword, false)).rejects.toMatchObject({
      name: 'WrongPassword',
      message: "that is not this document's permissions password",
    });
    const typed = await engine.unprotectToBytes(byOpen.handle, passwords.permissionsPassword, false);
    const typedCopy = await engine.open(typed.slice());
    expect(typedCopy.info.pageCount).toBe(3);
    expect(await engine.holdsEncryptedContent(typedCopy.handle)).toBe(false);
    await engine.close(typedCopy.handle);
    await engine.close(byOpen.handle);

    // One password opens it, so no page edit could be saved under its
    // protection — but removing the protection needs only the owner's.
    const { handle } = await engine.open(locked.slice(), passwords.permissionsPassword);
    expect(await engine.unprotectionNeedsPermissionsPassword(handle)).toBe(false);
    expect(await engine.unprotectionInvalidatesSignatures(handle)).toBe(false);
    const bytes = await engine.unprotectToBytes(handle, null, false);
    const copy = await engine.open(bytes.slice());
    expect(copy.info.pageCount).toBe(3);
    expect(copy.info.documentAssemblyAllowed).toBe(true);
    expect(await engine.holdsEncryptedContent(copy.handle)).toBe(false);
    expect((await engine.renderPage(copy.handle, 0, 36)).width).toBeGreaterThan(0);
    await engine.close(copy.handle);
    // Not an edit: nothing to undo or redo, and the session is still the protected one.
    expect(await engine.undo(handle)).toMatchObject({ canUndo: false, canRedo: false, info: { pageCount: 3 } });
    expect(await engine.holdsEncryptedContent(handle)).toBe(true);
    await engine.close(handle);
  });

  it('extracts and splits through the real core: the pages as they are now, named by the core, the session untouched', async () => {
    expect(core.initialize_pdfium_render(pdfium, coreExports, false)).toBe(true);
    const engine = documentEngine(new core.Engine(), coreFunctions, coreEdits);
    const vector = readFileSync(resolve(here, '../../../../tests/fixtures/compress/vector_only.pdf'));
    const { handle, info } = await engine.open(new Uint8Array(vector));
    expect(info.pageCount).toBe(3);
    expect(await engine.extractionRefusal(handle)).toBeNull();
    expect(await engine.extractSourceIsSigned(handle)).toBe(false);
    await engine.applyEdit(handle, { kind: 'remove', from: 0, count: 1 });

    const bytes = await engine.extractPages(handle, [1]);
    const copy = await engine.open(bytes);
    expect(copy.info.pageCount).toBe(1);
    expect((await engine.renderPage(copy.handle, 0, 36)).width).toBeGreaterThan(0);
    await engine.close(copy.handle);

    const parts = await engine.planSplit('1', 2, 'vector_only.pdf');
    expect(parts).toEqual([
      { first: 0, last: 0, fileName: 'vector_only-part1.pdf' },
      { first: 1, last: 1, fileName: 'vector_only-part2.pdf' },
    ]);
    await expect(engine.planSplit('2', 2, 'vector_only.pdf')).rejects.toMatchObject({ name: 'InvalidPageSelection' });
    // Not an edit: the removal is still the one step to undo.
    const undone = await engine.undo(handle);
    expect(undone.info.pageCount).toBe(3);
    await engine.close(handle);
  });

  it('flattens through the real core: the marks and the unsaved edits are page content, the session is untouched', async () => {
    expect(core.initialize_pdfium_render(pdfium, coreExports, false)).toBe(true);
    const engine = documentEngine(new core.Engine(), coreFunctions, coreEdits);
    const { handle } = await engine.open(readFileSync(resolve(here, '../../../../tests/fixtures/content-edit/reportlab_quote_paragraph.pdf')));
    expect(await engine.flattenRefusal(handle)).toBeNull();
    const yellow = { r: 255, g: 255, b: 0 };
    const band = { left: 400, top: 700, width: 60, height: 30 };
    const stamp = { left: 480, top: 700, width: 60, height: 30 };
    await engine.applyEdit(handle, { kind: 'addMarkup', page: 0, markup: 'highlight', color: yellow, rect: band });
    await engine.applyEdit(handle, { kind: 'addStamp', page: 0, image: Uint8Array.from(WIDE_PNG), rect: stamp });
    await engine.applyEdit(handle, { kind: 'insertImage', page: 0, at: { x: 400, y: 740 }, bytes: Uint8Array.from(WIDE_PNG) });
    const heading = (await engine.readPageContent(handle, 0)).runs.find(({ text }) => text.includes('PRESUPUESTO'));
    const edited = await engine.applyEdit(handle, { kind: 'retypeTextRun', page: 0, runId: heading!.id, text: 'PRESUPUESTO PLANO' });

    const { bytes, ...report } = await engine.flattenToBytes(handle);
    expect(report).toEqual({ flattened: 2, keptWithoutAppearance: 0, keptHidden: 0, signed: false });
    expect(highlights(bytes)).toBe(0);
    const copy = await engine.open(bytes);
    const content = await engine.readPageContent(copy.handle, 0);
    expect(content.runs.some(({ text }) => text === 'PRESUPUESTO PLANO')).toBe(true);
    // Both marks are painted with the annotations left out.
    const page = await engine.renderPage(copy.handle, 0, 72, { hideAnnotations: true });
    expect(yellowPixels(page, band)).toBeGreaterThan(1_500);
    const inStamp = (715 * page.width + 495) * 4;
    expect([...page.rgba.slice(inStamp, inStamp + 3)]).not.toEqual([255, 255, 255]);
    await engine.close(copy.handle);

    // Not an edit: the four steps are still there to undo, the last first.
    expect(edited.canUndo).toBe(true);
    let left = 0;
    for (let more = true; more; left++) more = (await engine.undo(handle)).canUndo;
    expect(left).toBe(4);
    await engine.close(handle);
  });

  it('makes a PDF of images through the real core, one page each, and names the one it cannot read', async () => {
    expect(core.initialize_pdfium_render(pdfium, coreExports, false)).toBe(true);
    const engine = documentEngine(new core.Engine(), coreFunctions, coreEdits);
    const made = await engine.imagesToPdf([Uint8Array.from(WIDE_PNG), Uint8Array.from(WIDE_PNG)], { pageSize: 'a4', margin: 'none' });
    if (made.kind !== 'created') throw new Error(`not made: ${made.kind}`);
    const { handle, info } = await engine.open(made.bytes);
    expect(info.pageCount).toBe(2);
    // A 2:1 image turns A4 to landscape.
    expect(info.pages[0]).toMatchObject({ widthPt: 842, heightPt: 595 });
    await engine.close(handle);

    const fit = await engine.imagesToPdf([Uint8Array.from(WIDE_PNG)], { pageSize: 'fit', margin: 'small' });
    if (fit.kind !== 'created') throw new Error('not made');
    const opened = await engine.open(fit.bytes);
    // A 2 x 1 image is smaller than the smallest page a PDF allows (3 pt a side): centred on it.
    expect(opened.info.pages[0]).toMatchObject({ widthPt: 3, heightPt: 3 });
    await engine.close(opened.handle);

    expect(
      await engine.imagesToPdf([Uint8Array.from(WIDE_PNG), new Uint8Array([1, 2, 3])], { pageSize: 'fit', margin: 'none' }),
    ).toMatchObject({ kind: 'unreadable', index: 1 });
    await expect(engine.imagesToPdf([], { pageSize: 'fit', margin: 'none' })).rejects.toMatchObject({ name: 'UnsupportedOperation' });
    // Six 5792 x 5792 RGB PNG headers (~96 MiB decoded each) pass the core's 512 MiB budget.
    const big = pngHeader(5792, 5792);
    expect(await engine.imagesToPdf(Array.from({ length: 6 }, () => big.slice()), { pageSize: 'fit', margin: 'none' })).toEqual({
      kind: 'tooLarge',
    });
  });

  it('draws a JPEG upright by its EXIF orientation, kept as it is', async () => {
    expect(core.initialize_pdfium_render(pdfium, coreExports, false)).toBe(true);
    const engine = documentEngine(new core.Engine(), coreFunctions, coreEdits);
    // Stored 40 x 20: the left half red, the right half blue.
    const cases: [number, [number, number], 'left' | 'right' | 'top' | 'bottom'][] = [
      [1, [40, 20], 'left'],
      [2, [40, 20], 'right'],
      [6, [20, 40], 'top'],
      [8, [20, 40], 'bottom'],
    ];
    for (const [orientation, [width, height], red] of cases) {
      const made = await engine.imagesToPdf([withOrientation(HALVES_JPEG, orientation)], { pageSize: 'fit', margin: 'none' });
      if (made.kind !== 'created') throw new Error('not made');
      const { handle } = await engine.open(made.bytes);
      const page = await engine.renderPage(handle, 0, 72);
      expect([page.width, page.height], `orientation ${orientation}`).toEqual([width, height]);
      const isRed = (x: number, y: number) => {
        const at = (y * page.width + x) * 4;
        return page.rgba[at]! > 150 && page.rgba[at + 2]! < 100;
      };
      const [rx, ry, bx, by] = {
        left: [5, 10, 35, 10],
        right: [35, 10, 5, 10],
        top: [10, 5, 10, 35],
        bottom: [10, 35, 10, 5],
      }[red];
      expect(isRed(rx!, ry!), `orientation ${orientation} red`).toBe(true);
      expect(isRed(bx!, by!), `orientation ${orientation} blue`).toBe(false);
      await engine.close(handle);
    }
  });

  it('exports pages through the real core: the pending edits drawn, sized by the DPI, named and encoded by the core', async () => {
    expect(core.initialize_pdfium_render(pdfium, coreExports, false)).toBe(true);
    const engine = documentEngine(new core.Engine(), coreFunctions, coreEdits);
    expect(await engine.imageExportFormats()).toEqual(['png', 'jpeg']);
    expect(await engine.parsePageSelection('1', 1)).toEqual([0]);
    await expect(engine.parsePageSelection('2', 1)).rejects.toMatchObject({ name: 'InvalidPageSelection' });
    expect(await engine.pageImageFileNames('report.pdf', [0], 1, 'jpeg')).toEqual(['report-1.jpg']);

    const { handle } = await engine.open(readFileSync(fixture));
    expect(await engine.firstPageTooLargeToExport(handle, [0], 400)).toBeNull();
    expect(await engine.firstPageTooLargeToExport(handle, [0], 600)).toBe(0);
    const plain = await exportFirstPage(engine, handle, 72, 'png');
    expect(pngSize(plain)).toEqual([612, 792]);

    // An unsaved highlight: the preview leaves it out, the export draws it.
    const band = { left: 72, top: 30, width: 200, height: 20 };
    await engine.applyEdit(handle, { kind: 'addMarkup', page: 0, markup: 'highlight', rect: band, color: { r: 255, g: 255, b: 0 } });
    const highlighted = await exportFirstPage(engine, handle, 72, 'png');
    expect(Buffer.from(highlighted).equals(Buffer.from(plain))).toBe(false);

    // An unsaved quarter turn: the image is landscape, and twice as large at 144 DPI.
    await engine.applyEdit(handle, { kind: 'rotate', from: 0, count: 1, degrees: 90 });
    expect(pngSize(await exportFirstPage(engine, handle, 144, 'png'))).toEqual([1584, 1224]);
    const jpeg = await exportFirstPage(engine, handle, 72, 'jpeg');
    expect([...jpeg.subarray(0, 3)]).toEqual([0xff, 0xd8, 0xff]);

    // Not an edit: both steps are still there to undo.
    expect((await engine.undo(handle)).canUndo).toBe(true);
    await engine.close(handle);
  });

  it('prints from a snapshot through the real core: the unsaved highlight drawn, nothing recorded', async () => {
    expect(core.initialize_pdfium_render(pdfium, coreExports, false)).toBe(true);
    const engine = documentEngine(new core.Engine(), coreFunctions, coreEdits);
    const { handle } = await engine.open(readFileSync(fixture));
    const draw = async () => {
      const { handle: print, pageCount } = await engine.openPrintSnapshot(handle);
      expect(pageCount).toBe(1);
      try {
        return await engine.exportPageImage(print, 0, 72, 'png');
      } finally {
        expect(await engine.closeImageExport(print)).toBe(true);
      }
    };
    const plain = await draw();
    expect(pngSize(plain)).toEqual([612, 792]);
    const band = { left: 72, top: 30, width: 200, height: 20 };
    await engine.applyEdit(handle, { kind: 'addMarkup', page: 0, markup: 'highlight', rect: band, color: { r: 255, g: 255, b: 0 } });
    expect(Buffer.from(await draw()).equals(Buffer.from(plain))).toBe(false);
    expect((await engine.undo(handle)).canUndo).toBe(false);
    await engine.close(handle);
  });

  it('draws a print snapshot no finer than the print resolution, and an export finer', async () => {
    expect(core.initialize_pdfium_render(pdfium, coreExports, false)).toBe(true);
    const engine = documentEngine(new core.Engine(), coreFunctions, coreEdits);
    const { handle } = await engine.open(readFileSync(fixture));
    const { handle: print } = await engine.openPrintSnapshot(handle);
    expect(pngSize(await engine.exportPageImage(print, 0, 150, 'png'))).toEqual([1275, 1650]);
    await expect(engine.exportPageImage(print, 0, 151, 'png')).rejects.toMatchObject({ name: 'UnsupportedOperation' });
    expect(await engine.closeImageExport(print)).toBe(true);
    expect(pngSize(await exportFirstPage(engine, handle, 300, 'png'))).toEqual([2550, 3300]);
    await engine.close(handle);
  });

  it('reads a page\'s content model through the real core: runs, paragraphs, a style, fonts and an image, gated', async () => {
    expect(core.initialize_pdfium_render(pdfium, coreExports, false)).toBe(true);
    const engine = documentEngine(new core.Engine(), coreFunctions, coreEdits);
    const quote = await engine.open(
      readFileSync(resolve(here, '../../../../tests/fixtures/content-edit/reportlab_quote_paragraph.pdf')),
    );
    expect(await engine.contentEditingRefusal(quote.handle)).toBeNull();
    expect(await engine.contentBaseGeneration(quote.handle)).toBe(0);

    const content = await engine.readPageContent(quote.handle, 0);
    const heading = content.runs.find((run) => run.text.includes('PRESUPUESTO'));
    expect(heading).toBeDefined();
    expect(heading!.editable).toBe(true);
    // Accents only /ToUnicode explains read back as the letters they are.
    expect(content.runs.some((run) => run.text.includes('COMPOSICIÓN'))).toBe(true);
    // On the page as drawn: inside the page, top-left origin.
    const page = quote.info.pages[0]!;
    expect(heading!.rect.top).toBeGreaterThanOrEqual(0);
    expect(heading!.rect.top + heading!.rect.height).toBeLessThanOrEqual(page.heightPt);
    expect(heading!.rect.width).toBeGreaterThan(0);

    const paragraphs = await engine.readParagraphBlocks(quote.handle, 0);
    const specification = paragraphs.find((block) => block.lines.length >= 4);
    expect(specification).toBeDefined();
    expect(specification!.leadingPt).toBeCloseTo(11, 0);
    const lines = await engine.readTextBlocks(quote.handle, 0);
    expect(lines.length).toBeGreaterThan(paragraphs.length);

    const style = await engine.textRunStyle(quote.handle, 0, heading!.id);
    expect(style).toMatchObject({ fontSizePt: 14 });
    expect(style!.baseFont).toContain('Vera');
    const fonts = await engine.pageFontFamilies(quote.handle, 0);
    expect(Object.values(fonts).some((name) => name.includes('Vera'))).toBe(true);
    await engine.close(quote.handle);

    const scan = await engine.open(readFileSync(resolve(here, '../../../../tests/fixtures/compress/scan_200dpi.pdf')));
    const scanned = await engine.readPageContent(scan.handle, 0);
    expect(scanned.images.length).toBeGreaterThan(0);
    expect(scanned.images[0]!.rect.width).toBeGreaterThan(100);
    await engine.close(scan.handle);
  });

  it('edits a text run through the real core: retype, move, bold, delete, each saved and each undone', async () => {
    expect(core.initialize_pdfium_render(pdfium, coreExports, false)).toBe(true);
    const engine = documentEngine(new core.Engine(), coreFunctions, coreEdits);
    const quote = await engine.open(
      readFileSync(resolve(here, '../../../../tests/fixtures/content-edit/reportlab_quote_paragraph.pdf')),
    );
    const handle = quote.handle;
    const headingOf = async (doc: number, text: string) =>
      (await engine.readPageContent(doc, 0)).runs.find((run) => run.text.includes(text));
    const heading = (await headingOf(handle, 'PRESUPUESTO'))!;

    const program = await engine.textRunFontProgram(handle, 0, heading.id);
    expect(program?.format).toBe('trueType');
    expect(program!.bytes.length).toBeGreaterThan(100);

    const retyped = await engine.applyEdit(handle, { kind: 'retypeTextRun', page: 0, runId: heading.id, text: 'PRESUPUESTO WEB' });
    expect(retyped.canUndo).toBe(true);
    expect(retyped.paintRevision).toBeGreaterThan(0);
    const shown = (await headingOf(handle, 'PRESUPUESTO WEB'))!;
    await engine.applyEdit(handle, { kind: 'moveTextRun', page: 0, runId: shown.id, dx: 30, dy: 12 });
    const moved = (await headingOf(handle, 'PRESUPUESTO WEB'))!;
    expect(moved.rect.left).toBeCloseTo(heading.rect.left + 30, 0);
    expect(moved.rect.top).toBeCloseTo(heading.rect.top + 12, 0);
    await engine.applyEdit(handle, {
      kind: 'restyleTextRuns',
      page: 0,
      runIds: [moved.id],
      look: { bold: true, italic: false, underline: false, strike: false },
    });
    const bolded = (await headingOf(handle, 'PRESUPUESTO WEB'))!;
    expect((await engine.textRunLook(handle, 0, bolded.id))?.bold).toBe(true);

    const reopened = await engine.open(await engine.saveToBytes(handle, false));
    const saved = (await headingOf(reopened.handle, 'PRESUPUESTO WEB'))!;
    expect(saved.rect.left).toBeCloseTo(moved.rect.left, 0);
    expect((await engine.textRunLook(reopened.handle, 0, saved.id))?.bold).toBe(true);
    await engine.close(reopened.handle);

    await engine.applyEdit(handle, { kind: 'removeTextRun', page: 0, runId: bolded.id });
    expect(await headingOf(handle, 'PRESUPUESTO WEB')).toBeUndefined();
    for (let step = 0; step < 4; step++) await engine.undo(handle);
    const back = (await headingOf(handle, 'PRESUPUESTO'))!;
    expect(back.text).toBe(heading.text);
    expect(back.rect.left).toBeCloseTo(heading.rect.left, 0);
    expect((await engine.undo(handle)).canUndo).toBe(false);
    await engine.close(handle);
  });

  it('retypes a paragraph and inserts a line through the real core: wrapped, saved, read back and undone', async () => {
    expect(core.initialize_pdfium_render(pdfium, coreExports, false)).toBe(true);
    const engine = documentEngine(new core.Engine(), coreFunctions, coreEdits);
    const quote = await engine.open(
      readFileSync(resolve(here, '../../../../tests/fixtures/content-edit/reportlab_quote_paragraph.pdf')),
    );
    const handle = quote.handle;
    const paragraphOf = async (doc: number) => (await engine.readParagraphBlocks(doc, 0)).find((block) => block.lines.length >= 4);
    const paragraph = (await paragraphOf(handle))!;
    const lines = paragraph.text.split('\n');
    const text = ['Retyped first line', ...lines.slice(1)].join('\n');

    const retyped = await engine.applyEdit(handle, { kind: 'retypeTextBlock', page: 0, runIds: paragraph.runIds, text });
    expect(retyped.canUndo).toBe(true);
    expect(retyped.paintRevision).toBeGreaterThan(0);
    const shown = (await paragraphOf(handle))!;
    expect(shown.text.startsWith('Retyped first line')).toBe(true);
    expect(shown.rect.left).toBeCloseTo(paragraph.rect.left, 0);

    const at = { x: 72, y: 60 };
    await engine.applyEdit(handle, { kind: 'insertText', page: 0, at, text: 'Added on the web', sizePt: 14 });
    const added = (await engine.readPageContent(handle, 0)).runs.find((run) => run.text === 'Added on the web')!;
    expect(added.fontKind).toBe('standard14');
    expect(added.rect.left).toBeCloseTo(72, 1);
    expect(added.rect.top).toBeCloseTo(60, 1);
    expect(added.rect.height).toBeCloseTo(14, 1);

    const reopened = await engine.open(await engine.saveToBytes(handle, false));
    expect((await paragraphOf(reopened.handle))!.text.startsWith('Retyped first line')).toBe(true);
    const runs = (await engine.readPageContent(reopened.handle, 0)).runs;
    expect(runs.some((run) => run.text === 'Added on the web')).toBe(true);
    await engine.close(reopened.handle);

    expect((await engine.undo(handle)).canUndo).toBe(true);
    expect((await engine.readPageContent(handle, 0)).runs.some((run) => run.text === 'Added on the web')).toBe(false);
    expect((await engine.undo(handle)).canUndo).toBe(false);
    expect((await paragraphOf(handle))!.text).toBe(paragraph.text);
    await engine.close(handle);
  });

  it('edits an image through the real core: move, resize, replace, insert, delete, saved and undone', async () => {
    expect(core.initialize_pdfium_render(pdfium, coreExports, false)).toBe(true);
    const engine = documentEngine(new core.Engine(), coreFunctions, coreEdits);
    const scan = await engine.open(readFileSync(resolve(here, '../../../../tests/fixtures/compress/scan_200dpi.pdf')));
    const handle = scan.handle;
    const imagesOf = async (doc: number) => (await engine.readPageContent(doc, 0)).images;
    const [original] = await imagesOf(handle);
    expect(original).toBeDefined();

    const moved = await engine.applyEdit(handle, { kind: 'moveImage', page: 0, imageId: original!.id, dx: -20, dy: 30 });
    expect(moved.canUndo).toBe(true);
    expect(moved.paintRevision).toBeGreaterThan(0);
    const [afterMove] = await imagesOf(handle);
    expect(afterMove!.rect.left).toBeCloseTo(original!.rect.left - 20, 1);
    expect(afterMove!.rect.top).toBeCloseTo(original!.rect.top + 30, 1);

    const box = { left: 50, top: 60, width: 300, height: 200 };
    await engine.applyEdit(handle, { kind: 'resizeImage', page: 0, imageId: afterMove!.id, rect: box });
    const [resized] = await imagesOf(handle);
    expect(resized!.rect.left).toBeCloseTo(50, 1);
    expect(resized!.rect.top).toBeCloseTo(60, 1);
    expect(resized!.rect.width).toBeCloseTo(300, 1);
    expect(resized!.rect.height).toBeCloseTo(200, 1);

    await expect(engine.checkImageReplacement(handle, 0, resized!.id)).resolves.toBeUndefined();
    await engine.applyEdit(handle, { kind: 'replaceImage', page: 0, imageId: resized!.id, bytes: new Uint8Array(WIDE_PNG) });
    await expect(
      engine.applyEdit(handle, { kind: 'replaceImage', page: 0, imageId: resized!.id + 1000, bytes: new Uint8Array(WIDE_PNG) }),
    ).rejects.toMatchObject({ name: 'UnsupportedOperation' });

    // The core sizes an insert: the picture's own 2:1, the longest side 144 pt, its top-left at the point.
    await engine.applyEdit(handle, { kind: 'insertImage', page: 0, at: { x: 400, y: 500 }, bytes: new Uint8Array(WIDE_PNG) });
    const both = await imagesOf(handle);
    expect(both).toHaveLength(2);
    const inserted = both.find((image) => Math.abs(image.rect.left - 400) < 0.5)!;
    expect(inserted.rect.top).toBeCloseTo(500, 1);
    expect(inserted.rect.width).toBeCloseTo(144, 1);
    expect(inserted.rect.height).toBeCloseTo(72, 1);
    await expect(
      engine.applyEdit(handle, { kind: 'insertImage', page: 0, at: { x: 1, y: 1 }, bytes: new Uint8Array([1, 2, 3]) }),
    ).rejects.toMatchObject({ name: 'InvalidImage' });

    const reopened = await engine.open(await engine.saveToBytes(handle, false));
    const saved = await imagesOf(reopened.handle);
    expect(saved).toHaveLength(2);
    expect(saved.some((image) => Math.abs(image.rect.left - 50) < 0.5 && Math.abs(image.rect.width - 300) < 0.5)).toBe(true);
    expect(saved.some((image) => Math.abs(image.rect.left - 400) < 0.5 && Math.abs(image.rect.width - 144) < 0.5)).toBe(true);
    await engine.close(reopened.handle);

    await engine.applyEdit(handle, { kind: 'removeImage', page: 0, imageId: inserted.id });
    expect(await imagesOf(handle)).toHaveLength(1);
    // Five steps: the resize folds into the move's entry (the core's rule)
    // but is undone on its own, after the delete, the insert and the replace.
    for (let step = 0; step < 4; step++) expect((await engine.undo(handle)).canUndo).toBe(true);
    const [unresized] = await imagesOf(handle);
    expect(unresized!.rect.left).toBeCloseTo(afterMove!.rect.left, 1);
    expect(unresized!.rect.top).toBeCloseTo(afterMove!.rect.top, 1);
    expect(unresized!.rect.width).toBeCloseTo(original!.rect.width, 1);
    expect((await engine.undo(handle)).canUndo).toBe(false);
    const [back] = await imagesOf(handle);
    expect(back!.rect.left).toBeCloseTo(original!.rect.left, 1);
    expect(back!.rect.width).toBeCloseTo(original!.rect.width, 1);
    await engine.close(handle);
  });

  it('gives a paragraph another size and colour through the real core: told again, saved, read back and undone', async () => {
    expect(core.initialize_pdfium_render(pdfium, coreExports, false)).toBe(true);
    const engine = documentEngine(new core.Engine(), coreFunctions, coreEdits);
    const { handle } = await engine.open(
      readFileSync(resolve(here, '../../../../tests/fixtures/content-edit/reportlab_quote_paragraph.pdf')),
    );
    const longest = async (doc: number) =>
      (await engine.readParagraphBlocks(doc, 0)).reduce((most, block) => (block.runIds.length > most.runIds.length ? block : most));
    const paragraph = await longest(handle);
    const { runs } = (await engine.textOffer(handle, 0, paragraph.runIds))!;
    expect(runs.every((run) => run.sizeRefusal === null && run.colorRefusal === null)).toBe(true);
    const sizePt = runs[0]!.sizePt + 1;
    const color = { r: 200, g: 30, b: 30 };
    const members = { runIds: paragraph.runIds, imageIds: [], pathIds: [] };
    const sized = await engine.applyEdit(handle, { kind: 'setTextStyle', page: 0, members, change: { sizePt } });
    expect(sized.paintRevision).toBeGreaterThan(0);
    const now = sized.styledMembers!;
    expect(now.runIds).toHaveLength(paragraph.runIds.length);
    const coloured = await engine.applyEdit(handle, { kind: 'setTextStyle', page: 0, members: now, change: { color } });

    const read = async (doc: number, ids: readonly number[]) => (await engine.textOffer(doc, 0, ids))!.runs;
    for (const run of await read(handle, coloured.styledMembers!.runIds)) expect(run).toMatchObject({ sizePt: expect.closeTo(sizePt, 2), color });
    const reopened = await engine.open(await engine.saveToBytes(handle, false));
    const saved = await longest(reopened.handle);
    expect(saved.text).toBe(paragraph.text);
    for (const run of await read(reopened.handle, saved.runIds)) expect(run).toMatchObject({ sizePt: expect.closeTo(sizePt, 2), color });
    await engine.close(reopened.handle);

    expect((await engine.undo(handle)).canUndo).toBe(true);
    expect((await engine.undo(handle)).canUndo).toBe(false);
    expect((await read(handle, (await longest(handle)).runIds))[0]!.sizePt).toBeCloseTo(sizePt - 1, 2);
    await engine.close(handle);
  });

  it('sends an image behind a text drawn before it through the real core: told again, saved, read back and undone', async () => {
    expect(core.initialize_pdfium_render(pdfium, coreExports, false)).toBe(true);
    const engine = documentEngine(new core.Engine(), coreFunctions, coreEdits);
    const { handle } = await engine.open(readFileSync(resolve(here, '../../../../tests/fixtures/compress/scan_200dpi.pdf')));
    const [scan] = (await engine.readPageContent(handle, 0)).images;
    const { left, top } = scan!.rect;
    await engine.applyEdit(handle, { kind: 'insertText', page: 0, at: { x: left + 40, y: top + 40 }, text: 'Over the scan', sizePt: 24 });
    const [line] = (await engine.readPageContent(handle, 0)).runs;
    const members = { runIds: [line!.id], imageIds: [], pathIds: [] };
    expect(await engine.restackOffer(handle, 0, members)).toMatchObject({ backward: null, toFront: 'RestackAlreadyFront' });

    const edited = await engine.applyEdit(handle, { kind: 'restackContent', page: 0, members, to: 'toBack' });
    const now = edited.restackedMembers!;
    expect((await engine.readPageContent(handle, 0)).runs.find(({ id }) => id === now.runIds[0])).toMatchObject({ text: 'Over the scan' });
    const refused = await engine.applyEdit(handle, { kind: 'restackContent', page: 0, members: now, to: 'toBack' }).catch((error: unknown) => error);
    expect(refused).toMatchObject({ name: 'RestackAlreadyBack' });

    const reopened = await engine.open(await engine.saveToBytes(handle, false));
    const [saved] = (await engine.readPageContent(reopened.handle, 0)).runs;
    expect(await engine.restackOffer(reopened.handle, 0, { ...members, runIds: [saved!.id] })).toMatchObject({ forward: null, toBack: 'RestackAlreadyBack' });
    await engine.close(reopened.handle);
    expect((await engine.undo(handle)).canUndo).toBe(true);
    expect((await engine.undo(handle)).canUndo).toBe(false);
    await engine.close(handle);
  });

  it('aligns and spaces a paragraph through the real core: read back, saved, undone, and a refusal by its name', async () => {
    expect(core.initialize_pdfium_render(pdfium, coreExports, false)).toBe(true);
    const engine = documentEngine(new core.Engine(), coreFunctions, coreEdits);
    const { handle } = await engine.open(
      readFileSync(resolve(here, '../../../../tests/fixtures/content-edit/reportlab_quote_paragraph.pdf')),
    );
    const longest = async (doc: number) =>
      (await engine.readParagraphBlocks(doc, 0)).reduce((most, block) => (block.runIds.length > most.runIds.length ? block : most));
    const { runIds } = await longest(handle);
    const lines = async (doc: number, ids: readonly number[]) => (await engine.textOffer(doc, 0, ids))!.paragraph!;
    const before = await lines(handle, runIds);
    expect(before).toMatchObject({ refusal: null, spacingRefusal: null });
    const members = { runIds, imageIds: [], pathIds: [] };
    const right = await engine.applyEdit(handle, { kind: 'setTextStyle', page: 0, members, change: { alignment: 'right' } });
    const leadingPt = Math.round(before.leadingPt * 1.1 * 100) / 100;
    const spaced = await engine.applyEdit(handle, { kind: 'setTextStyle', page: 0, members: right.styledMembers!, change: { leadingPt } });
    const arranged = { alignedAs: expect.arrayContaining(['right']), leadingPt: expect.closeTo(leadingPt, 2), evenlySpaced: true };
    expect(await lines(handle, spaced.styledMembers!.runIds)).toMatchObject(arranged);
    const reopened = await engine.open(await engine.saveToBytes(handle, false));
    expect(await lines(reopened.handle, (await longest(reopened.handle)).runIds)).toMatchObject(arranged);
    await engine.close(reopened.handle);

    const tooFar = { kind: 'setTextStyle', page: 0, members: spaced.styledMembers!, change: { leadingPt: 500 } } as const;
    await expect(engine.applyEdit(handle, tooFar)).rejects.toMatchObject({ name: 'UnsupportedOperation', reason: 'spacingOutOfRange' });
    expect((await engine.undo(handle)).canUndo).toBe(true);
    expect((await engine.undo(handle)).canUndo).toBe(false);
    expect(await lines(handle, (await longest(handle)).runIds)).toEqual(before);
    await engine.close(handle);
  });

  it('spaces the letters of a paragraph through the real core: read back, saved, undone, and a refusal by its name', async () => {
    expect(core.initialize_pdfium_render(pdfium, coreExports, false)).toBe(true);
    const engine = documentEngine(new core.Engine(), coreFunctions, coreEdits);
    const { handle } = await engine.open(
      readFileSync(resolve(here, '../../../../tests/fixtures/content-edit/reportlab_quote_paragraph.pdf')),
    );
    const longest = async (doc: number) =>
      (await engine.readParagraphBlocks(doc, 0)).reduce((most, block) => (block.runIds.length > most.runIds.length ? block : most)).runIds;
    const letters = async (doc: number, ids: readonly number[]) => (await engine.textOffer(doc, 0, ids))!.runs.map((run) => run.letterSpacingPt);
    const runIds = await longest(handle);
    const had = await letters(handle, runIds);
    const set = (members: ContentMembers, letterSpacingPt: number) => engine.applyEdit(handle, { kind: 'setTextStyle', page: 0, members, change: { letterSpacingPt } });
    const apart = await set({ runIds, imageIds: [], pathIds: [] }, 0.75);
    const spacedBy = (points: number) => had.map(() => expect.closeTo(points, 3));
    expect(await letters(handle, apart.styledMembers!.runIds)).toEqual(spacedBy(0.75));
    const closer = await set(apart.styledMembers!, -0.25);
    expect(await letters(handle, closer.styledMembers!.runIds)).toEqual(spacedBy(-0.25));
    const reopened = await engine.open(await engine.saveToBytes(handle, false));
    expect(await letters(reopened.handle, await longest(reopened.handle))).toEqual(spacedBy(-0.25));
    await engine.close(reopened.handle);

    await expect(set(closer.styledMembers!, 500)).rejects.toMatchObject({ name: 'UnsupportedOperation', reason: 'letterSpacingOutOfRange' });
    expect((await engine.undo(handle)).canUndo).toBe(true);
    expect((await engine.undo(handle)).canUndo).toBe(false);
    expect(await letters(handle, await longest(handle))).toEqual(had);
    await engine.close(handle);
  });

  it('gives the format of one text to a paragraph through the real core: told again, saved, read back and undone', async () => {
    expect(core.initialize_pdfium_render(pdfium, coreExports, false)).toBe(true);
    const engine = documentEngine(new core.Engine(), coreFunctions, coreEdits);
    const { handle } = await engine.open(
      readFileSync(resolve(here, '../../../../tests/fixtures/content-edit/reportlab_quote_paragraph.pdf')),
    );
    const longest = async (doc: number) =>
      (await engine.readParagraphBlocks(doc, 0)).reduce((most, block) => (block.runIds.length > most.runIds.length ? block : most));
    const paragraph = await longest(handle);
    const source = (await engine.readPageContent(handle, 0)).runs.find(({ id }) => !paragraph.runIds.includes(id))!.id;
    const change = { sizePt: 8.5, letterSpacingPt: 0.25, color: { r: 200, g: 30, b: 30 } };
    const styled = await engine.applyEdit(handle, { kind: 'setTextStyle', page: 0, members: { runIds: [source], imageIds: [], pathIds: [] }, change });
    const format = await engine.copyTextFormat(handle, 0, styled.styledMembers!.runIds);
    expect(format).toMatchObject(change);
    expect(typeof format.bold).toBe('boolean');

    const members = { runIds: (await longest(handle)).runIds, imageIds: [], pathIds: [] };
    const given = (await engine.applyEdit(handle, { kind: 'giveTextFormat', page: 0, members, format })).formatGiven!;
    expect(given.changed).toBe(true);
    expect(await engine.copyTextFormat(handle, 0, given.members!.runIds)).toEqual(format);
    const again = await engine.applyEdit(handle, { kind: 'giveTextFormat', page: 0, members: given.members!, format });
    expect(again.formatGiven).toEqual({ changed: false, members: given.members });

    const reopened = await engine.open(await engine.saveToBytes(handle, false));
    const saved = await longest(reopened.handle);
    expect(saved.text).toBe(paragraph.text);
    expect(await engine.copyTextFormat(reopened.handle, 0, saved.runIds)).toEqual(format);
    await engine.close(reopened.handle);

    expect((await engine.undo(handle)).canUndo).toBe(true);
    expect((await engine.undo(handle)).canUndo).toBe(false);
    const tooWide = { kind: 'giveTextFormat', page: 0, members: { runIds: [source], imageIds: [], pathIds: [] }, format: { letterSpacingPt: 500 } } as const;
    await expect(engine.applyEdit(handle, tooWide)).rejects.toMatchObject({ name: 'UnsupportedOperation', reason: 'letterSpacingOutOfRange' });
    await engine.close(handle);
  });

  it('mirrors and turns an image through the real core: painted, told again, saved, read back and undone', async () => {
    expect(core.initialize_pdfium_render(pdfium, coreExports, false)).toBe(true);
    const engine = documentEngine(new core.Engine(), coreFunctions, coreEdits);
    const { handle } = await engine.open(readFileSync(resolve(here, '../../../../tests/fixtures/compress/scan_200dpi.pdf')));
    const [scan] = (await engine.readPageContent(handle, 0)).images;
    const before = scan!.rect;
    let members: ContentMembers = { runIds: [], imageIds: [scan!.id], pathIds: [] };
    expect(await engine.transformOffer(handle, 0, members)).toEqual({ refusal: null, angle: 0, oblique: false });
    const change = async (change: TransformChange) => {
      members = (await engine.applyEdit(handle, { kind: 'transformContent', page: 0, members, change })).transformedMembers!;
      return (await engine.readPageContent(handle, 0)).images.find(({ id }) => id === members.imageIds[0])!.rect;
    };
    expect(await change({ mirror: 'horizontal' })).toEqual(before);
    const quarter = await change({ turn: -90 });
    expect([quarter.width, quarter.height]).toEqual([expect.closeTo(before.height, 3), expect.closeTo(before.width, 3)]);
    expect(await engine.transformOffer(handle, 0, members)).toEqual({ refusal: null, angle: -90, oblique: false });
    await change({ turn: 100 });
    const leaning = await engine.transformOffer(handle, 0, members);
    expect(leaning).toEqual({ refusal: null, angle: expect.closeTo(10, 6), oblique: true });

    const reopened = await engine.open(await engine.saveToBytes(handle, false));
    const [saved] = (await engine.readPageContent(reopened.handle, 0)).images;
    expect(await engine.transformOffer(reopened.handle, 0, { ...members, imageIds: [saved!.id] })).toEqual({ refusal: null, angle: expect.closeTo(10, 3), oblique: true });
    await engine.close(reopened.handle);
    await engine.undo(handle);
    await engine.undo(handle);
    expect((await engine.undo(handle)).canUndo).toBe(false);
    await engine.close(handle);
  });

  it('crops an image through the real core: hidden, shown whole without an edit, saved, read back, wider, whole and undone', async () => {
    expect(core.initialize_pdfium_render(pdfium, coreExports, false)).toBe(true);
    const engine = documentEngine(new core.Engine(), coreFunctions, coreEdits);
    const { handle } = await engine.open(readFileSync(resolve(here, '../../../../tests/fixtures/compress/scan_200dpi.pdf')));
    const image = async (of = handle) => (await engine.readPageContent(of, 0)).images[0]!;
    const { id, rect } = await image();
    const none = { left: 0, top: 0, right: 0, bottom: 0 };
    const offer = await engine.cropOffer(handle, 0, id);
    expect(offer).toMatchObject({ refusal: null, hidden: none, least: 0.01 });
    const [over, , under] = offer.corners!;
    expect([over!.x, over!.y, under!.x - over!.x, under!.y - over!.y].map(Math.round)).toEqual([rect.left, rect.top, rect.width, rect.height].map(Math.round));

    const before = (await engine.renderPage(handle, 0, 36)).rgba;
    const hidden = { left: rect.width / 2, top: 10, right: 0, bottom: 20 };
    const { croppedMembers } = await engine.applyEdit(handle, { kind: 'cropImage', page: 0, imageId: id, hidden });
    const now = await image();
    expect(croppedMembers!.imageIds).toEqual([now.id]);
    expect([now.rect.left, now.rect.top].map(Math.round)).toEqual([rect.left + rect.width / 2, rect.top + 10].map(Math.round));
    const cropped = (await engine.renderPage(handle, 0, 36)).rgba;
    expect(cropped).not.toEqual(before);
    expect((await engine.renderUncropped(handle, 0, now.id, 36)).rgba).toEqual(before);
    expect((await engine.renderPage(handle, 0, 36)).rgba).toEqual(cropped);

    const reopened = await engine.open(await engine.saveToBytes(handle, false));
    const saved = await image(reopened.handle);
    expect((await engine.cropOffer(reopened.handle, 0, saved.id)).hidden.left).toBeCloseTo(hidden.left, 3);
    const whole = await engine.applyEdit(reopened.handle, { kind: 'cropImage', page: 0, imageId: saved.id, hidden: none });
    expect(whole.canUndo).toBe(true);
    expect((await engine.renderPage(reopened.handle, 0, 36)).rgba).toEqual(before);
    await engine.close(reopened.handle);
    expect((await engine.undo(handle)).canUndo).toBe(false);
    expect((await engine.renderPage(handle, 0, 36)).rgba).toEqual(before);
    await engine.close(handle);
  });

  it('copies, pastes onto a page inserted this session, nudges and cuts content through the real core: saved, read back and undone', async () => {
    expect(core.initialize_pdfium_render(pdfium, coreExports, false)).toBe(true);
    const engine = documentEngine(new core.Engine(), coreFunctions, coreEdits);
    const scan = (await engine.open(readFileSync(resolve(here, '../../../../tests/fixtures/compress/scan_200dpi.pdf')))).handle;
    const imagesOf = async (doc: number, page: number) => (await engine.readPageContent(doc, page)).images;
    const [original] = await imagesOf(scan, 0);
    const members = { runIds: [], imageIds: [original!.id], pathIds: [] };

    // A copy changes nothing to undo.
    const clip = await engine.copyContentSelection(scan, 0, members);
    expect(clip.pdf.length).toBeGreaterThan(0);
    expect(clip.fromEncrypted).toBe(false);
    expect(clip.rect.width).toBeCloseTo(original!.rect.width, 1);
    expect((await engine.applyEdit(scan, { kind: 'moveContentSelection', page: 0, members, dx: 0, dy: 0 })).canUndo).toBe(false);

    // Pasted onto a blank page inserted in this session and never saved: it
    // reads as pending content all the same.
    const inserted = await engine.applyEdit(scan, { kind: 'insertBlank', at: 1, orientation: 'portrait' });
    expect(inserted.info.pageCount).toBe(2);
    expect(await imagesOf(scan, 1)).toHaveLength(0);
    const pasted = await engine.applyEdit(scan, { kind: 'pasteContent', page: 1, clip, at: { x: 40, y: 50 } });
    expect(pasted.paintRevision).toBeGreaterThan(0);
    const [onTwo] = await imagesOf(scan, 1);
    expect(onTwo).toMatchObject({ pending: true });
    expect(onTwo!.rect.left).toBeCloseTo(40, 1);
    expect(onTwo!.rect.top).toBeCloseTo(50, 1);
    // All of a pending paste moves the paste itself: still its one step.
    await engine.applyEdit(scan, {
      kind: 'moveContentSelection',
      page: 1,
      members: { runIds: [], imageIds: [onTwo!.id], pathIds: [] },
      dx: 10,
      dy: 0,
    });
    expect((await imagesOf(scan, 1))[0]!.rect.left).toBeCloseTo(50, 1);

    const reopened = await engine.open(await engine.saveToBytes(scan, false));
    const [saved] = await imagesOf(reopened.handle, 1);
    expect(saved).toMatchObject({ pending: false });
    expect(saved!.rect.left).toBeCloseTo(50, 1);
    expect(saved!.rect.width).toBeCloseTo(original!.rect.width, 1);
    await engine.close(reopened.handle);
    // The paste and its nudge are one step, the inserted page another.
    expect((await engine.undo(scan)).canUndo).toBe(true);
    expect(await imagesOf(scan, 1)).toHaveLength(0);
    const back = await engine.undo(scan);
    expect(back.canUndo).toBe(false);
    expect(back.info.pageCount).toBe(1);

    // A cut: a copy for a cut, then the removal as its own step.
    await engine.copyContentSelection(scan, 0, members, true);
    await engine.applyEdit(scan, { kind: 'removeContentSelection', page: 0, members });
    expect(await imagesOf(scan, 0)).toHaveLength(0);
    expect((await engine.undo(scan)).canUndo).toBe(false);
    expect(await imagesOf(scan, 0)).toHaveLength(1);
    await engine.close(scan);
  });

  it('pastes a copy beside its original on a turned page: the point is the clip’s own top-left corner, turned with the page', async () => {
    expect(core.initialize_pdfium_render(pdfium, coreExports, false)).toBe(true);
    const engine = documentEngine(new core.Engine(), coreFunctions, coreEdits);
    const { handle } = await engine.open(readFileSync(resolve(here, '../../../../tests/fixtures/compress/scan_200dpi.pdf')));
    await engine.applyEdit(handle, { kind: 'rotate', from: 0, count: 1, degrees: 90 });
    const [original] = (await engine.readPageContent(handle, 0)).images;
    const clip = await engine.copyContentSelection(handle, 0, { runIds: [], imageIds: [original!.id], pathIds: [] });
    // Turned 90° clockwise, that corner is drawn top right.
    const { left, top, width } = clip.rect;
    await engine.applyEdit(handle, { kind: 'pasteContent', page: 0, clip, at: { x: left + width + 10, y: top + 10 } });
    const copy = (await engine.readPageContent(handle, 0)).images.find(({ pending }) => pending);
    expect(copy!.rect.left).toBeCloseTo(original!.rect.left + 10, 1);
    expect(copy!.rect.top).toBeCloseTo(original!.rect.top + 10, 1);
    expect(copy!.rect.width).toBeCloseTo(original!.rect.width, 1);
    await engine.undo(handle);
    expect((await engine.readPageContent(handle, 0)).images).toHaveLength(1);
    await engine.close(handle);
  });

  it('signs with a real .pfx through the wasm core: a visible box pdfium paints, a /ByteRange, the file kept', async () => {
    // The signing clock and the RSA blinding RNG are the parts that only
    // break on wasm32 (SystemTime::now panics; getrandom 0.2 needs `js`).
    expect(core.initialize_pdfium_render(pdfium, coreExports, false)).toBe(true);
    const engine = documentEngine(new core.Engine(), coreFunctions, coreEdits);
    const original = readFileSync(fixture);
    const { handle } = await engine.open(new Uint8Array(original));
    expect(await engine.signingRefusal(handle)).toBeNull();
    // A throwaway test key; its fixture password is `password`.
    const pfx = readFileSync(resolve(here, '../../../../core/pdf-sign-pfx/tests/fixtures/rsa-pbes2-aes-256.p12'));
    await expect(engine.openSigningCertificate(new Uint8Array(pfx), 'wrong')).rejects.toMatchObject({ name: 'WrongPassword' });
    const certificate = await engine.openSigningCertificate(new Uint8Array(pfx), 'password');
    expect(certificate.identities.map((identity) => identity.signerName)).toEqual(['Vitela legacy export test']);
    const box = { left: 72, top: 72, width: 220, height: 60 };

    const signed = await engine.signToBytes(handle, certificate.id, certificate.identities[0]!.id, {
      pageIndex: 0,
      rect: box,
      lines: ['Signed by Vitela legacy export test', '2026-12-07'],
      reason: 'Approved',
    });
    expect(await engine.closeSigningCertificate(certificate.id)).toBe(true);

    expect(Buffer.from(signed.subarray(0, original.length)).equals(original)).toBe(true);
    const text = Buffer.from(signed).toString('latin1');
    expect(text).toMatch(/\/ByteRange\s*\[\s*0+ \d+ \d+ \d+\s*\]/);
    expect(text).toMatch(/\/Type\s*\/Sig\b/);
    const reopened = await engine.open(signed);
    const page = await engine.renderPage(reopened.handle, 0, 72);
    expect(inkIn(page, box)).toBeGreaterThan(20);

    // T-279: the signature just made reads back intact, and its signer is
    // trusted once their certificate is on the list.
    const read = await engine.readSignatures(reopened.handle, []);
    expect(read.pendingEdits).toBe(false);
    expect(read.signatures).toHaveLength(1);
    const [signature] = read.signatures;
    expect(signature).toMatchObject({
      pageIndex: 0,
      signerName: 'Vitela legacy export test',
      reason: 'Approved',
      status: 'valid',
      identity: 'notTrusted',
    });
    const described = await engine.describeCertificate(signature!.signerCertificate!);
    expect(described?.commonName).toBe('Vitela legacy export test');
    const trusted = await engine.readSignatures(reopened.handle, [described!.der]);
    expect(trusted.signatures[0]!.identity).toBe('trusted');
  });
});

/** Opens an export of `handle`, encodes its first page and closes the export. */
async function exportFirstPage(
  engine: ReturnType<typeof documentEngine>,
  handle: number,
  dpi: number,
  format: 'png' | 'jpeg',
): Promise<Uint8Array> {
  const { handle: exportHandle, pageCount } = await engine.openImageExport(handle);
  expect(pageCount).toBe(1);
  try {
    return await engine.exportPageImage(exportHandle, 0, dpi, format);
  } finally {
    expect(await engine.closeImageExport(exportHandle)).toBe(true);
  }
}

/** A PNG's IHDR width and height, after checking its signature. */
function pngSize(bytes: Uint8Array): [number, number] {
  expect([...bytes.subarray(0, 8)]).toEqual([0x89, 0x50, 0x4e, 0x47, 0x0d, 0x0a, 0x1a, 0x0a]);
  const view = new DataView(bytes.buffer, bytes.byteOffset, bytes.byteLength);
  return [view.getUint32(16), view.getUint32(20)];
}

/** A 2 x 1 pixel PNG: a stamp twice as wide as it is tall. */
const WIDE_PNG = Buffer.from(
  'iVBORw0KGgoAAAANSUhEUgAAAAIAAAABCAIAAAB7QOjdAAAADUlEQVR4nGP4z8AARAAI/gH/xp559wAAAABJRU5ErkJggg==',
  'base64',
);

/** WIDE_PNG's header made to declare `width` x `height`: readable as a header, never decodable. */
function pngHeader(width: number, height: number): Uint8Array {
  const bytes = Uint8Array.from(WIDE_PNG);
  const view = new DataView(bytes.buffer);
  view.setUint32(16, width);
  view.setUint32(20, height);
  view.setUint32(29, crc32(bytes.subarray(12, 29)));
  return bytes;
}

/** PNG's CRC-32, bit by bit. */
function crc32(data: Uint8Array): number {
  let crc = ~0;
  for (const byte of data) {
    crc ^= byte;
    for (let bit = 0; bit < 8; bit++) crc = crc & 1 ? (crc >>> 1) ^ 0xedb88320 : crc >>> 1;
  }
  return ~crc >>> 0;
}

/** A 40 x 20 JPEG, left half red and right half blue. */
const HALVES_JPEG = Buffer.from(
  '/9j/4AAQSkZJRgABAQAAAQABAAD/2wBDAAIBAQEBAQIBAQECAgICAgQDAgICAgUEBAMEBgUGBgYFBgYGBwkIBgcJBwYGCAsICQoKCgoKBggLDAsKDAkKCgr/2wBDAQICAgICAgUDAwUKBwYHCgoKCgoKCgoKCgoKCgoKCgoKCgoKCgoKCgoKCgoKCgoKCgoKCgoKCgoKCgoKCgoKCgr/wAARCAAUACgDASIAAhEBAxEB/8QAHwAAAQUBAQEBAQEAAAAAAAAAAAECAwQFBgcICQoL/8QAtRAAAgEDAwIEAwUFBAQAAAF9AQIDAAQRBRIhMUEGE1FhByJxFDKBkaEII0KxwRVS0fAkM2JyggkKFhcYGRolJicoKSo0NTY3ODk6Q0RFRkdISUpTVFVWV1hZWmNkZWZnaGlqc3R1dnd4eXqDhIWGh4iJipKTlJWWl5iZmqKjpKWmp6ipqrKztLW2t7i5usLDxMXGx8jJytLT1NXW19jZ2uHi4+Tl5ufo6erx8vP09fb3+Pn6/8QAHwEAAwEBAQEBAQEBAQAAAAAAAAECAwQFBgcICQoL/8QAtREAAgECBAQDBAcFBAQAAQJ3AAECAxEEBSExBhJBUQdhcRMiMoEIFEKRobHBCSMzUvAVYnLRChYkNOEl8RcYGRomJygpKjU2Nzg5OkNERUZHSElKU1RVVldYWVpjZGVmZ2hpanN0dXZ3eHl6goOEhYaHiImKkpOUlZaXmJmaoqOkpaanqKmqsrO0tba3uLm6wsPExcbHyMnK0tPU1dbX2Nna4uPk5ebn6Onq8vP09fb3+Pn6/9oADAMBAAIRAxEAPwD4/ooor+dz/ZA81/aG/wCYP/28f+0681r0r9ob/mD/APbx/wC0681r/ZL6Kf8AyYPJ/wDuY/8AUquf5R/SV/5PXmv/AHA/9RqIUUUV/Qx+Fn0pRRRX/POf7oHmv7Q3/MH/AO3j/wBp15rRRX+yX0U/+TB5P/3Mf+pVc/yj+kr/AMnrzX/uB/6jUQooor+hj8LP/9k=',
  'base64',
);

/** `jpeg` with an EXIF block (APP1) saying how to turn or flip it to view, right after its start-of-image marker. */
function withOrientation(jpeg: Buffer, orientation: number): Uint8Array {
  const tiff = [0x4d, 0x4d, 0, 42, 0, 0, 0, 8, 0, 1, 0x01, 0x12, 0, 3, 0, 0, 0, 1, 0, orientation, 0, 0, 0, 0, 0, 0];
  const payload = [...Buffer.from('Exif\0\0', 'latin1'), ...tiff];
  const length = payload.length + 2;
  return Uint8Array.from([0xff, 0xd8, 0xff, 0xe1, length >> 8, length & 0xff, ...payload, ...jpeg.subarray(2)]);
}

/** How many `/Highlight` annotations the bytes spell out (the core writes them uncompressed). */
function highlights(bytes: Uint8Array): number {
  return Buffer.from(bytes).toString('latin1').match(/\/Subtype\s*\/Highlight\b/g)?.length ?? 0;
}

/** Strongly yellow pixels (blue well below red and green) inside `box`, at 72 dpi. */
function yellowPixels(page: { width: number; rgba: Uint8ClampedArray }, box: { left: number; top: number; width: number; height: number }) {
  let count = 0;
  for (let y = Math.ceil(box.top); y < box.top + box.height; y++) {
    for (let x = Math.ceil(box.left); x < box.left + box.width; x++) {
      const i = (y * page.width + x) * 4;
      const [r, g, b] = [page.rgba[i]!, page.rgba[i + 1]!, page.rgba[i + 2]!];
      if (r > 200 && g > 200 && b < 120) count++;
    }
  }
  return count;
}

/** Dark pixels inside `box`, at 72 dpi: how much text a field shows. */
function inkIn(page: { width: number; rgba: Uint8ClampedArray }, box: { left: number; top: number; width: number; height: number }) {
  let count = 0;
  for (let y = Math.ceil(box.top); y < box.top + box.height; y++) {
    for (let x = Math.ceil(box.left); x < box.left + box.width; x++) {
      const i = (y * page.width + x) * 4;
      if (page.rgba[i]! < 128 && page.rgba[i + 1]! < 128 && page.rgba[i + 2]! < 128) count++;
    }
  }
  return count;
}

/** The box survived the trip through PDF space (the placement is single precision). */
function expectBox(actual: { left: number; top: number; width: number; height: number } | null, expected: typeof actual) {
  expect(actual).not.toBeNull();
  for (const key of ['left', 'top', 'width', 'height'] as const) expect(actual![key]).toBeCloseTo(expected![key], 3);
}
