// The properties feature's messages.

import type { Translation } from '../translate';

export const en = {
  'properties.dialogTitle': 'Document properties',
  'properties.title': 'Title',
  'properties.author': 'Author',
  'properties.subject': 'Subject',
  'properties.keywords': 'Keywords',
  'properties.creator': 'Creator',
  'properties.producer': 'Producer',
  'properties.applying': 'Applying…',
  'properties.updated': 'Document properties updated. Changes are pending save.',
  'properties.readFailed': 'Could not read the document properties: {reason}',
} as const;

export const es: Translation<typeof en> = {
  'properties.dialogTitle': 'Propiedades del documento',
  'properties.title': 'Título',
  'properties.author': 'Autor',
  'properties.subject': 'Asunto',
  'properties.keywords': 'Palabras clave',
  'properties.creator': 'Creador',
  'properties.producer': 'Productor',
  'properties.applying': 'Aplicando…',
  'properties.updated': 'Propiedades del documento actualizadas. Los cambios están pendientes de guardar.',
  'properties.readFailed': 'No se pudieron leer las propiedades del documento: {reason}',
};
