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
  'protect.unprotectDialogTitle': 'Remove password',
  'protect.unprotectDetail':
    'Writes a copy that opens without a password and without restrictions. The open document stays protected.',
  'protect.unprotectAskPermissions':
    'This document was not opened with its permissions password. Only its owner can remove the protection: type the permissions password to continue.',
  'protect.unprotectPermissionsLabel': 'Permissions password',
  'protect.unprotectSigned':
    'This document is signed. Removing the password rewrites the file, so its existing digital signature will no longer verify.',
  'protect.unprotectAccept': 'Remove password',
  'protect.unprotectAcceptAnyway': 'Remove anyway',
  'protect.unprotecting': 'Removing the password…',
  'protect.unprotectNotProtected': 'This document is not password-protected.',
  'protect.unprotectPasswordMissing': 'Type the permissions password to remove the protection.',
  'protect.unprotectWrongPassword': "That is not this document's permissions password.",
  'protect.unprotectFailed': 'Could not remove the password from {name}: {reason}',
  'protect.unprotectCancelled': 'Cancelled. The password was not removed and no file was written.',
  'protect.unprotectSaved': 'Saved {name} without a password. The open document is still protected.',
  'protect.unprotectDownloaded': 'Downloaded {name} without a password. The open document is still protected.',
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
  'protect.unprotectDialogTitle': 'Quitar contraseña',
  'protect.unprotectDetail':
    'Se escribe una copia que se abre sin contraseña y sin restricciones. El documento abierto sigue protegido.',
  'protect.unprotectAskPermissions':
    'Este documento no se abrió con su contraseña de permisos. Solo su propietario puede quitar la protección: escribe la contraseña de permisos para continuar.',
  'protect.unprotectPermissionsLabel': 'Contraseña de permisos',
  'protect.unprotectSigned':
    'Este documento está firmado. Al quitar la contraseña se reescribe el archivo, así que su firma digital dejará de ser válida.',
  'protect.unprotectAccept': 'Quitar contraseña',
  'protect.unprotectAcceptAnyway': 'Quitar de todos modos',
  'protect.unprotecting': 'Quitando la contraseña…',
  'protect.unprotectNotProtected': 'Este documento no está protegido con contraseña.',
  'protect.unprotectPasswordMissing': 'Escribe la contraseña de permisos para quitar la protección.',
  'protect.unprotectWrongPassword': 'Esa no es la contraseña de permisos de este documento.',
  'protect.unprotectFailed': 'No se pudo quitar la contraseña de {name}: {reason}',
  'protect.unprotectCancelled': 'Se canceló. No se quitó la contraseña ni se escribió ningún archivo.',
  'protect.unprotectSaved': 'Guardado {name} sin contraseña. El documento abierto sigue protegido.',
  'protect.unprotectDownloaded': 'Se descargó {name} sin contraseña. El documento abierto sigue protegido.',
};
