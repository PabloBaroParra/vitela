// Typed client for the engine worker. The UI talks to the engine only
// through this class; the worker behind it is an implementation detail.

import type {
  EngineRequest,
  EngineResults,
  MessagePortLike,
  RequestEnvelope,
  WorkerMessage,
} from './protocol.js';
import { EngineError } from './errors.js';
import type {
  Annotation,
  Comment,
  CommentThread,
  CompressedDocument,
  CompressPreset,
  CompressRefusal,
  DocumentHandle,
  ImageExport,
  ImageExportFormat,
  ImageExportHandle,
  Edit,
  EditedDocument,
  Engine,
  FlattenedDocument,
  FormField,
  FreeTextLayout,
  FreeTextStyle,
  DuplicatedDocument,
  ImportedDocument,
  OpenedDocument,
  PagePoint,
  PageRect,
  PreparedImport,
  DocumentProperties,
  WatermarkDefaults,
  PageContent,
  TextBlock,
  TextRunStyle,
  TextRunLookState,
  FontProgram,
  ProtectionPasswords,
  SignaturePlacement,
  SigningCertificate,
  CertificateInfo,
  DocumentSignatures,
  RenderedPage,
  RenderPageOptions,
  SearchHit,
  SearchOptions,
  SplitPart,
  ImagesToPdfOptions,
  ImagesToPdfResult,
  TextSelection,
  ContentClip,
  ContentMembers,
  RestackOffer,
  TextFormat,
  TextOffer,
  TransformOffer,
  CropOffer,
} from './types.js';

interface Pending {
  resolve(value: unknown): void;
  reject(reason: Error): void;
}

export class EngineClient implements Engine {
  /** Settles once the worker has loaded both WASM modules (or failed to). */
  readonly ready: Promise<void>;

  private readonly pending = new Map<number, Pending>();
  private nextId = 1;
  private failure: Error | null = null;
  private terminated = false;
  private settleReady!: { resolve(): void; reject(reason: Error): void };

  constructor(private readonly port: MessagePortLike<WorkerMessage, RequestEnvelope>) {
    this.ready = new Promise<void>((resolve, reject) => {
      this.settleReady = { resolve, reject };
    });
    // A rejected `ready` nobody awaited yet must not surface as unhandled.
    this.ready.catch(() => {});
    port.addEventListener('message', (event) => this.receive(event.data));
  }

  open(bytes: Uint8Array, password?: string): Promise<OpenedDocument> {
    // The bytes are transferred, not copied: the caller's buffer is detached.
    return this.send({ kind: 'open', bytes, password }, [bytes.buffer as ArrayBuffer]);
  }

  renderPage(document: DocumentHandle, pageIndex: number, dpi: number, options?: RenderPageOptions): Promise<RenderedPage> {
    return this.send({ kind: 'renderPage', document, pageIndex, dpi, options });
  }

  close(document: DocumentHandle): Promise<void> {
    return this.send({ kind: 'close', document });
  }

  saveToBytes(document: DocumentHandle, invalidateSignatures: boolean): Promise<Uint8Array> {
    return this.send({ kind: 'save', document, invalidateSignatures });
  }

  holdsEncryptedContent(document: DocumentHandle): Promise<boolean> {
    return this.send({ kind: 'holdsEncryptedContent', document });
  }

  applyEdit(document: DocumentHandle, edit: Edit): Promise<EditedDocument> {
    // Copied, not transferred: a stamp's image stays the caller's to draw.
    return this.send({ kind: 'applyEdit', document, edit });
  }

  undo(document: DocumentHandle): Promise<EditedDocument> {
    return this.send({ kind: 'undo', document });
  }

  redo(document: DocumentHandle): Promise<EditedDocument> {
    return this.send({ kind: 'redo', document });
  }

  prepareImport(bytes: Uint8Array, password?: string): Promise<PreparedImport> {
    // Like open: the bytes are transferred, and the caller's buffer detached.
    return this.send({ kind: 'prepareImport', bytes, password }, [bytes.buffer as ArrayBuffer]);
  }

  discardImport(id: number): Promise<void> {
    return this.send({ kind: 'discardImport', id });
  }

  importPrepared(document: DocumentHandle, ids: readonly number[], index: number): Promise<ImportedDocument> {
    return this.send({ kind: 'importPrepared', document, ids, index });
  }

  duplicatePages(document: DocumentHandle, from: number, count: number): Promise<DuplicatedDocument> {
    return this.send({ kind: 'duplicatePages', document, from, count });
  }

