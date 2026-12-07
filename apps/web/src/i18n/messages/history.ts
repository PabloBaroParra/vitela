// The browser history's messages: the question Back asks before it closes a
// document with unsaved edits (T-273). Spanish follows the Linux app's
// unsaved-changes prompt (apps/linux-gtk/locales/es.ftl).

import type { Translation } from '@vitela/viewer';

export const en = {
  'history.discardTitle': 'Discard changes?',
  'history.discardBody': 'This document has changes that are not saved. Leaving it will discard them.',
  'history.discardHint': 'To keep them, choose Keep editing and save the document first.',
  'history.keepEditing': 'Keep editing',
  'history.discard': 'Discard',
} as const;

export const es: Translation<typeof en> = {
  'history.discardTitle': '¿Descartar los cambios?',
  'history.discardBody': 'Este documento tiene cambios que no se han guardado. Si lo dejas, se descartarán.',
  'history.discardHint': 'Para conservarlos, elige Seguir editando y guarda antes el documento.',
  'history.keepEditing': 'Seguir editando',
  'history.discard': 'Descartar',
};
