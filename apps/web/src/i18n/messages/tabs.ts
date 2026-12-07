// The document tabs' messages (T-274). Spanish follows the Linux app's tab
// strip (apps/linux-gtk/locales/es.ftl, "Document tabs").

import type { Translation } from '@vitela/viewer';

export const en = {
  'tabs.strip': 'Open documents',
  'tabs.unsaved': '{name}, unsaved changes',
  'tabs.close': 'Close {name}',
  'tabs.open': 'Open another PDF',
  'tabs.openFailed': 'Could not open {name}: {reason}',
  'tabs.discardBody': 'This document has changes that are not saved. Closing it will discard them.',
} as const;

export const es: Translation<typeof en> = {
  'tabs.strip': 'Documentos abiertos',
  'tabs.unsaved': '{name}, cambios sin guardar',
  'tabs.close': 'Cerrar {name}',
  'tabs.open': 'Abrir otro PDF',
  'tabs.openFailed': 'No se pudo abrir {name}: {reason}',
  'tabs.discardBody': 'Este documento tiene cambios que no se han guardado. Si lo cierras, se descartarán.',
};
