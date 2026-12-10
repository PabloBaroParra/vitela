// The app shell's messages: the engine's status.

import type { Translation } from '@vitela/viewer';

export const en = {
  'shell.engineLoading': 'Loading the PDF engine…',
  'shell.engineFailed': 'The PDF engine failed to load: {reason}',
} as const;

export const es: Translation<typeof en> = {
  'shell.engineLoading': 'Cargando el motor PDF…',
  'shell.engineFailed': 'No se pudo cargar el motor PDF: {reason}',
};
