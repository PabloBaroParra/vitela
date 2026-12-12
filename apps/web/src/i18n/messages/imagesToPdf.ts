// The Images to PDF tool's page (src/features/imagesToPdf): the images to
// pick, their order, the page options and the Create PDF action.

import type { Translation } from '@vitela/viewer';

export const en = {
  'imagesToPdf.choose': 'Choose images',
  'imagesToPdf.dropTitle': 'Drop JPEG or PNG images here',
  'imagesToPdf.dropActive': 'Drop the images to add them',
  'imagesToPdf.dropHint': 'or choose them from your device. Each image becomes one page.',
  'imagesToPdf.list': 'Images, in page order',
  'imagesToPdf.page': 'Page {number}',
  'imagesToPdf.moveUp': 'Move {name} up',
  'imagesToPdf.moveDown': 'Move {name} down',
  'imagesToPdf.remove': 'Remove {name}',
  'imagesToPdf.pageSize': 'Page size',
  'imagesToPdf.sizeFit': 'Fit to image',
  'imagesToPdf.sizeA4': 'A4',
  'imagesToPdf.sizeLetter': 'Letter',
  'imagesToPdf.margin': 'Margin',
  'imagesToPdf.marginNone': 'None',
  'imagesToPdf.marginSmall': 'Small',
  'imagesToPdf.marginFitHint': 'A page that fits its image has no margin.',
  'imagesToPdf.create': 'Create PDF',
  'imagesToPdf.creating': 'Creating the PDF…',
  'imagesToPdf.unsupported': '{names}: not a JPEG or PNG image, so it was not added.',
  'imagesToPdf.unreadable': '{name} could not be read as a JPEG or PNG image, or it is too large. Remove it and try again.',
  'imagesToPdf.notFound': '{name} could not be read from your device any more. Remove it, or choose it again.',
  'imagesToPdf.tooLarge':
    'These images are too large to make one PDF of at once. Create it from fewer images at a time, then add the next PDF in Organize with Add PDFs.',
  'imagesToPdf.failed': 'The PDF could not be created: {reason}',
} as const;

export const es: Translation<typeof en> = {
  'imagesToPdf.choose': 'Elegir imágenes',
  'imagesToPdf.dropTitle': 'Suelta imágenes JPEG o PNG aquí',
  'imagesToPdf.dropActive': 'Suelta las imágenes para añadirlas',
  'imagesToPdf.dropHint': 'o elígelas de tu dispositivo. Cada imagen será una página.',
  'imagesToPdf.list': 'Imágenes, en orden de página',
  'imagesToPdf.page': 'Página {number}',
  'imagesToPdf.moveUp': 'Subir {name}',
  'imagesToPdf.moveDown': 'Bajar {name}',
  'imagesToPdf.remove': 'Quitar {name}',
  'imagesToPdf.pageSize': 'Tamaño de página',
  'imagesToPdf.sizeFit': 'Ajustar a la imagen',
  'imagesToPdf.sizeA4': 'A4',
  'imagesToPdf.sizeLetter': 'Carta',
  'imagesToPdf.margin': 'Margen',
  'imagesToPdf.marginNone': 'Ninguno',
  'imagesToPdf.marginSmall': 'Pequeño',
  'imagesToPdf.marginFitHint': 'Una página ajustada a su imagen no tiene margen.',
  'imagesToPdf.create': 'Crear PDF',
  'imagesToPdf.creating': 'Creando el PDF…',
  'imagesToPdf.unsupported': '{names}: no es una imagen JPEG o PNG, así que no se ha añadido.',
  'imagesToPdf.unreadable': 'No se ha podido leer {name} como imagen JPEG o PNG, o es demasiado grande. Quítala y vuelve a intentarlo.',
  'imagesToPdf.notFound': 'Ya no se puede leer {name} desde tu dispositivo. Quítala o vuelve a elegirla.',
  'imagesToPdf.tooLarge':
    'Estas imágenes son demasiado grandes para crear un solo PDF de una vez. Créalo con menos imágenes cada vez y añade el siguiente PDF en Organizar con Añadir PDF.',
  'imagesToPdf.failed': 'No se ha podido crear el PDF: {reason}',
};
