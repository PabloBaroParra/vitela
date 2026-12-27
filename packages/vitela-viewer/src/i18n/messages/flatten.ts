// The flatten feature's messages. The Linux shell's words where it has them.

import type { Translation } from '../translate';

export const en = {
  'flatten.dialogTitle': 'Flatten annotations into a copy',
  'flatten.detail': 'Saves a copy whose annotations are part of its pages. The open document stays as it is.',
  'flatten.kept':
    'Not flattened: links, form fields, attached files, redaction marks, hidden annotations and those that cannot be drawn. The text and replies of flattened comments are not in the copy.',
  'flatten.signed': 'This document is signed. Its signature will not verify in the copy.',
  'flatten.accept': 'Save copy',
  'flatten.flattening': 'Flattening annotations…',
  'flatten.failed': 'Could not flatten annotations: {reason}',
  'flatten.cancelled': 'Flattening cancelled. No file was written.',
  // The file's name, without `.pdf`.
  'flatten.fileName': '{stem}-flattened',
  'flatten.saved': {
    one: 'Saved {name}: {count} annotation flattened.',
    other: 'Saved {name}: {count} annotations flattened.',
  },
  'flatten.downloaded': {
    one: 'Downloaded {name}: {count} annotation flattened.',
    other: 'Downloaded {name}: {count} annotations flattened.',
  },
  'flatten.savedNone': 'There were no annotations to flatten. Saved {name}.',
  'flatten.downloadedNone': 'There were no annotations to flatten. Downloaded {name}.',
  'flatten.keptWithoutAppearance': {
    one: '{count} annotation that cannot be drawn was kept.',
    other: '{count} annotations that cannot be drawn were kept.',
  },
} as const;

export const es: Translation<typeof en> = {
  'flatten.dialogTitle': 'Aplanar anotaciones en una copia',
  'flatten.detail': 'Guarda una copia con las anotaciones integradas en sus páginas. El documento abierto se queda como está.',
  'flatten.kept':
    'No se aplanan: enlaces, campos de formulario, archivos adjuntos, marcas de censura, anotaciones ocultas y las que no se pueden dibujar. El texto y las respuestas de los comentarios aplanados no van en la copia.',
  'flatten.signed': 'Este documento está firmado. Su firma no será válida en la copia.',
  'flatten.accept': 'Guardar copia',
  'flatten.flattening': 'Aplanando las anotaciones…',
  'flatten.failed': 'No se pudieron aplanar las anotaciones: {reason}',
  'flatten.cancelled': 'Aplanado cancelado. No se escribió ningún archivo.',
  'flatten.fileName': '{stem}-aplanado',
  'flatten.saved': {
    one: 'Guardado {name}: {count} anotación aplanada.',
    other: 'Guardado {name}: {count} anotaciones aplanadas.',
  },
  'flatten.downloaded': {
    one: 'Se descargó {name}: {count} anotación aplanada.',
    other: 'Se descargó {name}: {count} anotaciones aplanadas.',
  },
  'flatten.savedNone': 'No había anotaciones que aplanar. Guardado {name}.',
  'flatten.downloadedNone': 'No había anotaciones que aplanar. Se descargó {name}.',
  'flatten.keptWithoutAppearance': {
    one: 'Se ha conservado {count} anotación que no se puede dibujar.',
    other: 'Se han conservado {count} anotaciones que no se pueden dibujar.',
  },
};
