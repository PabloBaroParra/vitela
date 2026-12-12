// What each tool's page says about the tool below its open action: how it
// works (an intro) and three questions with their answers. Shown on the
// tool's landing (src/ui/ToolAbout.tsx) and written into its prefixed
// static pages (src/features/seo/pages.ts); src/features/tools/toolContent.ts
// says which keys belong to which tool.
//
// Every claim here is something this build does; the code behind each one
// is listed where it is not obvious:
// - nothing is uploaded: the engine is WASM in a Web Worker
//   (packages/vitela-core/src/createEngine.ts) and public/_headers allows
//   `connect-src 'self'` only; works offline after the first visit:
//   src/features/pwa/sw.ts precaches the app, worker and WASM.
// - merge: Add PDFs picks several files (vitela-viewer OrganizeToolbar,
//   FilePicker `multiple`), form fields merged and renamed on clash
//   (core/pdf-manip/src/forms.rs), password asked (useImport.ts).
// - split: "Split after page", one PDF per part named -part1…
//   (vitela-viewer extract/useSplit.ts, core/pdf-ffi/src/split.rs).
// - rotate: a quarter turn written as /Rotate (core/pdf-manip/src/page_ops.rs).
// - compress: Lossless / Balanced 150 DPI / Small 96 DPI
//   (core/pdf-compress/src/preset.rs), no file when nothing is gained
//   (vitela-viewer i18n compress.noGain), signed warning (compress.signed).
// - edit: the PDF's own font, standard-14 fallback for missing letters
//   (core/pdf-edit/src/encoding/fallback.rs), PNG/JPEG up to 20 MB
//   (vitela-viewer annotations/stamps.ts MAX_STAMP_BYTES).
// - annotate: standard annotation subtypes (core/pdf-save/src/annotations.rs).
// - forms: Latin-1 text in fields (core/pdf-form/src/appearance.rs).
// - watermark: options in vitela-viewer watermark/watermarkText.ts, centred
//   (core/pdf-edit/src/watermark.rs).
// - sign: .pfx/.p12, never stored (vitela-viewer i18n certificate.ts),
//   adbe.pkcs7.detached (core/pdf-sign/src/signature.rs), no TSA
//   (core/pdf-sign/src/cms.rs), offline check (i18n signatures.offline).
// - protect: AES-128, two different passwords (core/pdf-save/src/security.rs,
//   protect.rs).
// - unlock: needs the permissions password (core/pdf-save/src/protect.rs
//   UnprotectRefusal).
// - pdf to image: PNG (default) or JPEG, 72-400 DPI, default 150
//   (vitela-viewer exportImages/exportText.ts).
// - images to pdf: JPEG/PNG only (core/pdf-edit's `image` features), JPEG
//   embedded as DCTDecode (baseline/progressive, gray/RGB) with EXIF/XMP/COM
//   dropped, others re-encoded from pixels (no metadata), PNG alpha as
//   /SMask, EXIF orientation applied, Fit to image at 72 dpi with the long
//   side capped at A4's 842 pt (scaled down whole, pixels kept) and 3 pt at
//   least (MIN/MAX_FIT_PAGE_SIDE_PT), unreadable image refuses the whole PDF
//   (core/pdf-edit/src/images_to_pdf.rs); opens in Organize unsaved
//   (src/features/imagesToPdf, tools.ts `mode`).
//
// Plain text only: the static pages print these as they are.

import type { Translation } from '@vitela/viewer';

