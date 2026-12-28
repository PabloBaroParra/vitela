// The extract (Extract pages and Split) feature's messages.

import type { Translation } from '../translate';

export const en = {
  'extract.dialogTitle': 'Extract pages',
  'extract.pagesLabel': 'Pages to extract',
  'extract.accept': 'Extract',
  'extract.extracting': 'Extracting…',
  'extract.failed': 'These pages could not be extracted: {reason}',
  'extract.pageGone': 'Could not extract the page: it is no longer in the document.',
  'extract.pagesGone': 'Could not extract the pages: they are no longer there as they were selected.',
  'extract.rangeMissing': 'Type which pages to extract, for example 1-3,7.',
  'extract.rangeHint': { one: 'This document has {count} page.', other: 'This document has {count} pages.' },
  'extract.cancelled': 'Extract cancelled. No file was written.',
  'extract.saved': {
    one: 'Saved {name}: {count} page extracted to a new PDF.',
    other: 'Saved {name}: {count} pages extracted to a new PDF.',
  },
  'extract.downloaded': {
    one: 'Downloaded {name}: {count} page extracted to a new PDF.',
    other: 'Downloaded {name}: {count} pages extracted to a new PDF.',
  },
  'extract.signed': "The original document is signed, so the extracted PDF's signature no longer verifies.",
  'extract.splitTitle': 'Split PDF',
  'extract.splitLabel': 'Split after page',
  'extract.splitAccept': 'Split',
  'extract.splitting': 'Splitting…',
  'extract.splitStop': 'Cancel split',
  'extract.splitHint': {
    one: 'This document has {count} page. Each cut starts a new file.',
    other: 'This document has {count} pages. Each cut starts a new file.',
  },
  'extract.splitProgress': 'Writing part {index} of {total}…',
  'extract.splitDone': { one: 'Split into {count} PDF.', other: 'Split into {count} PDFs.' },
  'extract.splitSigned': 'The original document is signed, so the signature in each part no longer verifies.',
  'extract.splitCancelledNone': 'Split cancelled. No file was written.',
  'extract.splitCancelled': 'Split cancelled. {count} written.',
  'extract.splitPartFailed': 'Split stopped: {name} could not be made: {reason} {count} written.',
  'extract.splitWriteFailed': 'Split stopped: could not write {name}. {count} written.',
} as const;

export const es: Translation<typeof en> = {
  'extract.dialogTitle': 'Extraer páginas',
  'extract.pagesLabel': 'Páginas que extraer',
  'extract.accept': 'Extraer',
  'extract.extracting': 'Extrayendo…',
  'extract.failed': 'No se pudieron extraer estas páginas: {reason}',
  'extract.pageGone': 'No se pudo extraer la página: ya no está en el documento.',
  'extract.pagesGone': 'No se pudieron extraer las páginas: ya no están como se seleccionaron.',
  'extract.rangeMissing': 'Escribe qué páginas quieres extraer, por ejemplo 1-3,7.',
  'extract.rangeHint': { one: 'Este documento tiene {count} página.', other: 'Este documento tiene {count} páginas.' },
  'extract.cancelled': 'Extracción cancelada. No se escribió ningún archivo.',
  'extract.saved': {
    one: 'Guardado {name}: se extrajo {count} página a un PDF nuevo.',
    other: 'Guardado {name}: se extrajeron {count} páginas a un PDF nuevo.',
  },
  'extract.downloaded': {
    one: 'Se descargó {name}: se extrajo {count} página a un PDF nuevo.',
    other: 'Se descargó {name}: se extrajeron {count} páginas a un PDF nuevo.',
  },
  'extract.signed': 'El documento original está firmado, así que la firma del PDF extraído ya no es válida.',
  'extract.splitTitle': 'Dividir PDF',
  'extract.splitLabel': 'Dividir después de la página',
  'extract.splitAccept': 'Dividir',
  'extract.splitting': 'Dividiendo…',
  'extract.splitStop': 'Cancelar división',
  'extract.splitHint': {
    one: 'Este documento tiene {count} página. Cada corte empieza un archivo nuevo.',
    other: 'Este documento tiene {count} páginas. Cada corte empieza un archivo nuevo.',
  },
  'extract.splitProgress': 'Escribiendo la parte {index} de {total}…',
  'extract.splitDone': { one: 'PDF dividido en {count} archivo.', other: 'PDF dividido en {count} archivos.' },
  'extract.splitSigned': 'El documento original está firmado, así que la firma de cada parte ya no es válida.',
  'extract.splitCancelledNone': 'División cancelada. No se escribió ningún archivo.',
  'extract.splitCancelled': 'División cancelada. Archivos escritos: {count}.',
  'extract.splitPartFailed': 'División detenida: no se pudo crear {name}: {reason} Archivos escritos: {count}.',
  'extract.splitWriteFailed': 'División detenida: no se pudo escribir {name}. Archivos escritos: {count}.',
};
