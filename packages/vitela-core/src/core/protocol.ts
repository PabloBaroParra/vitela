// The message protocol between the UI thread and the engine worker (worker/).
// createEngine.ts sends the one init message; core/client.ts sends requests
// and receives replies. Both sides import only these types, so neither
// depends on how the other is implemented.

import type {
  Annotation,
  Comment,
  CommentThread,
  CompressedDocument,
  CompressPreset,
  CompressRefusal,
  DocumentHandle,
  DocumentProperties,
  WatermarkDefaults,
  PageContent,
  TextBlock,
  TextRunStyle,
  TextRunLookState,
  FontProgram,
  ImageExport,
  ImageExportFormat,
  ImageExportHandle,
  Edit,
  EditedDocument,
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
  RenderedPage,
  RenderPageOptions,
  SearchHit,
  SearchOptions,
  SplitPart,
  ImagePageSize,
  ImageMargin,
  ImagesToPdfResult,
  TextSelection,
  ContentClip,
  ContentMembers,
  RestackOffer,
  TextFormat,
  TextOffer,
  TransformOffer,
  CropOffer,
  SignaturePlacement,
  SigningCertificate,
  CertificateInfo,
  DocumentSignatures,
} from './types.js';

export type EngineRequest =
  | { readonly kind: 'open'; readonly bytes: Uint8Array; readonly password?: string }
  | {
      readonly kind: 'renderPage';
      readonly document: DocumentHandle;
      readonly pageIndex: number;
      readonly dpi: number;
      readonly options?: RenderPageOptions;
    }
  | { readonly kind: 'close'; readonly document: DocumentHandle }
  | { readonly kind: 'save'; readonly document: DocumentHandle; readonly invalidateSignatures: boolean }
  | { readonly kind: 'holdsEncryptedContent'; readonly document: DocumentHandle }
  | { readonly kind: 'applyEdit'; readonly document: DocumentHandle; readonly edit: Edit }
  | { readonly kind: 'undo'; readonly document: DocumentHandle }
  | { readonly kind: 'redo'; readonly document: DocumentHandle }
  | { readonly kind: 'prepareImport'; readonly bytes: Uint8Array; readonly password?: string }
  | { readonly kind: 'discardImport'; readonly id: number }
  | {
      readonly kind: 'importPrepared';
      readonly document: DocumentHandle;
      readonly ids: readonly number[];
      readonly index: number;
    }
  | { readonly kind: 'duplicatePages'; readonly document: DocumentHandle; readonly from: number; readonly count: number }
  | { readonly kind: 'search'; readonly document: DocumentHandle; readonly query: string; readonly options?: SearchOptions }
  | {
      readonly kind: 'selectText';
      readonly document: DocumentHandle;
      readonly pageIndex: number;
      readonly anchor: PagePoint;
      readonly focus: PagePoint;
    }
  | {
      readonly kind: 'selectWord';
      readonly document: DocumentHandle;
      readonly pageIndex: number;
      readonly point: PagePoint;
    }
  | { readonly kind: 'annotations'; readonly document: DocumentHandle }
  | { readonly kind: 'comments'; readonly document: DocumentHandle }
  | { readonly kind: 'commentThreads'; readonly document: DocumentHandle }
  | { readonly kind: 'formFields'; readonly document: DocumentHandle }
  | {
      readonly kind: 'freeTextLayout';
      readonly contents: string;
      readonly widthPt: number;
      readonly heightPt: number;
      readonly style?: Partial<FreeTextStyle>;
    }
  | {
      readonly kind: 'stampPlacement';
      readonly document: DocumentHandle;
      readonly pageIndex: number;
      readonly image: Uint8Array;
      readonly anchor: PagePoint;
    }
  | { readonly kind: 'compressPresets' }
  | { readonly kind: 'compressionRefusal'; readonly document: DocumentHandle }
  | { readonly kind: 'compressionInvalidatesSignatures'; readonly document: DocumentHandle }
  | {
      readonly kind: 'saveCompressed';
      readonly document: DocumentHandle;
      readonly preset: CompressPreset;
      readonly invalidateSignatures: boolean;
    }
  | { readonly kind: 'documentProperties'; readonly document: DocumentHandle }
  | { readonly kind: 'metadataRefusal'; readonly document: DocumentHandle }
  | { readonly kind: 'contentEditingRefusal'; readonly document: DocumentHandle }
  | { readonly kind: 'formFieldEditingRefusal'; readonly document: DocumentHandle }
  | { readonly kind: 'readPageContent'; readonly document: DocumentHandle; readonly pageIndex: number }
  | { readonly kind: 'readTextBlocks'; readonly document: DocumentHandle; readonly pageIndex: number }
  | { readonly kind: 'readParagraphBlocks'; readonly document: DocumentHandle; readonly pageIndex: number }
  | {
      readonly kind: 'textRunStyle';
      readonly document: DocumentHandle;
      readonly pageIndex: number;
      readonly runId: number;
    }
  | { readonly kind: 'pageFontFamilies'; readonly document: DocumentHandle; readonly pageIndex: number }
  | { readonly kind: 'contentBaseGeneration'; readonly document: DocumentHandle }
  | {
      readonly kind: 'textRunLook';
      readonly document: DocumentHandle;
      readonly pageIndex: number;
      readonly runId: number;
    }
  | {
      readonly kind: 'textRunFontProgram';
      readonly document: DocumentHandle;
      readonly pageIndex: number;
      readonly runId: number;
    }
  | {
      readonly kind: 'textOffer';
      readonly document: DocumentHandle;
      readonly pageIndex: number;
      readonly runIds: readonly number[];
    }
  | {
      readonly kind: 'copyTextFormat';
      readonly document: DocumentHandle;
      readonly pageIndex: number;
      readonly runIds: readonly number[];
    }
  | {
      readonly kind: 'restackOffer';
      readonly document: DocumentHandle;
      readonly pageIndex: number;
      readonly members: ContentMembers;
    }
  | {
      readonly kind: 'transformOffer';
      readonly document: DocumentHandle;
      readonly pageIndex: number;
      readonly members: ContentMembers;
    }
  | {
      readonly kind: 'cropOffer';
      readonly document: DocumentHandle;
      readonly pageIndex: number;
      readonly imageId: number;
    }
  | {
      readonly kind: 'renderUncropped';
      readonly document: DocumentHandle;
      readonly pageIndex: number;
      readonly imageId: number;
      readonly dpi: number;
      readonly options?: RenderPageOptions;
    }
  | {
      readonly kind: 'checkImageReplacement';
      readonly document: DocumentHandle;
      readonly pageIndex: number;
      readonly imageId: number;
    }
  | {
      readonly kind: 'copyContentSelection';
      readonly document: DocumentHandle;
      readonly pageIndex: number;
      readonly members: ContentMembers;
      readonly forCut: boolean;
    }
  | { readonly kind: 'watermarkDefaults' }
  | { readonly kind: 'watermarkRefusal'; readonly document: DocumentHandle }
  | { readonly kind: 'protectionRefusal'; readonly document: DocumentHandle }
  | { readonly kind: 'protectionInvalidatesSignatures'; readonly document: DocumentHandle }
  | {
      readonly kind: 'protect';
      readonly document: DocumentHandle;
      readonly openPassword: string;
      readonly permissionsPassword: string;
      readonly invalidateSignatures: boolean;
    }
  | { readonly kind: 'unprotectionNeedsPermissionsPassword'; readonly document: DocumentHandle }
  | { readonly kind: 'unprotectionInvalidatesSignatures'; readonly document: DocumentHandle }
  | {
      readonly kind: 'unprotect';
      readonly document: DocumentHandle;
      readonly permissionsPassword: string | null;
      readonly invalidateSignatures: boolean;
    }
  | { readonly kind: 'openSigningCertificate'; readonly bytes: Uint8Array; readonly password: string }
  | { readonly kind: 'closeSigningCertificate'; readonly id: number }
  | { readonly kind: 'signingRefusal'; readonly document: DocumentHandle }
  | {
      readonly kind: 'sign';
      readonly document: DocumentHandle;
      readonly certificate: number;
      readonly identityId: string;
      readonly placement: SignaturePlacement;
    }
  | { readonly kind: 'readSignatures'; readonly document: DocumentHandle; readonly trusted: readonly Uint8Array[] }
  | { readonly kind: 'describeCertificate'; readonly der: Uint8Array }
  | { readonly kind: 'extractionRefusal'; readonly document: DocumentHandle }
  | { readonly kind: 'extractSourceIsSigned'; readonly document: DocumentHandle }
  | { readonly kind: 'extract'; readonly document: DocumentHandle; readonly pages: readonly number[] }
  | { readonly kind: 'flattenRefusal'; readonly document: DocumentHandle }
  | { readonly kind: 'flatten'; readonly document: DocumentHandle }
  | { readonly kind: 'planSplit'; readonly cuts: string; readonly totalPages: number; readonly documentName: string }
  | {
      readonly kind: 'imagesToPdf';
      readonly images: readonly Uint8Array[];
      readonly pageSize: ImagePageSize;
      readonly margin: ImageMargin;
    }
  | { readonly kind: 'imageExportFormats' }
  | { readonly kind: 'parsePageSelection'; readonly input: string; readonly totalPages: number }
  | {
      readonly kind: 'pageImageFileNames';
      readonly documentName: string;
      readonly pages: readonly number[];
      readonly totalPages: number;
      readonly format: ImageExportFormat;
    }
  | {
      readonly kind: 'firstPageTooLargeToExport';
      readonly document: DocumentHandle;
      readonly pages: readonly number[];
      readonly dpi: number;
    }
  | { readonly kind: 'openImageExport'; readonly document: DocumentHandle }
  | {
      readonly kind: 'exportPageImage';
      readonly export: ImageExportHandle;
      readonly pageIndex: number;
      readonly dpi: number;
      readonly format: ImageExportFormat;
    }
  | { readonly kind: 'closeImageExport'; readonly export: ImageExportHandle }
  | { readonly kind: 'openPrintSnapshot'; readonly document: DocumentHandle };