  search(document: DocumentHandle, query: string, options?: SearchOptions): Promise<SearchHit[]> {
    return this.send({ kind: 'search', document, query, options });
  }

  selectText(document: DocumentHandle, pageIndex: number, anchor: PagePoint, focus: PagePoint): Promise<TextSelection> {
    return this.send({ kind: 'selectText', document, pageIndex, anchor, focus });
  }

  selectWord(document: DocumentHandle, pageIndex: number, point: PagePoint): Promise<TextSelection> {
    return this.send({ kind: 'selectWord', document, pageIndex, point });
  }

  annotations(document: DocumentHandle): Promise<Annotation[]> {
    return this.send({ kind: 'annotations', document });
  }

  comments(document: DocumentHandle): Promise<Comment[]> {
    return this.send({ kind: 'comments', document });
  }

  commentThreads(document: DocumentHandle): Promise<CommentThread[]> {
    return this.send({ kind: 'commentThreads', document });
  }

  formFields(document: DocumentHandle): Promise<FormField[]> {
    return this.send({ kind: 'formFields', document });
  }

  freeTextLayout(contents: string, widthPt: number, heightPt: number, style?: Partial<FreeTextStyle>): Promise<FreeTextLayout> {
    return this.send({ kind: 'freeTextLayout', contents, widthPt, heightPt, ...(style && { style }) });
  }

  stampPlacement(document: DocumentHandle, pageIndex: number, image: Uint8Array, anchor: PagePoint): Promise<PageRect> {
    // Copied, not transferred: the caller still has a stamp to add with it.
    return this.send({ kind: 'stampPlacement', document, pageIndex, image, anchor });
  }

  compressPresets(): Promise<CompressPreset[]> {
    return this.send({ kind: 'compressPresets' });
  }

  compressionRefusal(document: DocumentHandle): Promise<CompressRefusal | null> {
    return this.send({ kind: 'compressionRefusal', document });
  }

  compressionInvalidatesSignatures(document: DocumentHandle): Promise<boolean> {
    return this.send({ kind: 'compressionInvalidatesSignatures', document });
  }

  saveCompressedToBytes(
    document: DocumentHandle,
    preset: CompressPreset,
    invalidateSignatures: boolean,
  ): Promise<CompressedDocument> {
    return this.send({ kind: 'saveCompressed', document, preset, invalidateSignatures });
  }

  documentProperties(document: DocumentHandle): Promise<DocumentProperties> {
    return this.send({ kind: 'documentProperties', document });
  }

  metadataRefusal(document: DocumentHandle): Promise<string | null> {
    return this.send({ kind: 'metadataRefusal', document });
  }

  contentEditingRefusal(document: DocumentHandle): Promise<string | null> {
    return this.send({ kind: 'contentEditingRefusal', document });
  }

  formFieldEditingRefusal(document: DocumentHandle): Promise<string | null> {
    return this.send({ kind: 'formFieldEditingRefusal', document });
  }

  readPageContent(document: DocumentHandle, pageIndex: number): Promise<PageContent> {
    return this.send({ kind: 'readPageContent', document, pageIndex });
  }

  readTextBlocks(document: DocumentHandle, pageIndex: number): Promise<TextBlock[]> {
    return this.send({ kind: 'readTextBlocks', document, pageIndex });
  }

  readParagraphBlocks(document: DocumentHandle, pageIndex: number): Promise<TextBlock[]> {
    return this.send({ kind: 'readParagraphBlocks', document, pageIndex });
  }

  textRunStyle(document: DocumentHandle, pageIndex: number, runId: number): Promise<TextRunStyle | null> {
    return this.send({ kind: 'textRunStyle', document, pageIndex, runId });
  }

  pageFontFamilies(document: DocumentHandle, pageIndex: number): Promise<Record<string, string>> {
    return this.send({ kind: 'pageFontFamilies', document, pageIndex });
  }

  contentBaseGeneration(document: DocumentHandle): Promise<number> {
    return this.send({ kind: 'contentBaseGeneration', document });
  }

  textRunLook(document: DocumentHandle, pageIndex: number, runId: number): Promise<TextRunLookState | null> {
    return this.send({ kind: 'textRunLook', document, pageIndex, runId });
  }

  textRunFontProgram(document: DocumentHandle, pageIndex: number, runId: number): Promise<FontProgram | null> {
    return this.send({ kind: 'textRunFontProgram', document, pageIndex, runId });
  }

