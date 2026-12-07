// The home page's Recent list (T-272). Spanish wording follows the Linux
// app's Home (apps/linux-gtk/locales/es.ftl, `home-recent-*`).

import type { Translation } from '@vitela/viewer';

export const en = {
  'recent.title': 'Recent',
  'recent.lead': 'PDFs you opened here, on this device. Removing one takes it off this list only; the file stays where it is.',
  'recent.clear': 'Clear Recent',
  'recent.open': 'Open {name}',
  'recent.remove': 'Remove {name} from Recent',
  'recent.pages': { one: '{count} page', other: '{count} pages' },
  'recent.openedToday': 'Opened today, {time}',
  'recent.openedYesterday': 'Opened yesterday, {time}',
  'recent.openedOn': 'Opened {date}',
  'recent.missing': '{name} is no longer where it was: it was moved, renamed or deleted. You can remove it from Recent.',
  'recent.denied': 'Vitela was not allowed to open {name}. Try again, or remove it from Recent.',
  'recent.unreadable': 'Could not read {name}: {reason}',
} as const;

export const es: Translation<typeof en> = {
  'recent.title': 'Recientes',
  'recent.lead': 'Los PDF que abriste aquí, en este dispositivo. Quitar uno solo lo saca de esta lista; el archivo sigue donde está.',
  'recent.clear': 'Vaciar Recientes',
  'recent.open': 'Abrir {name}',
  'recent.remove': 'Quitar {name} de Recientes',
  'recent.pages': { one: '{count} página', other: '{count} páginas' },
  'recent.openedToday': 'Abierto hoy, {time}',
  'recent.openedYesterday': 'Abierto ayer, {time}',
  'recent.openedOn': 'Abierto el {date}',
  'recent.missing': '{name} ya no está donde estaba: se movió, se renombró o se eliminó. Puedes quitarlo de Recientes.',
  'recent.denied': 'Vitela no tiene permiso para abrir {name}. Vuelve a intentarlo o quítalo de Recientes.',
  'recent.unreadable': 'No se pudo leer {name}: {reason}',
};