export interface EngineResults {
  open: OpenedDocument;
  renderPage: RenderedPage;
  close: void;
  save: Uint8Array;
  holdsEncryptedContent: boolean;
  applyEdit: EditedDocument;
  undo: EditedDocument;
  redo: EditedDocument;
  prepareImport: PreparedImport;
  discardImport: void;
  importPrepared: ImportedDocument;
  duplicatePages: DuplicatedDocument;
  search: SearchHit[];
  selectText: TextSelection;
  selectWord: TextSelection;
  annotations: Annotation[];
  comments: Comment[];
  commentThreads: CommentThread[];
  formFields: FormField[];
  freeTextLayout: FreeTextLayout;
  stampPlacement: PageRect;
  compressPresets: CompressPreset[];
  compressionRefusal: CompressRefusal | null;
  compressionInvalidatesSignatures: boolean;
  saveCompressed: CompressedDocument;
  documentProperties: DocumentProperties;
  metadataRefusal: string | null;
  contentEditingRefusal: string | null;
  formFieldEditingRefusal: string | null;
  readPageContent: PageContent;
  readTextBlocks: TextBlock[];
  readParagraphBlocks: TextBlock[];
  textRunStyle: TextRunStyle | null;
  pageFontFamilies: Record<string, string>;
  contentBaseGeneration: number;
  textRunLook: TextRunLookState | null;
  textOffer: TextOffer | null;
  copyTextFormat: TextFormat;
  restackOffer: RestackOffer | null;
  transformOffer: TransformOffer;
  cropOffer: CropOffer;
  renderUncropped: RenderedPage;
  textRunFontProgram: FontProgram | null;
  checkImageReplacement: void;
  copyContentSelection: ContentClip;
  watermarkDefaults: WatermarkDefaults;
  watermarkRefusal: string | null;
  protectionRefusal: string | null;
  protectionInvalidatesSignatures: boolean;
  protect: Uint8Array;
  unprotectionNeedsPermissionsPassword: boolean;
  unprotectionInvalidatesSignatures: boolean;
  unprotect: Uint8Array;
  openSigningCertificate: SigningCertificate;
  closeSigningCertificate: boolean;
  signingRefusal: string | null;
  sign: Uint8Array;
  readSignatures: DocumentSignatures;
  describeCertificate: CertificateInfo | null;
  imageExportFormats: ImageExportFormat[];
  parsePageSelection: number[];
  pageImageFileNames: string[];
  firstPageTooLargeToExport: number | null;
  openImageExport: ImageExport;
  exportPageImage: Uint8Array;
  closeImageExport: boolean;
  openPrintSnapshot: ImageExport;
  extractionRefusal: string | null;
  extractSourceIsSigned: boolean;
  extract: Uint8Array;
  flattenRefusal: string | null;
  flatten: FlattenedDocument;
  planSplit: SplitPart[];
  imagesToPdf: ImagesToPdfResult;
}