export const en = {
  'toolContent.howTitle': 'How it works',
  'toolContent.faqTitle': 'Frequently asked questions',

  'toolContent.viewIntro':
    'Open a PDF in your browser to read it, search its text and copy what you need. It is free, needs no account, and the file is read on your device, never uploaded. Password-protected PDFs open too: Vitela asks for the password first.',
  'toolContent.viewQ1': 'Do I need to install anything?',
  'toolContent.viewA1':
    'No. Vitela runs in your browser, and after your first visit it keeps working without an internet connection.',
  'toolContent.viewQ2': 'Can I search for a word and copy text?',
  'toolContent.viewA2':
    'Yes. Find in document jumps between the matches, and you can select text on the page and copy it. Some PDFs do not allow copying their text, and Vitela respects that.',
  'toolContent.viewQ3': 'Is my PDF uploaded to a server?',
  'toolContent.viewA3':
    'No. The PDF engine runs inside your browser, so the file is opened and read on your device and never sent anywhere.',

  'toolContent.mergeIntro':
    'Merge PDF files online for free, without uploading them. Open the first PDF, click Add PDFs to pick the others, drag the pages into the order you want and save the combined file. No sign-up needed.',
  'toolContent.mergeQ1': 'How many PDFs can I merge?',
  'toolContent.mergeA1':
    'You can pick several PDFs at once with Add PDFs, or drop them onto the pages in Organize, and add more as many times as you need.',
  'toolContent.mergeQ2': 'Can I change the order of the pages?',
  'toolContent.mergeA2':
    'Yes. Drag pages to move them, or switch to the Documents view to move a whole file at once. Each time you add files is one step you can undo.',
  'toolContent.mergeQ3': 'What happens to forms and password-protected PDFs?',
  'toolContent.mergeA3':
    'Form fields are kept, and fields with the same name are renamed so they do not clash. If a PDF has a password, Vitela asks for it before adding its pages.',

  'toolContent.splitIntro':
    'Split a PDF into several files right in your browser, free and without uploading it. Open the PDF, click Split and type the pages after which you want to cut. Each part is saved as its own PDF.',
  'toolContent.splitQ1': 'What files do I get?',
  'toolContent.splitA1':
    'One PDF per part, named after the original with part1, part2 and so on. Cutting a 10-page PDF after pages 3 and 7 gives pages 1 to 3, 4 to 7 and 8 to 10.',
  'toolContent.splitQ2': 'Can I take out just a few pages instead?',
  'toolContent.splitA2':
    'Yes. Use Extract to save the pages you choose, such as 1-3,7, as a new PDF. The original stays as it is.',
  'toolContent.splitQ3': 'Does my PDF leave my computer to be split?',
  'toolContent.splitA3':
    'No. The split happens inside your browser, so even confidential documents stay on your device.',

  'toolContent.organizeIntro':
    'Reorder, rotate, delete and add pages to a PDF online, free and with no sign-up. Open the PDF to see every page as a thumbnail: drag them into place, turn them, remove the ones you do not need and save. It all happens in your browser.',
  'toolContent.organizeQ1': 'Can I undo a change?',
  'toolContent.organizeA1': 'Yes. Every move, turn or deletion is a single step you can undo.',
  'toolContent.organizeQ2': 'Can I add a blank page or pages from another PDF?',
  'toolContent.organizeA2':
    'Yes. Add blank page inserts an A4 page, portrait or landscape, and Add PDFs brings in the pages of other files.',
  'toolContent.organizeQ3': 'Why can I not move the pages of some PDFs?',
  'toolContent.organizeA3':
    'Some PDFs are protected so their pages cannot be rearranged, and Vitela respects that. Open the file with its permissions password to organize it.',

  'toolContent.rotateIntro':
    'Rotate PDF pages online for free, without uploading anything. Open the PDF, select a page or a run of pages and click Rotate left or Rotate right: each click turns them a quarter turn. Save, and the pages stay turned in other PDF readers too.',
  'toolContent.rotateQ1': 'Can I rotate just one page?',
  'toolContent.rotateA1':
    'Yes. Select only that page and rotate it; the others stay as they are. Hold Shift to select several pages in a row.',
  'toolContent.rotateQ2': 'Does rotating lower the quality?',
  'toolContent.rotateA2':
    'No. Rotating changes the orientation of the page, not its contents, so text and images stay exactly as they were.',
  'toolContent.rotateQ3': 'Can I rotate a whole file I have added?',
  'toolContent.rotateA3': 'Yes. In the Documents view each PDF you added is one block, and you can rotate it as a whole.',

  'toolContent.compressIntro':
    'Compress a PDF online for free, without uploading it anywhere. Open the file, click Compress and choose how much to shrink it: Lossless, Balanced or Small. Vitela writes a smaller copy and leaves your open document as it is.',
  'toolContent.compressQ1': 'Does the PDF lose quality?',
  'toolContent.compressA1':
    'Not with Lossless: it only repacks the file, and every page looks exactly the same. Balanced, the default, also brings images down to 150 DPI and looks the same on screen; Small goes down to 96 DPI for when size matters most.',
  'toolContent.compressQ2': 'How much smaller will my PDF be?',
  'toolContent.compressA2':
    'It depends on what is inside: files full of photos or scans usually shrink the most. Vitela shows how much smaller the copy is, and if there is nothing to gain it does not write a file at all.',
  'toolContent.compressQ3': 'Can I compress a signed PDF?',
  'toolContent.compressA3':
    'Yes, but Vitela warns you first: compressing rewrites the file, so the digital signature in the copy will no longer verify.',

  'toolContent.editIntro':
    'Edit a PDF online for free: change text and images right where they are on the page, without uploading the file or signing up. Open the PDF, choose Edit content, click the text you want to change and type. You can also add new text, and insert, move, resize or replace images.',
  'toolContent.editQ1': 'Does the new text keep the original font?',
  'toolContent.editA1':
    'Yes. Vitela types with the PDF’s own font. If that font lacks a letter you need, it uses the closest standard PDF font, keeping bold and italic.',
  'toolContent.editQ2': 'Can I edit any PDF?',
  'toolContent.editA2':
    'Most of them. Some PDFs store text without saying which letters it is, and that text cannot be retyped. Scanned pages are pictures, not text, so their words cannot be edited.',
  'toolContent.editQ3': 'Can I add or replace images?',
  'toolContent.editA3': 'Yes. Insert or replace PNG and JPEG images up to 20 MB, then drag them into place or resize them.',

  'toolContent.annotateIntro':
    'Annotate a PDF online for free: highlight, underline or strike out text, add notes and free text, draw by hand, add rectangles or stamp a picture. Open the PDF, pick a tool and click or drag on the page. No upload and no account needed.',
  'toolContent.annotateQ1': 'Will other PDF readers show my notes?',
  'toolContent.annotateA1':
    'Yes. Vitela saves them as standard PDF annotations, so other readers that show annotations display them too.',
  'toolContent.annotateQ2': 'How do I find every comment in a document?',
  'toolContent.annotateA2':
    'Open the Comments panel to see all the annotations, or go through them one by one with the previous and next buttons.',
  'toolContent.annotateQ3': 'Is it safe to annotate confidential documents?',
  'toolContent.annotateA3':
    'Yes. The PDF is opened and annotated inside your browser and is never sent to a server.',

  'toolContent.formsIntro':
    'Fill in PDF forms online for free, without printing them or uploading them. Open the form, type into its fields, tick its boxes and choose from its lists, then save the completed PDF. You can also add new fields of your own.',
  'toolContent.formsQ1': 'Can I add fields to a PDF that has none?',
  'toolContent.formsA1':
    'Yes. Add field places text fields, checkboxes, radio groups and dropdown lists on the page, and you can move, resize or delete them.',
  'toolContent.formsQ2': 'Can I type accents in the fields?',
  'toolContent.formsA2':
    'Yes. Accented Latin letters such as é, ü or ñ work. Other scripts, such as Chinese, and emoji are not supported in fields.',
  'toolContent.formsQ3': 'Do I need an account to fill in a form?',
  'toolContent.formsA3':
    'No. There is no account and nothing to install: the form is filled in your browser, and what you type stays on your device.',

  'toolContent.watermarkIntro':
    'Add a watermark to a PDF online for free, with no upload. Open the PDF, click Watermark, type a text such as DRAFT or choose a PNG or JPEG picture, then set its size, opacity and angle. It is stamped in the centre of every page, or only of the pages you choose.',
  'toolContent.watermarkQ1': 'Can I put the watermark behind the text?',
  'toolContent.watermarkA1':
    'Yes. Choose whether it goes over the page or behind its content, and set its opacity anywhere from 5% to 100%.',
  'toolContent.watermarkQ2': 'Can I watermark only some pages?',
  'toolContent.watermarkA2': 'Yes: all pages, the current page, or a range such as 1-3,7.',
  'toolContent.watermarkQ3': 'Can I take a watermark off again?',
  'toolContent.watermarkA3': 'Yes. Adding a watermark is a single step, so Undo removes it.',

  'toolContent.signIntro':
    'Sign a PDF online for free, without uploading it. Draw your signature with a mouse, pen or finger and place it on the page, or sign digitally with your own certificate (a .pfx or .p12 file). Everything happens in your browser.',
  'toolContent.signQ1': 'Is a signature made with a certificate valid?',
  'toolContent.signA1':
    'It is a standard PDF digital signature (adbe.pkcs7.detached) made with your certificate, so PDF readers that check signatures can verify it and tell whether the file changed after signing. Vitela adds no timestamp from a timestamping service, and whether a signature meets a legal requirement depends on your certificate and where you use it.',
  'toolContent.signQ2': 'Are my certificate and its password saved?',
  'toolContent.signA2': 'No. They stay in the browser tab while you sign and are never stored.',
  'toolContent.signQ3': 'Can I check the signatures already in a PDF?',
  'toolContent.signA3':
    'Yes. The Signatures panel shows whether each signature is valid or the document changed after it was signed. The check runs on your device, without contacting any online service.',

  'toolContent.protectIntro':
    'Protect a PDF with a password online, free and without uploading it. Open the PDF, click Protect and set two different passwords: one to open the document and a permissions password that you will need to remove the protection later. Vitela saves an encrypted copy.',
  'toolContent.protectQ1': 'What encryption does it use?',
  'toolContent.protectA1':
    'AES with 128-bit keys, the standard PDF password encryption. Without the open password the contents of the file cannot be read.',
  'toolContent.protectQ2': 'Why does it ask for two passwords?',
  'toolContent.protectA2':
    'The open password is the one you share so people can read the file. The permissions password is the owner’s, and it is needed later to remove the protection, so the two must be different.',
  'toolContent.protectQ3': 'Does it change the document I have open?',
  'toolContent.protectA3':
    'No. Vitela writes a protected copy, and the document you have open stays without a password.',

  'toolContent.unlockIntro':
    'Remove the password from a PDF online, for free and without uploading it. Open the PDF with its password, click Remove password and type the permissions password if asked. You get a copy that opens with no password and no restrictions.',
  'toolContent.unlockQ1': 'Which password do I need?',
  'toolContent.unlockA1':
    'The one that opens the file, and also its permissions password, unless you opened the file with the permissions password itself. Lifting the protection is the owner’s decision, so Vitela always needs it.',
  'toolContent.unlockQ2': 'Can Vitela unlock a PDF if I have forgotten the password?',
  'toolContent.unlockA2': 'No. Vitela does not crack or bypass passwords: it only removes protection when you know them.',
  'toolContent.unlockQ3': 'Is the original file changed?',
  'toolContent.unlockA3': 'No. Vitela saves an unlocked copy, and the document you have open stays protected.',

  'toolContent.pdfToImageIntro':
    'Convert a PDF to JPG or PNG images online for free, without uploading the file. Open the PDF, click Export images, choose the pages, the format and the resolution, and each page is saved as its own image.',
  'toolContent.pdfToImageQ1': 'What resolution can I choose?',
  'toolContent.pdfToImageA1':
    'Anything from 72 to 400 DPI; the default is 150. Higher numbers give sharper, larger images, which helps when printing.',
  'toolContent.pdfToImageQ2': 'Can I convert only some pages?',
  'toolContent.pdfToImageA2':
    'Yes: all pages, the current page, or a range such as 1-3,7. Each page becomes a separate file, numbered after the name of the PDF.',
  'toolContent.pdfToImageQ3': 'Should I choose PNG or JPG?',
  'toolContent.pdfToImageA3':
    'PNG, the default, keeps text and lines sharp without losing detail. JPG makes smaller files and suits pages that are mostly photos.',

  'toolContent.imagesToPdfIntro':
    'Turn photos, scans and screenshots into one PDF in your browser, free and without uploading them. Choose JPG or PNG images, put them in the order you want, pick a page size and click Create PDF. Each image becomes one page, and the PDF opens in Organize, ready to rearrange and save.',
  'toolContent.imagesToPdfQ1': 'Which image formats can I use?',
  'toolContent.imagesToPdfA1':
    'JPG and PNG. Most JPG photos go into the PDF as they are, without being compressed again, a PNG keeps its transparency, and a photo taken sideways is turned upright. Photo details such as the camera and the location are not copied into the PDF. If an image cannot be read, Vitela names it and makes no PDF.',
  'toolContent.imagesToPdfQ2': 'What size are the pages?',
  'toolContent.imagesToPdfA2':
    'Fit to image, the default, makes each page the shape of its image, at 72 pixels per inch up to the size of an A4 page: a larger image, such as a phone photo, is scaled down so its longer side is as long as an A4 page, keeping all its pixels. A4 and Letter scale each image to fit the page, centred, and turn the page sideways for wide images; you can add a small margin around it.',
  'toolContent.imagesToPdfQ3': 'Are my images uploaded to make the PDF?',
  'toolContent.imagesToPdfA3':
    'No. The PDF is made by the engine running inside your browser, so your images never leave your device.',
} as const;

