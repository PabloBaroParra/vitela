// The compress feature's messages.

import type { Translation } from '../translate';

export const en = {
  'compress.compressing': 'Compressing…',
  'compress.failed': 'Could not compress {name}: {reason}',
  'compress.dialogTitle': 'Compress PDF',
  'compress.detail': 'Writes a smaller copy. The open document stays as it is.',
  'compress.legend': 'Compression',
  'compress.signed':
    "This document is signed. Compressing rewrites the file, so the compressed copy's digital signature will no longer verify.",
  'compress.accept': 'Compress',
  'compress.acceptAnyway': 'Compress anyway',
  'compress.presetLossless': 'Lossless',
  'compress.presetLosslessDetail': 'Repack the file only. Every page renders exactly as it does now.',
  'compress.presetBalanced': 'Balanced',
  'compress.presetBalancedDetail':
    'Also bring images down to 150 DPI. Visibly unchanged on screen, materially smaller on disk.',
  'compress.presetSmall': 'Small',
  'compress.presetSmallDetail':
    'Also bring images down to 96 DPI. For when the file has to fit through something and the pixels matter less than that.',
  'compress.sizeMegabytes': '{whole}.{tenth} MB',
  'compress.sizeKilobytes': '{size} kB',
  'compress.sizeBytes': { one: '{count} byte', other: '{count} bytes' },
  'compress.reduced': '{before} uncompressed → {after} compressed ({percent}% smaller). {delivered}',
  'compress.noGain':
    'Nothing to gain: this document compresses to the same {size} an uncompressed save writes, so no file was written.',
  'compress.refusals': '{text} Not everything could be done: {reasons}.',
  'compress.saved': 'Saved {name}.',
  'compress.downloaded': 'Downloaded {name}.',
  'compress.notWritten': 'No file was written.',
} as const;

export const es: Translation<typeof en> = {
  'compress.compressing': 'Comprimiendo…',
  'compress.failed': 'No se pudo comprimir {name}: {reason}',
  'compress.dialogTitle': 'Comprimir PDF',
  'compress.detail': 'Se escribe una copia más pequeña. El documento abierto se queda como está.',
  'compress.legend': 'Compresión',
  'compress.signed':
    'Este documento está firmado. Al comprimirlo se reescribe el archivo, así que la firma digital de la copia comprimida dejará de ser válida.',
  'compress.accept': 'Comprimir',
  'compress.acceptAnyway': 'Comprimir de todos modos',
  'compress.presetLossless': 'Sin pérdida',
  'compress.presetLosslessDetail': 'Solo reorganiza el archivo. Todas las páginas se ven exactamente igual que ahora.',
  'compress.presetBalanced': 'Equilibrado',
  'compress.presetBalancedDetail':
    'Además, reduce las imágenes a 150 DPI. En pantalla no se aprecia la diferencia y en el disco ocupa bastante menos.',
  'compress.presetSmall': 'Pequeño',
  'compress.presetSmallDetail':
    'Además, reduce las imágenes a 96 DPI. Para cuando el archivo tiene que caber en algún sitio y los píxeles importan menos que eso.',
  'compress.sizeMegabytes': '{whole},{tenth} MB',
  'compress.sizeKilobytes': '{size} kB',
  'compress.sizeBytes': { one: '{count} byte', other: '{count} bytes' },
  'compress.reduced': '{before} sin comprimir → {after} comprimido ({percent} % menos). {delivered}',
  'compress.noGain':
    'No hay nada que ganar: comprimido, este documento ocupa los mismos {size} que al guardarlo sin comprimir, así que no se ha escrito ningún archivo.',
  'compress.refusals': '{text} No se pudo hacer todo: {reasons}.',
  'compress.saved': 'Guardado {name}.',
  'compress.downloaded': 'Se descargó {name}.',
  'compress.notWritten': 'No se escribió ningún archivo.',
};