  textOffer(document: DocumentHandle, pageIndex: number, runIds: readonly number[]): Promise<TextOffer | null> {
    return this.send({ kind: 'textOffer', document, pageIndex, runIds });
  }

  copyTextFormat(document: DocumentHandle, pageIndex: number, runIds: readonly number[]): Promise<TextFormat> {
    return this.send({ kind: 'copyTextFormat', document, pageIndex, runIds });
  }

  restackOffer(document: DocumentHandle, pageIndex: number, members: ContentMembers): Promise<RestackOffer | null> {
    return this.send({ kind: 'restackOffer', document, pageIndex, members });
  }

  transformOffer(document: DocumentHandle, pageIndex: number, members: ContentMembers): Promise<TransformOffer> {
    return this.send({ kind: 'transformOffer', document, pageIndex, members });
  }

  cropOffer(document: DocumentHandle, pageIndex: number, imageId: number): Promise<CropOffer> {
    return this.send({ kind: 'cropOffer', document, pageIndex, imageId });
  }

  renderUncropped(document: DocumentHandle, pageIndex: number, imageId: number, dpi: number, options?: RenderPageOptions): Promise<RenderedPage> {
    return this.send({ kind: 'renderUncropped', document, pageIndex, imageId, dpi, options });
  }

  checkImageReplacement(document: DocumentHandle, pageIndex: number, imageId: number): Promise<void> {
    return this.send({ kind: 'checkImageReplacement', document, pageIndex, imageId });
  }

  copyContentSelection(document: DocumentHandle, pageIndex: number, members: ContentMembers, forCut = false): Promise<ContentClip> {
    return this.send({ kind: 'copyContentSelection', document, pageIndex, members, forCut });
  }

  watermarkDefaults(): Promise<WatermarkDefaults> {
    return this.send({ kind: 'watermarkDefaults' });
  }

  watermarkRefusal(document: DocumentHandle): Promise<string | null> {
    return this.send({ kind: 'watermarkRefusal', document });
  }

  protectionRefusal(document: DocumentHandle): Promise<string | null> {
    return this.send({ kind: 'protectionRefusal', document });
  }

  protectionInvalidatesSignatures(document: DocumentHandle): Promise<boolean> {
    return this.send({ kind: 'protectionInvalidatesSignatures', document });
  }

  protectToBytes(
    document: DocumentHandle,
    { openPassword, permissionsPassword }: ProtectionPasswords,
    invalidateSignatures: boolean,
  ): Promise<Uint8Array> {
    return this.send({ kind: 'protect', document, openPassword, permissionsPassword, invalidateSignatures });
  }

  unprotectionNeedsPermissionsPassword(document: DocumentHandle): Promise<boolean> {
    return this.send({ kind: 'unprotectionNeedsPermissionsPassword', document });
  }

  unprotectionInvalidatesSignatures(document: DocumentHandle): Promise<boolean> {
    return this.send({ kind: 'unprotectionInvalidatesSignatures', document });
  }

  unprotectToBytes(
    document: DocumentHandle,
    permissionsPassword: string | null,
    invalidateSignatures: boolean,
  ): Promise<Uint8Array> {
    return this.send({ kind: 'unprotect', document, permissionsPassword, invalidateSignatures });
  }

  openSigningCertificate(bytes: Uint8Array, password: string): Promise<SigningCertificate> {
    // Like open: the bytes are transferred, and the caller's buffer detached.
    return this.send({ kind: 'openSigningCertificate', bytes, password }, [bytes.buffer as ArrayBuffer]);
  }

  closeSigningCertificate(id: number): Promise<boolean> {
    return this.send({ kind: 'closeSigningCertificate', id });
  }

  signingRefusal(document: DocumentHandle): Promise<string | null> {
    return this.send({ kind: 'signingRefusal', document });
  }

  signToBytes(document: DocumentHandle, certificate: number, identityId: string, placement: SignaturePlacement): Promise<Uint8Array> {
    return this.send({ kind: 'sign', document, certificate, identityId, placement });
  }

  readSignatures(document: DocumentHandle, trusted: readonly Uint8Array[]): Promise<DocumentSignatures> {
    // Copied, not transferred: the trust list stays with the caller.
    return this.send({ kind: 'readSignatures', document, trusted });
  }

  describeCertificate(der: Uint8Array): Promise<CertificateInfo | null> {
    return this.send({ kind: 'describeCertificate', der });
  }

