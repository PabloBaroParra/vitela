// The forms feature's messages.

import type { Translation } from '../translate';

export const en = {
  'forms.toggle': 'Forms',
  'forms.panelTitle': 'Form fields',
  'forms.closePanel': 'Close form fields',
  'forms.loading': 'Loading form fields…',
  'forms.none': 'This document has no form fields.',
  'forms.readOnly': 'This document does not allow its form fields to be filled in.',
  'forms.page': 'Page {page}',
  'forms.listFailed': 'Could not list the form fields: {reason}',
  'forms.retry': 'Try again',
  'forms.noChoice': '(None)',
} as const;

export const es: Translation<typeof en> = {
  'forms.toggle': 'Formularios',
  'forms.panelTitle': 'Campos de formulario',
  'forms.closePanel': 'Cerrar campos de formulario',
  'forms.loading': 'Cargando campos de formulario…',
  'forms.none': 'Este documento no tiene campos de formulario.',
  'forms.readOnly': 'Este documento no permite rellenar sus campos de formulario.',
  'forms.page': 'Página {page}',
  'forms.listFailed': 'No se pudieron mostrar los campos de formulario: {reason}',
  'forms.retry': 'Reintentar',
  'forms.noChoice': '(Ninguna)',
};
