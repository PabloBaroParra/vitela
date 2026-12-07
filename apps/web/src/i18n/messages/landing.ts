// The app's landing messages: the home hero, the tools section and the
// privacy band.

import type { Translation } from '@vitela/viewer';

export const en = {
  'landing.heroTitle': 'Work with PDFs, right in your browser',
  'landing.heroLead':
    'Open, search, copy and save PDF files. Everything runs on your device, so your files are never uploaded.',
  'landing.toolsTitle': 'PDF tools',
  'landing.toolsLead':
    'View PDFs right here. The other tools are in the Vitela apps today and are coming to the web one at a time.',
  'landing.illustrationSaved': 'Saved',
  'landing.privacyTitle': 'Your PDFs never leave your device',
  'landing.privacyBrowserTitle': 'Runs in your browser',
  'landing.privacyBrowserBody': 'The PDF engine is compiled to WebAssembly and works on your machine.',
  'landing.privacyUploadsTitle': 'No uploads, no account',
  'landing.privacyUploadsBody': 'Nothing is sent to a server, and there is nothing to sign up for.',
  'landing.privacySourceTitle': 'Open source',
  'landing.privacySourceBody': 'Licensed MIT or Apache-2.0. Anyone can read the code.',
} as const;

export const es: Translation<typeof en> = {
  'landing.heroTitle': 'Trabaja con PDF directamente en tu navegador',
  'landing.heroLead':
    'Abre, busca, copia y guarda archivos PDF. Todo se ejecuta en tu dispositivo, así que tus archivos nunca se suben.',
  'landing.toolsTitle': 'Herramientas PDF',
  'landing.toolsLead':
    'Consulta tus PDF aquí mismo. Las demás herramientas ya están en las apps de Vitela y llegarán a la web una a una.',
  'landing.illustrationSaved': 'Guardado',
  'landing.privacyTitle': 'Tus PDF nunca salen de tu dispositivo',
  'landing.privacyBrowserTitle': 'Funciona en tu navegador',
  'landing.privacyBrowserBody': 'El motor PDF está compilado a WebAssembly y funciona en tu equipo.',
  'landing.privacyUploadsTitle': 'Sin subidas ni cuentas',
  'landing.privacyUploadsBody': 'No se envía nada a ningún servidor y no hace falta registrarse.',
  'landing.privacySourceTitle': 'Código abierto',
  'landing.privacySourceBody': 'Con licencia MIT o Apache-2.0. Cualquiera puede leer el código.',
};
