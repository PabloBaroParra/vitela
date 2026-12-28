// The right-click menu of a page in the viewer. What it shares with Organize
// (the refusals, what a copy lacks) is in organize.ts.

import type { Translation } from '../translate';

export const en = {
  'pageMenu.label': 'Page {page} actions',
  'pageMenu.insertBefore': 'Insert blank page before',
  'pageMenu.insertAfter': 'Insert blank page after',
  'pageMenu.duplicate': 'Duplicate page',
  'pageMenu.extract': 'Extract page…',
  'pageMenu.rotateLeft': 'Rotate page left',
  'pageMenu.rotateRight': 'Rotate page right',
  'pageMenu.delete': 'Delete page',
  'pageMenu.organize': 'Organize pages',
  'pageMenu.lastPage': 'A document needs at least one page.',
  'pageMenu.gone': 'That page is no longer in the document.',
  'pageMenu.rotated': 'Page {page} rotated.',
  'pageMenu.deleted': 'Page {page} deleted.',
  'pageMenu.insertedBefore': 'Blank page inserted before page {page}.',
  'pageMenu.insertedAfter': 'Blank page inserted after page {page}.',
  'pageMenu.duplicated': 'Page {page} duplicated.',
} as const;

export const es: Translation<typeof en> = {
  'pageMenu.label': 'Acciones de la página {page}',
  'pageMenu.insertBefore': 'Insertar página en blanco antes',
  'pageMenu.insertAfter': 'Insertar página en blanco después',
  'pageMenu.duplicate': 'Duplicar página',
  'pageMenu.extract': 'Extraer página…',
  'pageMenu.rotateLeft': 'Girar la página a la izquierda',
  'pageMenu.rotateRight': 'Girar la página a la derecha',
  'pageMenu.delete': 'Eliminar página',
  'pageMenu.organize': 'Organizar páginas',
  'pageMenu.lastPage': 'Un documento necesita al menos una página.',
  'pageMenu.gone': 'Esa página ya no está en el documento.',
  'pageMenu.rotated': 'Página {page} girada.',
  'pageMenu.deleted': 'Página {page} eliminada.',
  'pageMenu.insertedBefore': 'Página en blanco insertada antes de la página {page}.',
  'pageMenu.insertedAfter': 'Página en blanco insertada después de la página {page}.',
  'pageMenu.duplicated': 'Página {page} duplicada.',
};
