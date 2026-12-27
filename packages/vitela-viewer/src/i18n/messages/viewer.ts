// The viewer feature's messages: its zoom and history toolbars and the pages.

import type { Translation } from '../translate';

export const en = {
  'viewer.toolbar': 'View',
  'viewer.zoomOut': 'Zoom out',
  'viewer.zoomIn': 'Zoom in',
  'viewer.zoomLevel': 'Zoom level',
  'viewer.fitWidth': 'Fit width',
  'viewer.pageOf': 'Page {page} of {total}',
  'viewer.history': 'History',
  'viewer.pages': 'Pages',
  'viewer.pageLabel': 'Page {page} of {name}',
  'viewer.renderFailed': 'Could not render this page: {reason}',
  'viewer.rail': 'Page thumbnails',
  'viewer.railPage': 'Page {page}',
  'viewer.toggleRail': 'Page thumbnails panel',
  'viewer.toggleTools': 'Tools panel',
  'viewer.resizeRail': 'Resize the page thumbnails panel',
  'viewer.resizeTools': 'Resize the tools panel',
  'viewer.closePanel': 'Close panel',
  'viewer.statusZoom': 'Zoom {zoom}%',
  'viewer.statusPageSize': '{width} × {height} mm',
  'viewer.statusPageSizeTitle': 'Size of page {page}',
} as const;

export const es: Translation<typeof en> = {
  'viewer.toolbar': 'Vista',
  'viewer.zoomOut': 'Alejar',
  'viewer.zoomIn': 'Acercar',
  'viewer.zoomLevel': 'Nivel de zoom',
  'viewer.fitWidth': 'Ajustar ancho',
  'viewer.pageOf': 'Página {page} de {total}',
  'viewer.history': 'Historial',
  'viewer.pages': 'Páginas',
  'viewer.pageLabel': 'Página {page} de {name}',
  'viewer.renderFailed': 'No se pudo mostrar esta página: {reason}',
  'viewer.rail': 'Miniaturas de las páginas',
  'viewer.railPage': 'Página {page}',
  'viewer.toggleRail': 'Panel de miniaturas',
  'viewer.toggleTools': 'Panel de herramientas',
  'viewer.resizeRail': 'Cambiar el ancho del panel de miniaturas',
  'viewer.resizeTools': 'Cambiar el ancho del panel de herramientas',
  'viewer.closePanel': 'Cerrar el panel',
  'viewer.statusZoom': 'Zoom {zoom} %',
  'viewer.statusPageSize': '{width} × {height} mm',
  'viewer.statusPageSizeTitle': 'Tamaño de la página {page}',
};
