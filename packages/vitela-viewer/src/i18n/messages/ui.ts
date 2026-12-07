// The shared UI pieces' messages, and words several toolbars use.

import type { Translation } from '../translate';

export const en = {
  'ui.screen': 'Screen',
  'ui.undo': 'Undo',
  'ui.redo': 'Redo',
} as const;

export const es: Translation<typeof en> = {
  'ui.screen': 'Pantalla',
  'ui.undo': 'Deshacer',
  'ui.redo': 'Rehacer',
};
