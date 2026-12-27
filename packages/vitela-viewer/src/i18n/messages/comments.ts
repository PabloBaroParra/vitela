// The comments feature's messages.

import type { Translation } from '../translate';

export const en = {
  // Previous/Next annotation and the panel's toggle.
  'comments.navigationToolbar': 'Annotations',
  'comments.previous': 'Previous annotation',
  'comments.next': 'Next annotation',
  'comments.toggle': 'Comments',
  'comments.toggleFailed': 'Could not list the comments. Open Comments to try again.',
  'comments.place': '{label}, {index} of {total}',
  'comments.commentOnPage': 'Comment on page {page}',

  // The comments panel.
  'comments.panel': 'Comments',
  'comments.close': 'Close comments',
  'comments.loading': 'Loading comments…',
  'comments.none': 'This document has no comments.',
  'comments.page': 'Page {page}',
  'comments.readNoteLabel': 'Read note on page {page}: {excerpt}',
  'comments.readNote': 'Read note',
  'comments.failed': 'Could not list the comments: {reason}',
  'comments.retry': 'Try again',
  'comments.search': 'Search comments',
  'comments.authors': 'Filter by author',
  'comments.authorsPicked': 'Filter by author ({picked})',
  'comments.noAuthor': 'No author',
  'comments.shownCount': { one: '{shown} of {count} comment', other: '{shown} of {count} comments' },
  'comments.noMatch': 'No comments match.',
  'comments.clearFilter': 'Clear',
  'comments.clearFilterLabel': 'Clear search and filter',

  // Read note.
  'comments.noteTitle': 'Note on page {page}',
  'comments.noteField': 'Note',
} as const;

export const es: Translation<typeof en> = {
  'comments.navigationToolbar': 'Anotaciones',
  'comments.previous': 'Anotación anterior',
  'comments.next': 'Anotación siguiente',
  'comments.toggle': 'Comentarios',
  'comments.toggleFailed': 'No se pudieron listar los comentarios. Abre Comentarios para volver a intentarlo.',
  'comments.place': '{label}, {index} de {total}',
  'comments.commentOnPage': 'Comentario en la página {page}',

  'comments.panel': 'Comentarios',
  'comments.close': 'Cerrar comentarios',
  'comments.loading': 'Cargando comentarios…',
  'comments.none': 'Este documento no tiene comentarios.',
  'comments.page': 'Página {page}',
  'comments.readNoteLabel': 'Leer la nota de la página {page}: {excerpt}',
  'comments.readNote': 'Leer nota',
  'comments.failed': 'No se pudieron listar los comentarios: {reason}',
  'comments.retry': 'Reintentar',
  'comments.search': 'Buscar comentarios',
  'comments.authors': 'Filtrar por autor',
  'comments.authorsPicked': 'Filtrar por autor ({picked})',
  'comments.noAuthor': 'Sin autor',
  'comments.shownCount': { one: '{shown} de {count} comentario', other: '{shown} de {count} comentarios' },
  'comments.noMatch': 'Ningún comentario coincide.',
  'comments.clearFilter': 'Quitar',
  'comments.clearFilterLabel': 'Quitar la búsqueda y el filtro',

  'comments.noteTitle': 'Nota de la página {page}',
  'comments.noteField': 'Nota',
};