export const es: Translation<typeof en> = {
  'toolContent.howTitle': 'Cómo funciona',
  'toolContent.faqTitle': 'Preguntas frecuentes',

  'toolContent.viewIntro':
    'Abre un PDF en tu navegador para leerlo, buscar en su texto y copiar lo que necesites. Es gratis, no hace falta registrarse y el archivo se lee en tu dispositivo, sin subirlo. También abre PDF protegidos con contraseña: Vitela te la pide antes.',
  'toolContent.viewQ1': '¿Tengo que instalar algo?',
  'toolContent.viewA1':
    'No. Vitela funciona en tu navegador y, después de la primera visita, sigue funcionando sin conexión a internet.',
  'toolContent.viewQ2': '¿Puedo buscar una palabra y copiar texto?',
  'toolContent.viewA2':
    'Sí. Buscar en el documento salta de una coincidencia a otra, y puedes seleccionar el texto de la página y copiarlo. Algunos PDF no permiten copiar su texto, y Vitela lo respeta.',
  'toolContent.viewQ3': '¿Se sube mi PDF a algún servidor?',
  'toolContent.viewA3':
    'No. El motor PDF se ejecuta dentro de tu navegador, así que el archivo se abre y se lee en tu dispositivo y no se envía a ninguna parte.',

  'toolContent.mergeIntro':
    'Une archivos PDF online y gratis, sin subirlos. Abre el primer PDF, pulsa Añadir PDF para elegir los demás, arrastra las páginas hasta dejarlas en el orden que quieras y guarda el archivo combinado. Sin registrarte.',
  'toolContent.mergeQ1': '¿Cuántos PDF puedo unir?',
  'toolContent.mergeA1':
    'Puedes elegir varios PDF a la vez con Añadir PDF, o soltarlos sobre las páginas en Organizar, y añadir más tantas veces como necesites.',
  'toolContent.mergeQ2': '¿Puedo cambiar el orden de las páginas?',
  'toolContent.mergeA2':
    'Sí. Arrastra las páginas para moverlas, o cambia a la vista Documentos para mover un archivo entero de una vez. Cada vez que añades archivos es un paso que puedes deshacer.',
  'toolContent.mergeQ3': '¿Qué pasa con los formularios y los PDF con contraseña?',
  'toolContent.mergeA3':
    'Los campos de formulario se conservan, y los que tienen el mismo nombre se renombran para que no choquen. Si un PDF tiene contraseña, Vitela te la pide antes de añadir sus páginas.',

  'toolContent.splitIntro':
    'Divide un PDF en varios archivos directamente en tu navegador, gratis y sin subirlo. Abre el PDF, pulsa Dividir y escribe las páginas tras las que quieres cortar. Cada parte se guarda como un PDF independiente.',
  'toolContent.splitQ1': '¿Qué archivos obtengo?',
  'toolContent.splitA1':
    'Un PDF por cada parte, con el nombre del original seguido de part1, part2, etc. Si cortas un PDF de 10 páginas tras la 3 y la 7, obtienes las páginas 1 a 3, 4 a 7 y 8 a 10.',
  'toolContent.splitQ2': '¿Puedo sacar solo unas cuantas páginas?',
  'toolContent.splitA2':
    'Sí. Con Extraer guardas las páginas que elijas, por ejemplo 1-3,7, en un PDF nuevo. El original se queda como está.',
  'toolContent.splitQ3': '¿Mi PDF sale de mi ordenador para dividirlo?',
  'toolContent.splitA3':
    'No. La división se hace dentro de tu navegador, así que incluso los documentos confidenciales se quedan en tu dispositivo.',

  'toolContent.organizeIntro':
    'Reordena, gira, elimina y añade páginas a un PDF online, gratis y sin registrarte. Abre el PDF y verás todas sus páginas en miniatura: arrástralas a su sitio, gíralas, quita las que sobren y guarda. Todo ocurre en tu navegador.',
  'toolContent.organizeQ1': '¿Puedo deshacer un cambio?',
  'toolContent.organizeA1': 'Sí. Cada movimiento, giro o eliminación es un solo paso que puedes deshacer.',
  'toolContent.organizeQ2': '¿Puedo añadir una página en blanco o páginas de otro PDF?',
  'toolContent.organizeA2':
    'Sí. Página en blanco inserta una página A4, vertical u horizontal, y Añadir PDF trae las páginas de otros archivos.',
  'toolContent.organizeQ3': '¿Por qué no puedo mover las páginas de algunos PDF?',
  'toolContent.organizeA3':
    'Algunos PDF están protegidos para que no se puedan reorganizar sus páginas, y Vitela lo respeta. Abre el archivo con su contraseña de permisos para organizarlo.',

  'toolContent.rotateIntro':
    'Gira páginas de un PDF online y gratis, sin subir nada. Abre el PDF, selecciona una página o varias seguidas y pulsa Girar izquierda o Girar derecha: cada clic las gira un cuarto de vuelta. Guarda, y las páginas se quedan giradas también en otros lectores de PDF.',
  'toolContent.rotateQ1': '¿Puedo girar una sola página?',
  'toolContent.rotateA1':
    'Sí. Selecciona solo esa página y gírala; las demás se quedan como están. Mantén pulsada Mayús para seleccionar varias páginas seguidas.',
  'toolContent.rotateQ2': '¿Se pierde calidad al girar?',
  'toolContent.rotateA2':
    'No. Girar cambia la orientación de la página, no su contenido, así que el texto y las imágenes quedan exactamente igual.',
  'toolContent.rotateQ3': '¿Puedo girar un archivo entero que he añadido?',
  'toolContent.rotateA3':
    'Sí. En la vista Documentos cada PDF que has añadido es un bloque, y puedes girarlo entero.',

  'toolContent.compressIntro':
    'Comprime un PDF online y gratis, sin subirlo a ninguna parte. Abre el archivo, pulsa Comprimir y elige cuánto reducirlo: Sin pérdida, Equilibrado o Pequeño. Vitela crea una copia más ligera y deja tu documento abierto como está.',
  'toolContent.compressQ1': '¿Pierde calidad el PDF?',
  'toolContent.compressA1':
    'Con Sin pérdida, no: solo reorganiza el archivo y todas las páginas se ven exactamente igual. Equilibrado, la opción por defecto, además reduce las imágenes a 150 DPI y en pantalla se ve igual; Pequeño baja a 96 DPI para cuando lo que más importa es el tamaño.',
  'toolContent.compressQ2': '¿Cuánto se reduce mi PDF?',
  'toolContent.compressA2':
    'Depende de lo que contenga: los archivos llenos de fotos o escaneos suelen ser los que más se reducen. Vitela te muestra cuánto se reduce la copia, y si no hay nada que ganar, no crea ningún archivo.',
  'toolContent.compressQ3': '¿Puedo comprimir un PDF firmado?',
  'toolContent.compressA3':
    'Sí, pero Vitela te avisa antes: al comprimir se reescribe el archivo, así que la firma digital de la copia dejará de ser válida.',

  'toolContent.editIntro':
    'Edita un PDF online y gratis: cambia el texto y las imágenes en su sitio de la página, sin subir el archivo ni registrarte. Abre el PDF, elige Editar contenido, haz clic en el texto que quieres cambiar y escribe. También puedes añadir texto nuevo e insertar, mover, cambiar de tamaño o sustituir imágenes.',
  'toolContent.editQ1': '¿El texto nuevo mantiene la fuente original?',
  'toolContent.editA1':
    'Sí. Vitela escribe con la propia fuente del PDF. Si a esa fuente le falta alguna letra, usa la fuente PDF estándar más parecida y mantiene la negrita y la cursiva.',
  'toolContent.editQ2': '¿Puedo editar cualquier PDF?',
  'toolContent.editA2':
    'Casi todos. Algunos PDF guardan el texto sin indicar qué letras son, y ese texto no se puede reescribir. Las páginas escaneadas son imágenes, no texto, así que sus palabras no se pueden editar.',
  'toolContent.editQ3': '¿Puedo añadir o sustituir imágenes?',
  'toolContent.editA3':
    'Sí. Inserta o sustituye imágenes PNG y JPEG de hasta 20 MB, y luego arrástralas a su sitio o cambia su tamaño.',

  'toolContent.annotateIntro':
    'Anota un PDF online y gratis: resalta, subraya o tacha texto, añade notas y texto libre, dibuja a mano alzada, añade rectángulos o estampa una imagen. Abre el PDF, elige una herramienta y haz clic o arrastra sobre la página. Sin subir nada y sin cuenta.',
  'toolContent.annotateQ1': '¿Verán mis notas en otros lectores de PDF?',
  'toolContent.annotateA1':
    'Sí. Vitela las guarda como anotaciones PDF estándar, así que los demás lectores que muestran anotaciones también las verán.',
  'toolContent.annotateQ2': '¿Cómo encuentro todos los comentarios de un documento?',
  'toolContent.annotateA2':
    'Abre el panel Comentarios para ver todas las anotaciones, o recórrelas una a una con los botones de anterior y siguiente.',
  'toolContent.annotateQ3': '¿Es seguro anotar documentos confidenciales?',
  'toolContent.annotateA3': 'Sí. El PDF se abre y se anota dentro de tu navegador y nunca se envía a un servidor.',

  'toolContent.formsIntro':
    'Rellena formularios PDF online y gratis, sin imprimirlos ni subirlos. Abre el formulario, escribe en sus campos, marca sus casillas y elige en sus listas, y guarda el PDF completado. También puedes añadir campos nuevos.',
  'toolContent.formsQ1': '¿Puedo añadir campos a un PDF que no tiene?',
  'toolContent.formsA1':
    'Sí. Añadir campo coloca en la página campos de texto, casillas, grupos de opciones y listas desplegables, y puedes moverlos, cambiar su tamaño o eliminarlos.',
  'toolContent.formsQ2': '¿Puedo escribir tildes y eñes en los campos?',
  'toolContent.formsA2':
    'Sí. Las letras latinas con tilde, la ü y la ñ funcionan. Otras escrituras, como el chino, y los emojis no se admiten en los campos.',
  'toolContent.formsQ3': '¿Necesito una cuenta para rellenar un formulario?',
  'toolContent.formsA3':
    'No. No hay cuenta ni nada que instalar: el formulario se rellena en tu navegador y lo que escribes se queda en tu dispositivo.',

  'toolContent.watermarkIntro':
    'Añade una marca de agua a un PDF online y gratis, sin subirlo. Abre el PDF, pulsa Marca de agua, escribe un texto como BORRADOR o elige una imagen PNG o JPEG, y ajusta su tamaño, opacidad y ángulo. Se estampa en el centro de todas las páginas, o solo de las que elijas.',
  'toolContent.watermarkQ1': '¿Puedo poner la marca de agua detrás del texto?',
  'toolContent.watermarkA1':
    'Sí. Elige si va encima de la página o detrás de su contenido, y ajusta su opacidad entre el 5 % y el 100 %.',
  'toolContent.watermarkQ2': '¿Puedo poner la marca de agua solo en algunas páginas?',
  'toolContent.watermarkA2': 'Sí: en todas, en la página actual o en un intervalo como 1-3,7.',
  'toolContent.watermarkQ3': '¿Puedo quitar la marca de agua después?',
  'toolContent.watermarkA3': 'Sí. Añadir la marca de agua es un solo paso, así que Deshacer la quita.',

  'toolContent.signIntro':
    'Firma un PDF online y gratis, sin subirlo. Dibuja tu firma con el ratón, un lápiz o el dedo y colócala en la página, o firma digitalmente con tu propio certificado (un archivo .pfx o .p12). Todo ocurre en tu navegador.',
  'toolContent.signQ1': '¿Es válida una firma con certificado?',
  'toolContent.signA1':
    'Es una firma digital PDF estándar (adbe.pkcs7.detached) hecha con tu certificado, así que los lectores de PDF que comprueban firmas pueden verificarla y saber si el archivo cambió después de firmarlo. Vitela no añade un sello de tiempo de un servicio externo, y que la firma cumpla un requisito legal depende de tu certificado y de dónde la uses.',
  'toolContent.signQ2': '¿Se guardan mi certificado y su contraseña?',
  'toolContent.signA2': 'No. Se quedan en la pestaña del navegador mientras firmas y nunca se guardan.',
  'toolContent.signQ3': '¿Puedo comprobar las firmas que ya tiene un PDF?',
  'toolContent.signA3':
    'Sí. El panel Firmas indica si cada firma es válida o si el documento cambió después de firmarlo. La comprobación se hace en tu dispositivo, sin consultar ningún servicio online.',

  'toolContent.protectIntro':
    'Protege un PDF con contraseña online, gratis y sin subirlo. Abre el PDF, pulsa Proteger y pon dos contraseñas distintas: una para abrir el documento y otra de permisos, que necesitarás para quitar la protección más adelante. Vitela guarda una copia cifrada.',
  'toolContent.protectQ1': '¿Qué cifrado usa?',
  'toolContent.protectA1':
    'AES con claves de 128 bits, el cifrado estándar de los PDF con contraseña. Sin la contraseña de apertura no se puede leer el contenido del archivo.',
  'toolContent.protectQ2': '¿Por qué me pide dos contraseñas?',
  'toolContent.protectA2':
    'La contraseña de apertura es la que compartes para que otros puedan leer el archivo. La de permisos es la del propietario y hace falta más adelante para quitar la protección, así que tienen que ser distintas.',
  'toolContent.protectQ3': '¿Cambia el documento que tengo abierto?',
  'toolContent.protectA3': 'No. Vitela crea una copia protegida y el documento abierto se queda sin contraseña.',

  'toolContent.unlockIntro':
    'Quita la contraseña de un PDF online, gratis y sin subirlo. Abre el PDF con su contraseña, pulsa Quitar contraseña y escribe la contraseña de permisos si te la pide. Obtienes una copia que se abre sin contraseña y sin restricciones.',
  'toolContent.unlockQ1': '¿Qué contraseña necesito?',
  'toolContent.unlockA1':
    'La que abre el archivo y, además, la de permisos, salvo que lo hayas abierto con la propia contraseña de permisos. Quitar la protección es decisión del propietario, así que Vitela siempre la necesita.',
  'toolContent.unlockQ2': '¿Puede Vitela desbloquear un PDF si he olvidado la contraseña?',
  'toolContent.unlockA2':
    'No. Vitela no descifra ni se salta contraseñas: solo quita la protección cuando las conoces.',
  'toolContent.unlockQ3': '¿Se modifica el archivo original?',
  'toolContent.unlockA3': 'No. Vitela guarda una copia desbloqueada y el documento abierto sigue protegido.',

  'toolContent.pdfToImageIntro':
    'Convierte un PDF en imágenes JPG o PNG online y gratis, sin subir el archivo. Abre el PDF, pulsa Exportar imágenes, elige las páginas, el formato y la resolución, y cada página se guarda como una imagen independiente.',
  'toolContent.pdfToImageQ1': '¿Qué resolución puedo elegir?',
  'toolContent.pdfToImageA1':
    'Entre 72 y 400 DPI; por defecto, 150. Cuanto más alta, más nítidas y pesadas son las imágenes, algo útil si vas a imprimirlas.',
  'toolContent.pdfToImageQ2': '¿Puedo convertir solo algunas páginas?',
  'toolContent.pdfToImageA2':
    'Sí: todas, la página actual o un intervalo como 1-3,7. Cada página se convierte en un archivo aparte, numerado a partir del nombre del PDF.',
  'toolContent.pdfToImageQ3': '¿Elijo PNG o JPG?',
  'toolContent.pdfToImageA3':
    'PNG, la opción por defecto, mantiene nítidos el texto y las líneas sin perder detalle. JPG crea archivos más pequeños y va bien para páginas que son sobre todo fotos.',

  'toolContent.imagesToPdfIntro':
    'Convierte fotos, escaneos y capturas en un solo PDF en tu navegador, gratis y sin subirlos. Elige imágenes JPG o PNG, ponlas en el orden que quieras, elige el tamaño de página y pulsa Crear PDF. Cada imagen es una página, y el PDF se abre en Organizar, listo para reordenarlo y guardarlo.',
  'toolContent.imagesToPdfQ1': '¿Qué formatos de imagen puedo usar?',
  'toolContent.imagesToPdfA1':
    'JPG y PNG. La mayoría de las fotos JPG entran en el PDF tal cual, sin volver a comprimirlas, un PNG conserva su transparencia y una foto hecha de lado se pone derecha. Los datos de la foto, como la cámara o la ubicación, no se copian al PDF. Si una imagen no se puede leer, Vitela dice cuál es y no crea el PDF.',
  'toolContent.imagesToPdfQ2': '¿De qué tamaño son las páginas?',
  'toolContent.imagesToPdfA2':
    'Ajustar a la imagen, la opción por defecto, da a cada página la forma de su imagen, a 72 píxeles por pulgada hasta el tamaño de una página A4: una imagen mayor, como una foto del móvil, se reduce para que su lado más largo mida lo que una página A4, sin perder ningún píxel. A4 y Carta ajustan cada imagen a la página, centrada, y giran la página en horizontal para las imágenes anchas; puedes añadir un margen pequeño alrededor.',
  'toolContent.imagesToPdfQ3': '¿Se suben mis imágenes para crear el PDF?',
  'toolContent.imagesToPdfA3':
    'No. El PDF lo crea el motor que funciona dentro de tu navegador, así que tus imágenes nunca salen de tu dispositivo.',
};
