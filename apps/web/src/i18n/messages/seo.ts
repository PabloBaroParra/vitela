// What search engines and link previews show for each page: its <title> and
// meta description (src/features/seo builds the static pages from them).
// Titles stay within 60 characters and descriptions within 155
// (seo/pages.test.ts). Every privacy claim here is one the app makes itself
// (`home.privacy`): the engine runs in the browser and nothing is uploaded.

import type { Translation } from '@vitela/viewer';

export const en = {
  'seo.homeTitle': 'Vitela: free PDF editor in your browser, no uploads',
  'seo.homeDescription':
    'Edit, sign, merge, compress and protect PDFs in your browser. Free and open source: no account, and your files never leave your device.',
  'seo.viewTitle': 'View PDF online for free, without uploading | Vitela',
  'seo.viewDescription':
    'Read any PDF in your browser, search and copy its text, even when it is password-protected. Free, no account, and your file never leaves your device.',
  'seo.mergeTitle': 'Merge PDF online for free, without uploading | Vitela',
  'seo.mergeDescription':
    'Combine several PDFs into one, in the order you choose, in your browser. Free, no account, and your files never leave your device.',
  'seo.splitTitle': 'Split PDF online for free, without uploading | Vitela',
  'seo.splitDescription':
    'Break a PDF into separate files by page range, in your browser. Free, no account, and your file never leaves your device.',
  'seo.organizeTitle': 'Organize PDF pages online, without uploading | Vitela',
  'seo.organizeDescription':
    'Reorder, rotate and delete PDF pages in your browser, with undo. Free, no account, and your file never leaves your device.',
  'seo.rotateTitle': 'Rotate PDF pages online, without uploading | Vitela',
  'seo.rotateDescription':
    'Turn one page of a PDF or the whole file, in your browser. Free, no account, and your file never leaves your device.',
  'seo.compressTitle': 'Compress PDF online for free, no uploading | Vitela',
  'seo.compressDescription':
    'Make a large PDF smaller so it is easier to send, in your browser. Free, no account, and your file never leaves your device.',
  'seo.editTitle': 'Edit PDF online for free, without uploading | Vitela',
  'seo.editDescription':
    'Change the text and images of a PDF where they sit on the page, in your browser. Free, no account, and your file never leaves your device.',
  'seo.annotateTitle': 'Annotate PDF online for free, no uploading | Vitela',
  'seo.annotateDescription':
    'Highlight text, add notes and draw on a PDF in your browser. Free, no account, and your file never leaves your device.',
  'seo.formsTitle': 'Fill in PDF forms online, without uploading | Vitela',
  'seo.formsDescription':
    'Type into the fields of a PDF form and tick its boxes, in your browser. Free, no account, and your file never leaves your device.',
  'seo.watermarkTitle': 'Add a watermark to a PDF online, no upload | Vitela',
  'seo.watermarkDescription':
    'Stamp text or a picture across every page of a PDF, in your browser. Free, no account, and your file never leaves your device.',
  'seo.signTitle': 'Sign PDF online for free, without uploading | Vitela',
  'seo.signDescription':
    'Draw your signature or sign a PDF with a digital certificate, in your browser. Free, no account, and your file never leaves your device.',
  'seo.protectTitle': 'Password-protect a PDF online, no upload | Vitela',
  'seo.protectDescription':
    'Lock a PDF with a password before you share it, in your browser. Free, no account, and your file never leaves your device.',
  'seo.unlockTitle': 'Remove a PDF password online, no upload | Vitela',
  'seo.unlockDescription':
    'Save a copy of a PDF you can open without its password, in your browser. Free, no account, and your file never leaves your device.',
  'seo.pdfToImageTitle': 'PDF to JPG or PNG online, without uploading | Vitela',
  'seo.pdfToImageDescription':
    'Save PDF pages as JPG or PNG images at the resolution you need, in your browser. Free, no account, and your file never leaves your device.',
  'seo.imagesToPdfTitle': 'JPG and PNG to PDF online, without uploading | Vitela',
  'seo.imagesToPdfDescription':
    'Turn JPG or PNG images into one PDF, one page per image, in your browser. Free, no account, and your images never leave your device.',
} as const;