/** UI -> worker. `id` correlates the reply. */
export interface RequestEnvelope {
  readonly id: number;
  readonly request: EngineRequest;
}

/**
 * UI -> worker, once, before the engine loads: where to fetch the WASM from.
 * Without `assetBaseUrl` the worker uses the copies bundled next to it.
 * Requests sent before it wait until the engine has loaded.
 */
export interface InitMessage {
  readonly type: 'init';
  /**
   * An absolute directory URL serving pdf_wasm_bg.wasm, pdfium.js and
   * pdfium.wasm. Those files must be byte-identical to this package's.
   */
  readonly assetBaseUrl?: string;
  /** Per-file fetch timeout in milliseconds (default 60000). */
  readonly loadTimeoutMs?: number;
}

/** Everything the UI sends: the init message, then requests. */
export type ClientMessage = InitMessage | RequestEnvelope;

/** Worker -> UI. */
export type WorkerMessage =
  | { readonly type: 'ready' }
  | { readonly type: 'fatal'; readonly message: string }
  | { readonly type: 'result'; readonly id: number; readonly value: EngineResults[keyof EngineResults] }
  | {
      readonly type: 'error';
      readonly id: number;
      /** The failure's kind — the core's `Error.name`, e.g. `WrongPassword`. */
      readonly name: string;
      readonly message: string;
      /** Why, by the core's own name, where the kind does not say it (`EngineError.reason`). */
      readonly reason?: string;
    };

/** The slice of `Worker` / `DedicatedWorkerGlobalScope` both ends talk through. */
export interface MessagePortLike<In, Out> {
  postMessage(message: Out, transfer?: Transferable[]): void;
  addEventListener(type: 'message', listener: (event: MessageEvent<In>) => void): void;
  /** Stops the other end for good (a `Worker` has it; the worker's own scope does not). */
  terminate?(): void;
}
