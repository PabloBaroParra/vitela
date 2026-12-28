// The text feature's messages.

import type { Translation } from '../translate';

export const en = {
  'text.toolbar': 'Text',
  'text.find': 'Find in document',
  'text.findPlaceholder': 'Find',
  'text.matchCase': 'Match case',
  'text.previousMatch': 'Previous match',
  'text.nextMatch': 'Next match',
  'text.results': 'Search results',
  'text.copy': 'Copy',
  'text.copied': 'Copied',
  'text.copyFailed': 'Could not copy to the clipboard',
  'text.markupGroup': 'Mark up the selection',
  'text.selectionToolbar': 'Selection actions',
  'text.highlight': 'Highlight',
  'text.underline': 'Underline',
  'text.strikeout': 'Strikeout',
  'text.textBlocked': 'This PDF does not allow copying its text, so search and text selection are turned off.',
  'text.markupBlocked': 'This PDF does not allow annotations, so Highlight, Underline and Strikeout are turned off.',
} as const;

export const es: Translation<typeof en> = {
  'text.toolbar': 'Texto',
  'text.find': 'Buscar en el documento',
  'text.findPlaceholder': 'Buscar',
  'text.matchCase': 'Distinguir mayúsculas',
  'text.previousMatch': 'Coincidencia anterior',
  'text.nextMatch': 'Coincidencia siguiente',
  'text.results': 'Resultados de la búsqueda',
  'text.copy': 'Copiar',
  'text.copied': 'Copiado',
  'text.copyFailed': 'No se pudo copiar al portapapeles',
  'text.markupGroup': 'Marcar la selección',
  'text.selectionToolbar': 'Acciones de la selección',
  'text.highlight': 'Resaltar',
  'text.underline': 'Subrayar',
  'text.strikeout': 'Tachar',
  'text.textBlocked': 'Este PDF no permite copiar su texto, así que la búsqueda y la selección de texto están desactivadas.',
  'text.markupBlocked': 'Este PDF no permite anotaciones, así que Resaltar, Subrayar y Tachar están desactivados.',
};
