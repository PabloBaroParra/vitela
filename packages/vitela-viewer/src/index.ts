// Public entry of @vitela/viewer: the editor UI on top of @vitela/core.
//
// For a host page: `<VitelaViewer>` (React) or `mountViewer` (no React of
// its own). `DocumentWorkspace`, `useEngineStatus` and `StatusLine` are the
// lower-level pieces apps/web builds its own shell from (its landing page and
// tool routes around the editor).

export { VitelaViewer, type VitelaViewerHandle, type VitelaViewerProps, type ViewerEngine } from './embed/VitelaViewer';
export { mountViewer, type MountedViewer, type MountViewerOptions } from './embed/mountViewer';
export type { ViewerSource } from './embed/source';
export type { PdfSource, RecoveredDocument } from './features/document/useDocument';
export type { SaveCallback } from './features/save/callbackDelivery';
export {
  DocumentWorkspace,
  type AbandonedOpen,
  type DocumentScreen,
  type OpenedFile,
  type WorkspaceHandle,
  type WorkspaceSnapshot,
} from './features/document/DocumentWorkspace';
export { EditorSession } from './features/document/EditorSession';
export { DEFAULT_MODE, EDITOR_MODES, isEditorMode, MODE_ICONS, type EditorMode } from './features/document/modes';
export { isTextField } from './features/document/historyKeys';
export { LayoutStorageContext, type LayoutStorage } from './features/viewer/useSideColumns';
export { FilePicker } from './ui/FilePicker';
export { useFileDrop } from './features/document/useFileDrop';
export type { EditorScope } from './features/document/editorScope';
export { canPickWithHandle, pickPdfWithHandle } from './platform/fileHandle';
export type { WritableFileHandle } from './platform/fileHandle';
export type { FileStamp } from './platform/fileStamp';
export type { EventScope } from './features/document/editorScope';
export { useEngineStatus, type EngineStatus } from './engine/useEngineStatus';
export {
  memoryTrustStorage,
  SignatureTrustProvider,
  type StoredCertificate,
  type TrustedCertificate,
  type TrustedCertificateStorage,
} from './features/signatures/trustStore';
export { StatusLine } from './ui/StatusLine';
export { Icon, type IconName } from './ui/Icon';
export { WarningDialog } from './features/save/WarningDialog';
export { detectLocale, resolveLocale, LOCALES, type Locale } from './i18n/locale';
export { LocaleProvider, useLocale, useTranslator } from './i18n/LocaleContext';
export {
  createTranslator,
  paramsOf,
  type Catalog,
  type Catalogs,
  type Message,
  type Plural,
  type Translate,
  type Translation,
} from './i18n/translate';
