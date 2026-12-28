// The certificate-signing feature's messages (T-277). The Spanish wording
// follows the Linux shell's signing strings (apps/linux-gtk/locales/es.ftl).

import type { Translation } from '../translate';

export const en = {
  'certificate.dialogTitle': 'Sign with a certificate',
  'certificate.fileLabel': 'Signing certificate (.pfx, .p12)',
  'certificate.passwordLabel': 'Certificate password',
  'certificate.reasonLabel': 'Reason (optional)',
  'certificate.locationLabel': 'Location (optional)',
  'certificate.detail':
    'The certificate and its password stay in this browser tab and are never stored. After unlocking it, click a page to place the signature.',
  'certificate.pendingEdits': 'Your unsaved changes are saved into the signed file.',
  'certificate.unlock': 'Unlock',
  'certificate.unlocking': 'Reading certificate file...',
  'certificate.noFile': 'Choose a certificate file.',
  'certificate.wrongPassword': 'The password is incorrect, or the file is not a valid PKCS#12 certificate.',
  'certificate.noIdentities': 'This certificate file has no usable signing identities.',
  'certificate.readFailed': 'Could not read the certificate file: {reason}',
  'certificate.placing': 'Click a page to place the signature of {name}.',
  'certificate.signing': 'Signing PDF...',
  'certificate.saved': 'Signed and saved {name}. Changes made from now on are not covered by the signature.',
  'certificate.downloaded': 'Signed and downloaded {name}. Changes made from now on are not covered by the signature.',
  'certificate.cancelled': 'Signing cancelled.',
  'certificate.failed': 'Could not sign {name}: {reason}',
  'certificate.pageChanged': 'The page changed before the signature could be placed. Nothing was signed.',
  'certificate.signedBy': 'Digitally signed by {name}',
  'certificate.dateLine': 'Date: {date}',
  'certificate.reasonLine': 'Reason: {reason}',
  'certificate.locationLine': 'Location: {location}',
} as const;

export const es: Translation<typeof en> = {
  'certificate.dialogTitle': 'Firmar con un certificado',
  'certificate.fileLabel': 'Certificado de firma (.pfx, .p12)',
  'certificate.passwordLabel': 'Contraseña del certificado',
  'certificate.reasonLabel': 'Motivo (opcional)',
  'certificate.locationLabel': 'Lugar (opcional)',
  'certificate.detail':
    'El certificado y su contraseña se quedan en esta pestaña del navegador y nunca se guardan. Después de desbloquearlo, haz clic en una página para colocar la firma.',
  'certificate.pendingEdits': 'Tus cambios sin guardar se incluyen en el archivo firmado.',
  'certificate.unlock': 'Desbloquear',
  'certificate.unlocking': 'Leyendo el archivo de certificado...',
  'certificate.noFile': 'Elige un archivo de certificado.',
  'certificate.wrongPassword': 'La contraseña no es correcta o el archivo no es un certificado PKCS#12 válido.',
  'certificate.noIdentities': 'Este archivo de certificado no contiene identidades de firma utilizables.',
  'certificate.readFailed': 'No se pudo leer el archivo de certificado: {reason}',
  'certificate.placing': 'Haz clic en una página para colocar la firma de {name}.',
  'certificate.signing': 'Firmando el PDF...',
  'certificate.saved':
    'Firmado y guardado {name}. Los cambios que hagas a partir de ahora no estarán cubiertos por la firma.',
  'certificate.downloaded':
    'Firmado y descargado {name}. Los cambios que hagas a partir de ahora no estarán cubiertos por la firma.',
  'certificate.cancelled': 'Firma cancelada.',
  'certificate.failed': 'No se pudo firmar {name}: {reason}',
  'certificate.pageChanged': 'La página cambió antes de poder colocar la firma. No se firmó nada.',
  'certificate.signedBy': 'Firmado digitalmente por {name}',
  'certificate.dateLine': 'Fecha: {date}',
  'certificate.reasonLine': 'Motivo: {reason}',
  'certificate.locationLine': 'Lugar: {location}',
};
