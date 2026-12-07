// The protect feature's messages.

import type { Translation } from '../translate';

export const en = {
  'protect.protecting': 'Protecting…',
  'protect.failed': 'Could not protect {name}: {reason}',
  'protect.cancelled': 'Protection cancelled. No file was written.',
  'protect.saved': 'Saved {name}, protected with a password. The open document is not protected.',
  'protect.downloaded': 'Downloaded {name}, protected with a password. The open document is not protected.',
  'protect.dialogTitle': 'Protect with a password',
  'protect.openLabel': 'Password to open the document',
  'protect.permissionsLabel': 'Permissions password',
  'protect.detail':
    'Use different passwords. The permissions password controls changes after the document is opened. Writes a protected copy; the open document stays as it is.',
  'protect.signed':
    'This document is signed. Applying password protection rewrites the file, so its existing digital signature will no longer verify.',
  'protect.accept': 'Protect',
  'protect.acceptAnyway': 'Protect anyway',
} as const;

export const es: Translation<typeof en> = {
  'protect.protecting': 'Protegiendo…',
  'protect.failed': 'No se pudo proteger {name}: {reason}',
  'protect.cancelled': 'Protección cancelada. No se escribió ningún archivo.',
  'protect.saved': 'Guardado {name}, protegido con contraseña. El documento abierto no está protegido.',
  'protect.downloaded': 'Se descargó {name}, protegido con contraseña. El documento abierto no está protegido.',
  'protect.dialogTitle': 'Proteger con contraseña',
  'protect.openLabel': 'Contraseña para abrir el documento',
  'protect.permissionsLabel': 'Contraseña de permisos',
  'protect.detail':
    'Usa contraseñas distintas. La contraseña de permisos controla los cambios una vez abierto el documento. Se escribe una copia protegida; el documento abierto se queda como está.',
  'protect.signed':
    'Este documento está firmado. Al protegerlo con contraseña se reescribe el archivo, así que su firma digital dejará de ser válida.',
  'protect.accept': 'Proteger',
  'protect.acceptAnyway': 'Proteger de todos modos',
};
