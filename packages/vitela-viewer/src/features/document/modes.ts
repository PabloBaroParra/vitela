// The editor's modes: what the desktop shells' mode bar offers for an open
// document (apps/linux-gtk/src/app/mode_bar.rs), minus Home, which is the
// host's. Each mode picks what the tools panel beside the pages holds; the
// pages themselves are the same in every mode but Organize, which has a
// screen of its own.
//
// - Edit: the "Edit content" mode (retype, move, restyle, replace).
// - Annotate: markup over the text, the drawing tools, comments and the
//   steps between annotations. The editor's landing mode, as on desktop.
// - Organize: the page grid (reorder, rotate, delete, insert, extract, split).
// - Sign: a drawn signature, signing with a certificate, the signatures
//   panel and the form fields (fill and place), the desktop's "Fill & Sign".
// - Protect: the tools that write a copy or change the whole document:
//   protect with a password, compress, flatten the annotations, watermark,
//   export images, print and the document properties.

import type { IconName } from '../../ui/Icon';

export type EditorMode = 'edit' | 'annotate' | 'organize' | 'sign' | 'protect';

/** Bar order, as on desktop. */
export const EDITOR_MODES: readonly EditorMode[] = ['edit', 'annotate', 'organize', 'sign', 'protect'];

/** The mode a document lands in when nothing else says. */
export const DEFAULT_MODE: EditorMode = 'annotate';

export const MODE_ICONS: Readonly<Record<EditorMode, IconName>> = {
  edit: 'edit',
  annotate: 'annotate',
  organize: 'organize',
  sign: 'sign',
  protect: 'protect',
};

/** The message key of each mode's name. */
export const MODE_LABELS = {
  edit: 'document.modeEdit',
  annotate: 'document.modeAnnotate',
  organize: 'document.modeOrganize',
  sign: 'document.modeSign',
  protect: 'document.modeProtect',
} as const satisfies Readonly<Record<EditorMode, string>>;

export function isEditorMode(value: unknown): value is EditorMode {
  return typeof value === 'string' && (EDITOR_MODES as readonly string[]).includes(value);
}