  extractionRefusal(document: DocumentHandle): Promise<string | null> {
    return this.send({ kind: 'extractionRefusal', document });
  }

  extractSourceIsSigned(document: DocumentHandle): Promise<boolean> {
    return this.send({ kind: 'extractSourceIsSigned', document });
  }

  extractPages(document: DocumentHandle, pages: readonly number[]): Promise<Uint8Array> {
    return this.send({ kind: 'extract', document, pages });
  }

  flattenRefusal(document: DocumentHandle): Promise<string | null> {
    return this.send({ kind: 'flattenRefusal', document });
  }

  flattenToBytes(document: DocumentHandle): Promise<FlattenedDocument> {
    return this.send({ kind: 'flatten', document });
  }

  planSplit(cuts: string, totalPages: number, documentName: string): Promise<SplitPart[]> {
    return this.send({ kind: 'planSplit', cuts, totalPages, documentName });
  }

  imagesToPdf(images: readonly Uint8Array[], options: ImagesToPdfOptions): Promise<ImagesToPdfResult> {
    // Like open: the images are transferred, and the caller's buffers detached.
    const buffers = [...new Set(images.map((image) => image.buffer as ArrayBuffer))];
    return this.send({ kind: 'imagesToPdf', images, pageSize: options.pageSize, margin: options.margin }, buffers);
  }

  imageExportFormats(): Promise<ImageExportFormat[]> {
    return this.send({ kind: 'imageExportFormats' });
  }

  parsePageSelection(input: string, totalPages: number): Promise<number[]> {
    return this.send({ kind: 'parsePageSelection', input, totalPages });
  }

  pageImageFileNames(
    documentName: string,
    pages: readonly number[],
    totalPages: number,
    format: ImageExportFormat,
  ): Promise<string[]> {
    return this.send({ kind: 'pageImageFileNames', documentName, pages, totalPages, format });
  }

  firstPageTooLargeToExport(document: DocumentHandle, pages: readonly number[], dpi: number): Promise<number | null> {
    return this.send({ kind: 'firstPageTooLargeToExport', document, pages, dpi });
  }

  openImageExport(document: DocumentHandle): Promise<ImageExport> {
    return this.send({ kind: 'openImageExport', document });
  }

  exportPageImage(
    exportHandle: ImageExportHandle,
    pageIndex: number,
    dpi: number,
    format: ImageExportFormat,
  ): Promise<Uint8Array> {
    return this.send({ kind: 'exportPageImage', export: exportHandle, pageIndex, dpi, format });
  }

  closeImageExport(exportHandle: ImageExportHandle): Promise<boolean> {
    return this.send({ kind: 'closeImageExport', export: exportHandle });
  }

  openPrintSnapshot(document: DocumentHandle): Promise<ImageExport> {
    return this.send({ kind: 'openPrintSnapshot', document });
  }

  /**
   * Stops the worker for good, freeing its memory (every open document goes
   * with it). Pending and later requests fail, as does a `ready` still
   * pending. For a host that unmounts the editor; calling it again does nothing.
   */
  terminate(): void {
    if (this.terminated) return;
    this.terminated = true;
    this.fail('the engine was terminated');
    this.port.terminate?.();
  }

  /** Marks the engine dead (e.g. the worker script failed to load). */
  fail(message: string): void {
    if (this.failure) return;
    this.failure = new Error(message);
    this.settleReady.reject(this.failure);
    for (const { reject } of this.pending.values()) reject(this.failure);
    this.pending.clear();
  }

  private send<K extends EngineRequest['kind']>(
    request: Extract<EngineRequest, { kind: K }>,
    transfer: Transferable[] = [],
  ): Promise<EngineResults[K]> {
    if (this.failure) return Promise.reject(this.failure);
    const id = this.nextId++;
    return new Promise<EngineResults[K]>((resolve, reject) => {
      this.pending.set(id, { resolve: resolve as (value: unknown) => void, reject });
      this.port.postMessage({ id, request }, transfer);
    });
  }

  private receive(message: WorkerMessage): void {
    switch (message.type) {
      case 'ready':
        this.settleReady.resolve();
        return;
      case 'fatal':
        this.fail(message.message);
        return;
      case 'result':
      case 'error': {
        const pending = this.pending.get(message.id);
        if (!pending) return;
        this.pending.delete(message.id);
        if (message.type === 'result') pending.resolve(message.value);
        else pending.reject(new EngineError(message.name, message.message, message.reason));
      }
    }
  }
}
