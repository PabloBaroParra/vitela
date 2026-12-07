// The app shell's messages: header, footer, the engine's status.

import type { Translation } from '@vitela/viewer';

export const en = {
  'shell.engineLoading': 'Loading the PDF engine…',
  'shell.engineFailed': 'The PDF engine failed to load: {reason}',
  'shell.projectNav': 'Project',
  'shell.sourceCode': 'Source code',
  'shell.footerLicence': 'Vitela is open source, licensed MIT or Apache-2.0.',
  'shell.viewOnGitHub': 'View on GitHub',
} as const;

export const es: Translation<typeof en> = {
  'shell.engineLoading': 'Cargando el motor PDF…',
  'shell.engineFailed': 'No se pudo cargar el motor PDF: {reason}',
  'shell.projectNav': 'Proyecto',
  'shell.sourceCode': 'Código fuente',
  'shell.footerLicence': 'Vitela es código abierto, con licencia MIT o Apache-2.0.',
  'shell.viewOnGitHub': 'Ver en GitHub',
};
