// The app's pwa messages: the banner offering the installed update.

import type { Translation } from '@vitela/viewer';

export const en = {
  'pwa.updateReady': 'A new version of Vitela is ready.',
  'pwa.updateHeld': 'A new version of Vitela is ready. Save your changes to reload into it.',
  'pwa.updateBlocked':
    'A new version of Vitela is ready. Another Vitela tab has unsaved changes: save them there, then reload.',
  'pwa.reload': 'Reload',
} as const;

export const es: Translation<typeof en> = {
  'pwa.updateReady': 'Hay una versión nueva de Vitela lista.',
  'pwa.updateHeld': 'Hay una versión nueva de Vitela lista. Guarda tus cambios para recargar con ella.',
  'pwa.updateBlocked':
    'Hay una versión nueva de Vitela lista. Otra pestaña de Vitela tiene cambios sin guardar: guárdalos allí y luego recarga.',
  'pwa.reload': 'Recargar',
};
