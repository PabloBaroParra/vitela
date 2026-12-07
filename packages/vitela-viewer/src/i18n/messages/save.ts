// The save feature's messages.

import type { Translation } from '../translate';

export const en = {
  'save.button': 'Save',
  'save.saving': 'Saving…',
  'save.failed': 'Could not save {name}: {reason}',
  'save.unsaved': 'Unsaved changes.',
  'save.cancelled': 'Save cancelled.',
  'save.wrote': 'Saved over {name}.',
  'save.wroteDirty': 'Saved over {name}, but edits made while saving are not in it. Unsaved changes.',
  'save.delivered': 'Saved {name}.',
  'save.deliveredDirty': 'Saved {name}, but edits made while saving are not in it. Unsaved changes.',
  'save.copied': 'Downloaded a copy as {name}. The opened file was not changed.',
  'save.copiedDirty': 'Downloaded a copy as {name}. The opened file was not changed and still has unsaved changes.',
  'save.downloaded': 'Downloaded {name}.',
  'save.downloadedDirty': 'Downloaded {name}. The opened file still has unsaved changes.',
  'save.fellBackPermission': 'Permission to write over the opened file was refused, so {name} was downloaded instead.',
  'save.fellBackPermissionDirty':
    'Permission to write over the opened file was refused, so {name} was downloaded instead. The opened file still has unsaved changes.',
  'save.fellBackWrite': 'Could not write over the opened file, so {name} was downloaded instead.',
  'save.fellBackWriteDirty':
    'Could not write over the opened file, so {name} was downloaded instead. The opened file still has unsaved changes.',
  'save.fellBackUnverified': 'Could not check whether the opened file changed on disk, so {name} was downloaded instead.',
  'save.fellBackUnverifiedDirty':
    'Could not check whether the opened file changed on disk, so {name} was downloaded instead. The opened file still has unsaved changes.',
  'save.saveCopy': 'Save a copy',
  'save.overwrite': 'Overwrite',
  'save.changedTitle': 'This file changed on disk since you opened it',
  'save.changedBody': 'Another program changed it after it was opened. Overwriting it would lose that change.',
  'save.changedHint': 'Save a copy to keep the file on disk exactly as it is now.',
  'save.signatureTitle': "Saving will break this document's signature",
  'save.signatureBody':
    'Saving rewrites the file, so the signature no longer matches it. The signature is not removed: PDF readers will report it as invalid.',
  'save.signatureHint': 'Save a copy to leave the original file, and its valid signature, untouched.',
  'save.signatureHintCopy': 'The opened file, and its valid signature, stay untouched: only the copy is affected.',
  'save.saveAnyway': 'Save anyway',
  'save.saveCopyAnyway': 'Save copy anyway',
} as const;

export const es: Translation<typeof en> = {
  'save.button': 'Guardar',
  'save.saving': 'Guardando…',
  'save.failed': 'No se pudo guardar {name}: {reason}',
  'save.unsaved': 'Cambios sin guardar.',
  'save.cancelled': 'Guardado cancelado.',
  'save.wrote': 'Guardado sobre {name}.',
  'save.wroteDirty': 'Guardado sobre {name}, pero no incluye los cambios hechos mientras se guardaba. Cambios sin guardar.',
  'save.delivered': 'Guardado {name}.',
  'save.deliveredDirty': 'Guardado {name}, pero no incluye los cambios hechos mientras se guardaba. Cambios sin guardar.',
  'save.copied': 'Se descargó una copia como {name}. El archivo abierto no ha cambiado.',
  'save.copiedDirty': 'Se descargó una copia como {name}. El archivo abierto no ha cambiado y aún tiene cambios sin guardar.',
  'save.downloaded': 'Se descargó {name}.',
  'save.downloadedDirty': 'Se descargó {name}. El archivo abierto aún tiene cambios sin guardar.',
  'save.fellBackPermission': 'Se denegó el permiso para escribir sobre el archivo abierto, así que se descargó {name} en su lugar.',
  'save.fellBackPermissionDirty':
    'Se denegó el permiso para escribir sobre el archivo abierto, así que se descargó {name} en su lugar. El archivo abierto aún tiene cambios sin guardar.',
  'save.fellBackWrite': 'No se pudo escribir sobre el archivo abierto, así que se descargó {name} en su lugar.',
  'save.fellBackWriteDirty':
    'No se pudo escribir sobre el archivo abierto, así que se descargó {name} en su lugar. El archivo abierto aún tiene cambios sin guardar.',
  'save.fellBackUnverified':
    'No se pudo comprobar si el archivo abierto cambió en el disco, así que se descargó {name} en su lugar.',
  'save.fellBackUnverifiedDirty':
    'No se pudo comprobar si el archivo abierto cambió en el disco, así que se descargó {name} en su lugar. El archivo abierto aún tiene cambios sin guardar.',
  'save.saveCopy': 'Guardar una copia',
  'save.overwrite': 'Sobrescribir',
  'save.changedTitle': 'Este archivo cambió en el disco desde que lo abriste',
  'save.changedBody': 'Otro programa lo cambió después de abrirlo. Si lo sobrescribes, se perderá ese cambio.',
  'save.changedHint': 'Guarda una copia para dejar el archivo del disco tal como está ahora.',
  'save.signatureTitle': 'Al guardar se romperá la firma de este documento',
  'save.signatureBody':
    'Al guardar se reescribe el archivo, así que la firma deja de coincidir con él. No se elimina: los lectores de PDF la mostrarán como no válida.',
  'save.signatureHint': 'Guarda una copia para dejar intactos el archivo original y su firma válida.',
  'save.signatureHintCopy': 'El archivo abierto y su firma válida quedan intactos: solo se ve afectada la copia.',
  'save.saveAnyway': 'Guardar de todos modos',
  'save.saveCopyAnyway': 'Guardar la copia de todos modos',
};
