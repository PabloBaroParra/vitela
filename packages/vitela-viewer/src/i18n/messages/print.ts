// The print feature's messages.

import type { Translation } from '../translate';

export const en = {
  'print.stop': 'Cancel print',
  'print.starting': 'Preparing to print…',
  'print.progress': 'Preparing page {page} of {total} for printing…',
  'print.cancelled': 'Print cancelled.',
  'print.noPages': 'This document has no pages to print.',
  'print.notPermitted': 'This document does not permit printing.',
  'print.pageTooLarge': 'Page {page} is too large to print.',
  'print.pageFailed': 'Could not prepare page {page} for printing: {reason}',
  'print.notAnImage': 'The page was not drawn as an image.',
  'print.failed': 'Could not print: {reason}',
} as const;

export const es: Translation<typeof en> = {
  'print.stop': 'Cancelar impresión',
  'print.starting': 'Preparando la impresión…',
  'print.progress': 'Preparando la página {page} de {total} para imprimir…',
  'print.cancelled': 'Impresión cancelada.',
  'print.noPages': 'Este documento no tiene páginas que imprimir.',
  'print.notPermitted': 'Este documento no permite imprimirlo.',
  'print.pageTooLarge': 'La página {page} es demasiado grande para imprimirla.',
  'print.pageFailed': 'No se pudo preparar la página {page} para imprimirla: {reason}',
  'print.notAnImage': 'La página no se generó como una imagen.',
  'print.failed': 'No se pudo imprimir: {reason}',
};
