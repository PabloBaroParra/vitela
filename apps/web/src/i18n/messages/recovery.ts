// Recovering unsaved work after the app closed unexpectedly (T-275). Spanish
// wording follows the Linux app's crash recovery (apps/linux-gtk/locales/es.ftl,
// `recovery-*`).

import type { Translation } from '@vitela/viewer';

export const en = {
  'recovery.title': 'Recover unsaved work',
  'recovery.lead':
    'Vitela closed unexpectedly while these documents had unsaved changes. A copy of each was kept on this device. Recover one to open it with its changes, then save it to keep them.',
  'recovery.recover': 'Recover',
  'recovery.recoverName': 'Recover {name}',
  'recovery.discard': 'Discard',
  'recovery.discardName': 'Discard the recovered copy of {name}',
  'recovery.pages': { one: '{count} page', other: '{count} pages' },
  'recovery.savedToday': 'Copy saved today, {time}',
  'recovery.savedYesterday': 'Copy saved yesterday, {time}',
  'recovery.savedOn': 'Copy saved {date}',
  'recovery.taken': 'The copy of {name} was already recovered in another window.',
  'recovery.unreadable': 'The recovered copy of {name} could not be read. It was kept for the next start.',
  'recovery.storageFull':
    'Autosave is unavailable: there is not enough storage on this device for a copy of the unsaved changes. Save your work to keep it.',
  'recovery.storageFailed':
    'Autosave is unavailable: unsaved changes cannot be kept on this device. Save your work to keep it.',
} as const;

export const es: Translation<typeof en> = {
  'recovery.title': 'Recuperar el trabajo sin guardar',
  'recovery.lead':
    'Vitela se cerró inesperadamente mientras estos documentos tenían cambios sin guardar. Se conservó una copia de cada uno en este dispositivo. Recupera uno para abrirlo con sus cambios y guárdalo para conservarlos.',
  'recovery.recover': 'Recuperar',
  'recovery.recoverName': 'Recuperar {name}',
  'recovery.discard': 'Descartar',
  'recovery.discardName': 'Descartar la copia recuperada de {name}',
  'recovery.pages': { one: '{count} página', other: '{count} páginas' },
  'recovery.savedToday': 'Copia guardada hoy, {time}',
  'recovery.savedYesterday': 'Copia guardada ayer, {time}',
  'recovery.savedOn': 'Copia guardada el {date}',
  'recovery.taken': 'La copia de {name} ya se recuperó en otra ventana.',
  'recovery.unreadable': 'La copia recuperada de {name} no se pudo leer. Se ha conservado para el próximo inicio.',
  'recovery.storageFull':
    'El guardado automático no está disponible: no hay espacio suficiente en este dispositivo para una copia de los cambios sin guardar. Guarda tu trabajo para conservarlo.',
  'recovery.storageFailed':
    'El guardado automático no está disponible: los cambios sin guardar no se pueden conservar en este dispositivo. Guarda tu trabajo para conservarlo.',
};
