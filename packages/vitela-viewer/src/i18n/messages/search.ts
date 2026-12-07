// The search feature's messages.

import type { Translation } from '../translate';

export const en = {
  'search.searching': 'Searching…',
  'search.noMatches': 'No matches',
  'search.position': '{current} of {total}',
  'search.failed': 'Search failed: {reason}',
} as const;

export const es: Translation<typeof en> = {
  'search.searching': 'Buscando…',
  'search.noMatches': 'Sin coincidencias',
  'search.position': '{current} de {total}',
  'search.failed': 'No se pudo buscar: {reason}',
};
