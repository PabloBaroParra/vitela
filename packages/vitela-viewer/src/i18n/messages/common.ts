// Words many features share: dialog buttons and the engine's own status.

import type { Translation } from '../translate';

export const en = {
  'common.cancel': 'Cancel',
  'common.close': 'Close',
  'common.ok': 'OK',
  'common.apply': 'Apply',
  'common.engineLoading': 'Loading the PDF engine…',
  'common.engineFailed': 'The PDF engine failed to load: {reason}',
} as const;

export const es: Translation<typeof en> = {
  'common.cancel': 'Cancelar',
  'common.close': 'Cerrar',
  'common.ok': 'Aceptar',
  'common.apply': 'Aplicar',
  'common.engineLoading': 'Cargando el motor PDF…',
  'common.engineFailed': 'No se pudo cargar el motor PDF: {reason}',
};