export const es: Translation<typeof en> = {
  'seo.homeTitle': 'Vitela: editor de PDF gratis en tu navegador, sin subidas',
  'seo.homeDescription':
    'Edita, firma, une, comprime y protege PDF en tu navegador. Gratis y de código abierto: sin cuenta y tus archivos nunca salen de tu dispositivo.',
  'seo.viewTitle': 'Ver PDF online gratis, sin subir archivos | Vitela',
  'seo.viewDescription':
    'Lee cualquier PDF en tu navegador, busca y copia su texto, aunque tenga contraseña. Gratis, sin cuenta y tu archivo nunca sale de tu dispositivo.',
  'seo.mergeTitle': 'Unir PDF online gratis, sin subir archivos | Vitela',
  'seo.mergeDescription':
    'Combina varios PDF en uno solo, en el orden que elijas, en tu navegador. Gratis, sin cuenta y tus archivos nunca salen de tu dispositivo.',
  'seo.splitTitle': 'Dividir PDF online gratis, sin subir archivos | Vitela',
  'seo.splitDescription':
    'Separa un PDF en varios archivos por rangos de páginas, en tu navegador. Gratis, sin cuenta y tu archivo nunca sale de tu dispositivo.',
  'seo.organizeTitle': 'Organizar páginas de PDF online, sin subirlas | Vitela',
  'seo.organizeDescription':
    'Reordena, gira y elimina páginas de un PDF en tu navegador, con opción de deshacer. Gratis, sin cuenta y tu archivo nunca sale de tu dispositivo.',
  'seo.rotateTitle': 'Girar páginas de PDF online, sin subir archivos | Vitela',
  'seo.rotateDescription':
    'Gira una página de un PDF o el archivo entero, en tu navegador. Gratis, sin cuenta y tu archivo nunca sale de tu dispositivo.',
  'seo.compressTitle': 'Comprimir PDF online gratis, sin subir archivos | Vitela',
  'seo.compressDescription':
    'Reduce un PDF grande para que sea más fácil enviarlo, en tu navegador. Gratis, sin cuenta y tu archivo nunca sale de tu dispositivo.',
  'seo.editTitle': 'Editar PDF online gratis, sin subir archivos | Vitela',
  'seo.editDescription':
    'Cambia el texto y las imágenes de un PDF en su sitio de la página, en tu navegador. Gratis, sin cuenta y tu archivo nunca sale de tu dispositivo.',
  'seo.annotateTitle': 'Anotar PDF online gratis, sin subir archivos | Vitela',
  'seo.annotateDescription':
    'Resalta texto, añade notas y dibuja en un PDF en tu navegador. Gratis, sin cuenta y tu archivo nunca sale de tu dispositivo.',
  'seo.formsTitle': 'Rellenar formularios PDF online, sin subirlos | Vitela',
  'seo.formsDescription':
    'Escribe en los campos de un formulario PDF y marca sus casillas, en tu navegador. Gratis, sin cuenta y tu archivo nunca sale de tu dispositivo.',
  'seo.watermarkTitle': 'Añadir marca de agua a un PDF, sin subirlo | Vitela',
  'seo.watermarkDescription':
    'Estampa un texto o una imagen en todas las páginas de un PDF, en tu navegador. Gratis, sin cuenta y tu archivo nunca sale de tu dispositivo.',
  'seo.signTitle': 'Firmar PDF online gratis, sin subir archivos | Vitela',
  'seo.signDescription':
    'Dibuja tu firma o firma un PDF con un certificado digital, en tu navegador. Gratis, sin cuenta y tu archivo nunca sale de tu dispositivo.',
  'seo.protectTitle': 'Proteger un PDF con contraseña, sin subirlo | Vitela',
  'seo.protectDescription':
    'Bloquea un PDF con una contraseña antes de compartirlo, en tu navegador. Gratis, sin cuenta y tu archivo nunca sale de tu dispositivo.',
  'seo.unlockTitle': 'Quitar la contraseña de un PDF, sin subirlo | Vitela',
  'seo.unlockDescription':
    'Guarda una copia sin contraseña de un PDF que puedes abrir, en tu navegador. Gratis, sin cuenta y tu archivo nunca sale de tu dispositivo.',
  'seo.pdfToImageTitle': 'PDF a JPG o PNG online, sin subir archivos | Vitela',
  'seo.pdfToImageDescription':
    'Guarda las páginas de un PDF como imágenes JPG o PNG con la resolución que necesites. Gratis, sin cuenta y sin salir de tu dispositivo.',
  'seo.imagesToPdfTitle': 'JPG y PNG a PDF online, sin subir archivos | Vitela',
  'seo.imagesToPdfDescription':
    'Convierte imágenes JPG o PNG en un solo PDF, una página por imagen, en tu navegador. Gratis, sin cuenta y sin salir de tu dispositivo.',
};
