# Spanish strings for the Windows (WinUI) shell. Must define exactly the same
# message ids as en.ftl (a facade test enforces it). Shared keys keep the GTK
# shell's Spanish (apps/linux-gtk/locales/es.ftl) verbatim.

## Home: header

home-search-placeholder = Buscar archivos recientes y herramientas
home-open-file = Abrir PDF…
home-open-file-tooltip = Abrir un PDF (Ctrl+O)

## Home: welcome and drop zone

home-welcome-title = Te damos la bienvenida a Vitela
home-welcome-subtitle = Tu espacio de trabajo PDF, rápido y privado.
home-start-task = Empieza una tarea nueva
home-drop-prompt = Arrastra y suelta un PDF aquí
home-drop-hint = o haz clic en cualquier parte de esta zona para abrir uno
home-select-file = Seleccionar archivo
home-drop-not-local = Aquí solo se pueden soltar archivos locales.
home-drop-not-pdf = Desde la pantalla de inicio solo se pueden abrir archivos PDF.

## Home: recent documents

home-recent-title = Recientes
home-recent-today = Hoy
home-recent-yesterday = Ayer
home-recent-earlier = Anteriores
home-recent-empty = Aún no hay documentos recientes. Abre un PDF y aparecerá aquí.
home-recent-no-match = Ningún documento reciente coincide con la búsqueda.
home-recent-open-card = Abrir { $name }
home-recent-remove = Quitar de Recientes
home-recent-remove-failed = No se pudo quitar { $name } de Recientes.
home-recent-opened-today = Abierto hoy, { $time }
home-recent-opened-yesterday = Abierto ayer, { $time }
home-recent-opened-on = Abierto el { $date }
home-recent-page-count =
    { $count ->
        [one] { $count } página
       *[other] { $count } páginas
    }

## Home: tool grid

home-tools-title = Herramientas
home-tool-unavailable = Aún no disponible
home-tool-edit = Editar
home-tool-edit-description = Reescribe texto y reemplaza imágenes
home-tool-annotate = Anotar
home-tool-annotate-description = Resalta, dibuja y añade notas
home-tool-sign = Firmar
home-tool-sign-description = Firma con un certificado, una tarjeta o un token
home-tool-organize = Organizar
home-tool-organize-description = Reordena y elimina páginas
home-tool-compress = Comprimir
home-tool-compress-description = Guarda una copia más pequeña del archivo
home-tool-protect = Proteger
home-tool-protect-description = Exige una contraseña para abrir el documento

## Home: quick actions

home-quick-actions-title = Acciones rápidas
home-quick-new-blank = Nuevo PDF en blanco
home-quick-open = Abrir PDF…
home-quick-sample = Abrir el ejemplo

## Home: keyboard shortcuts

home-shortcuts-title = Atajos de teclado
home-shortcut-open = Abrir PDF…
home-shortcut-new = Nuevo
home-shortcut-save = Guardar
home-shortcut-find = Buscar
home-shortcut-print = Imprimir
home-shortcut-command-palette = Paleta de comandos
shortcuts-move-page-earlier = Mover la página antes en Organizar
shortcuts-move-page-later = Mover la página después en Organizar
shortcuts-page-field = Escribir un número de página
shortcuts-show-annotations = Mostrar u ocultar las anotaciones
shortcuts-next-page = Ir a la página siguiente
shortcuts-previous-page = Ir a la página anterior

## Home: version footer

home-version = Vitela { $version }
home-version-dev = desarrollo

## Home: Windows only

home-return-to-document = Volver al documento
home-recent-files = Archivos recientes

## Mode bar (top of the window)

mode-bar-sections = Secciones de Vitela
mode-home = Inicio
mode-edit = Editar
mode-annotate = Anotar
mode-organize = Organizar
mode-sign = Firmar
mode-protect = Proteger

## Editor: toolbar groups (accessible names)

editor-group-document = Documento
editor-group-output = Salida
editor-group-history = Historial
editor-group-position = Posición
editor-group-zoom = Zoom
editor-group-fit = Ajuste
editor-group-panels = Paneles
editor-group-find = Buscar

## Editor: document commands, navigation and search

editor-open = Abrir PDF…
editor-open-short = Abrir
editor-open-tooltip = Abrir PDF… (Ctrl+O)
editor-sample = Abrir ejemplo
editor-sample-plain = Ejemplo de Vitela
# Keep the sample passwords unchanged: users enter them to open the files.
editor-sample-aes128 = Ejemplo AES-128 (user-aes-pass)
editor-sample-rc4128 = Ejemplo RC4-128 (user-rc4-pass)
editor-save = Guardar como…
editor-save-tooltip = Guardar como… (Ctrl+S)
editor-print = Imprimir
editor-print-tooltip = Imprimir (Ctrl+P)
editor-export = Exportar imágenes
editor-export-tooltip = Exportar páginas como imágenes
editor-undo = Deshacer
editor-redo = Rehacer
editor-page-position-tooltip = Página actual / total de páginas
editor-page-field-tooltip = Escribe un número de página y pulsa Intro (Ctrl+L)
editor-page-of = de { $total }
editor-zoom-level = Nivel de zoom
view-show-annotations = Mostrar anotaciones
# $keys (String) - the shortcut, as "Ctrl+Shift+H".
view-annotations-hidden = Anotaciones ocultas. { $keys } las vuelve a mostrar.
view-annotations-shown = Anotaciones visibles.
editor-pages-canvas = Páginas del documento
canvas-page-name = Página { $page } de { $total }
editor-zoom-out = Alejar
editor-zoom-in = Acercar
editor-fit-width = Ajustar al ancho
editor-fit-page = Ajustar a la página
editor-pages = Páginas
editor-tools = Herramientas
editor-find = Buscar en el documento
editor-find-tooltip = Buscar en el documento (Ctrl+F)
editor-search-document = Buscar en el documento
editor-find-previous = Coincidencia anterior
editor-find-next = Coincidencia siguiente
editor-find-hint = Distingue mayúsculas y minúsculas. Pulsa Intro para buscar.
editor-idle-status = Elige un archivo PDF para verlo.
editor-idle-status-sample = Elige un archivo PDF para verlo o abre el ejemplo integrado.
editor-tools-panel = Herramientas y propiedades

## Mode bar: Windows only (the rail also lists Recent and My files)

mode-recent = Recientes
mode-files = Mis archivos
mode-edit-pdf = Editar PDF
mode-organize-pages = Organizar páginas

## Editor: Windows only toolbar commands, groups and page navigation

editor-share = Compartir
editor-share-tooltip = Enviar una copia con Uso compartido en proximidad, Vínculo móvil u otra aplicación
editor-undo-tooltip = Deshacer (Ctrl+Z)
editor-redo-tooltip = Rehacer (Ctrl+Y)
editor-pages-tooltip = Mostrar u ocultar la lista de páginas
editor-tools-tooltip = Mostrar u ocultar las herramientas
editor-group-page-navigation = Navegación por páginas
editor-group-more-tools = Más herramientas del documento
editor-group-document-title = Título del documento
editor-first-page = Primera página
editor-first-page-tooltip = Ir a la primera página del documento (Ctrl+Home)
editor-previous-page = Página anterior
editor-previous-page-tooltip = Ir a la página anterior a la visible (Ctrl+Up)
editor-next-page = Página siguiente
editor-next-page-tooltip = Ir a la página siguiente a la visible (Ctrl+Down)
editor-last-page = Última página
editor-last-page-tooltip = Ir a la última página del documento (Ctrl+End)
editor-go-to-page = Ir a la página
editor-go-to-page-tooltip = Saltar a una página por su número (Ctrl+G)
editor-protect = Proteger
editor-compress = Comprimir
editor-extract-pages = Extraer páginas
editor-split-pages = Dividir PDF
editor-split-pages-tooltip = Dividir el documento en varios PDF
editor-organize = Organizar
editor-organize-tooltip = Mover, girar o eliminar páginas
editor-find-submit = Buscar
editor-no-document = No hay ningún documento abierto
editor-empty-state = Suelta aquí un PDF para abrirlo o prueba el ejemplo integrado.

## Pages sidebar and side-column dividers: Windows only

editor-page-item = Página { $page }
editor-resize-pages = Cambiar el tamaño de la lista de páginas
editor-resize-pages-tooltip = Arrastra para cambiar el tamaño de la lista de páginas o plegarla, o usa las flechas izquierda y derecha cuando tenga el foco
editor-resize-tools = Cambiar el tamaño del panel de herramientas
editor-resize-tools-tooltip = Arrastra para cambiar el tamaño del panel de herramientas o plegarlo, o usa las flechas izquierda y derecha cuando tenga el foco
editor-go-to-page-number = Número de página (1–{ $total })
editor-go-to-page-go = Ir
editor-go-to-page-cancel = Cancelar

## Protect: Windows only

# Status line when the rail's Protect is chosen on a document that forbids it.
protect-forbidden = Este documento no permite cambiar su protección.

## Organize: shared with the editor toolbar's Extract pages

organize-extract-tooltip = Guardar las páginas elegidas como un PDF nuevo

## Search: Windows only

search-result = Página { $page }: { $text }
search-navigate-failed = No se pudo ir a la coincidencia: { $error }

## Search: status messages

search-enter-text = Introduce el texto que quieras buscar.
search-open-first = Abre un PDF antes de buscar.
search-running = Buscando «{ $query }»...
search-no-matches = No hay coincidencias para «{ $query }».
search-failed = No se pudo buscar: { $error }
search-match = Coincidencia { $index } de { $total } para «{ $query }».

## Tools panel: page headings

tools-comments = Comentarios
tools-annotations = Anotaciones
tools-comments-unavailable = Los comentarios aún no están disponibles en esta versión.

## Document properties: labels and edit results

metadata-heading = Propiedades del documento
metadata-pages = Páginas
metadata-title = Título
metadata-author = Autor
metadata-subject = Asunto
metadata-keywords = Palabras clave
metadata-creator = Creador
metadata-producer = Productor
metadata-created = Creado
metadata-modified = Modificado
# Display hint only: the accepted date/time format stays YYYY-MM-DD HH:MM:SS.
metadata-date-placeholder = AAAA-MM-DD HH:MM:SS
metadata-open-first = Abre un PDF antes de editar sus propiedades.
metadata-unchanged = No hay cambios que registrar.
metadata-updated = Propiedades del documento actualizadas. Los cambios están pendientes de guardar.
metadata-invalid-date = Fecha no válida; se ha restaurado el valor anterior: { $error }

## Tools panel: Windows only tabs (the GTK shell had them until its panel was
## redesigned; same keys and Spanish as its #542)

tools-pages = Páginas de herramientas
tools-tab-edit = Editar
tools-tab-annotate = Anotar
tools-tab-comments = Comentarios
tools-tab-fill-sign = Rellenar y firmar

## Document properties: Windows only

metadata-pages-value = Páginas: { $count }
metadata-pages-none = Páginas: —
metadata-forbidden = Este documento no permite cambiar sus metadatos.

## Annotate: tool buttons and controls

annotate-tool-highlight = Resaltado
annotate-tool-underline = Subrayado
annotate-tool-strikeout = Tachado
annotate-tool-ink = Tinta
annotate-tool-note = Nota
annotate-tool-text-box = Cuadro de texto
annotate-tool-shape = Forma
annotate-tool-stamp = Sello
annotate-previous = Anotación anterior
annotate-nudge = Desplazar
annotate-grow = Agrandar
annotate-restyle = Cambiar estilo
annotate-delete = Eliminar
annotate-menu-recolor = Cambiar color
annotate-menu-other-color = Otro color…
annotate-menu-duplicate = Duplicar
annotate-duplicated = Anotación duplicada. Los cambios están pendientes de guardar.
annotate-color-title = Elegir el color de la anotación
annotate-stroke-width = Grosor de trazo
annotate-opacity = Opacidad
annotate-dash = Estilo de línea
annotate-dash-solid = Continua
annotate-dash-dashed = Discontinua
annotate-dash-dotted = Punteada

## Annotate: status messages and refusals

annotate-stamp-added = Sello de imagen añadido. Los cambios están pendientes de guardar.
annotate-undone-pending = Cambio deshecho. Los cambios están pendientes de guardar.
annotate-redone-pending = Cambio rehecho. Los cambios están pendientes de guardar.
annotate-edited = Anotación editada. Los cambios están pendientes de guardar.
annotate-markup-applied = Anotación ({ $tool }) aplicada al texto seleccionado. Los cambios están pendientes de guardar.
annotate-moved = Anotación movida. Los cambios están pendientes de guardar.
annotate-resized = Anotación redimensionada. Los cambios están pendientes de guardar.
annotate-restyled = Estilo de la anotación cambiado. Los cambios están pendientes de guardar.

## Annotate: note and text box dialogs

annotate-note-canceled = Colocación de la nota cancelada.
# $page (Number) - one-based page number.
annotate-note-title = Añadir nota — página { $page }
annotate-note-text = Texto de la nota
annotate-dialog-cancel = Cancelar
annotate-dialog-add = Añadir
annotate-dialog-save = Guardar
annotate-dialog-text = Texto
annotate-text-box-add-canceled = Colocación del cuadro de texto cancelada.
annotate-text-box-edit-canceled = Edición del cuadro de texto cancelada.
# $page (Number) - one-based page number.
annotate-text-box-add-title = Añadir cuadro de texto — página { $page }
annotate-text-box-added = Cuadro de texto añadido. Los cambios están pendientes de guardar.
annotate-text-box-edited = Cuadro de texto editado. Los cambios están pendientes de guardar.

## Annotate: Windows only (toolbar commands, numeric geometry dialogs, note reading)

annotate-pointer = Puntero
annotate-keep-tool = Mantener herramienta seleccionada
annotate-keep-tool-tooltip = Mantén activa la herramienta de anotación después de colocar cada anotación, hasta que elijas otra herramienta, vuelvas a pulsarla o pulses Escape
annotate-text-box-tooltip = Haz clic o arrastra en una página para añadir un cuadro de texto
annotate-previous-tooltip = Selecciona la anotación anterior, incluidas las que quedan debajo de otras
annotate-next = Anotación siguiente
annotate-next-tooltip = Selecciona la anotación siguiente, incluidas las que quedan debajo de otras
annotate-edit-text-box = Editar cuadro de texto
annotate-edit-text-box-tooltip = Reescribe el cuadro de texto seleccionado
annotate-read-note = Leer nota
annotate-read-note-tooltip = Lee la nota seleccionada sin cambiar el documento
annotate-nudge-tooltip = Desplaza la anotación seleccionada
annotate-move = Mover anotación
annotate-move-tooltip = Establece la X y la Y de la anotación seleccionada en puntos PDF
annotate-grow-tooltip = Agranda la anotación seleccionada
annotate-resize = Cambiar tamaño de la anotación
annotate-resize-tooltip = Establece el ancho y el alto de la anotación seleccionada en puntos PDF
annotate-pointer-mode = Modo puntero.
annotate-text-box-armed = Herramienta Cuadro de texto activada. Haz clic o arrastra en una página para colocarlo.
annotate-armed = Herramienta { $tool } activada. Arrastra en una página para colocar la anotación.
annotate-ink-needs-drag-not-tap = La tinta se dibuja arrastrando, no con un toque.
annotate-image-unsupported = La imagen no es un PNG o JPEG compatible.
annotate-stamp-canceled = Colocación del sello cancelada.
annotate-stamp-unreadable = No se pudo leer la imagen de sello seleccionada.
annotate-selected-on-page = Anotación { $id } de la página { $page } seleccionada.
annotate-move-title = Mover anotación — página { $page }
annotate-move-explanation = Coloca la esquina inferior izquierda de la anotación en el espacio PDF sin rotar. X aumenta hacia la derecha; Y aumenta hacia arriba. El tamaño no cambia.
annotate-position-unchanged = La posición de la anotación no ha cambiado.
annotate-resize-title = Cambiar tamaño de la anotación — página { $page }
annotate-resize-explanation = La anotación mantiene su origen actual en el espacio PDF. El ancho y el alto son independientes; los sellos se estiran para ajustarse.
annotate-dimensions-unchanged = Las dimensiones de la anotación no han cambiado.
annotate-note-read-title = Nota — página { $page }
annotate-dialog-close = Cerrar
annotate-text-box-edit-page-title = Editar cuadro de texto — página { $page }

## Color dialog: Windows only (shared by annotations and form fields)

editor-color-choose = Elegir
editor-color-cancel = Cancelar

## Numeric geometry dialogs: Windows only (annotations, images and text)

geometry-x = X (pt)
geometry-y = Y (pt)
geometry-width = Ancho (pt)
geometry-height = Alto (pt)
geometry-move = Mover
geometry-resize = Cambiar tamaño
geometry-cancel = Cancelar

## Shared refusals: document permissions and editable-model availability

refusal-content-forbidden = Este documento no permite cambiar su contenido.

## Edit PDF: panel controls, tooltips and gesture hints

edit-heading = Editar PDF
edit-card-text = Texto
edit-card-images = Imágenes
edit-card-shapes = Formas
edit-card-pages = Páginas
edit-mode = Editar contenido
edit-insert-text = Insertar texto
edit-insert-text-tooltip = Haz clic en la página para colocar un nuevo cuadro de texto
edit-delete-text = Eliminar texto
edit-insert-image = Insertar imagen
edit-insert-image-tooltip = Haz clic en la página para insertar una imagen
edit-replace-image = Reemplazar imagen
edit-replace-image-tooltip = Sustituye la imagen seleccionada por un archivo del disco
edit-delete-image = Eliminar imagen
edit-delete-image-tooltip = Elimina de la página la imagen seleccionada
edit-delete-shape = Eliminar forma
edit-watermark = Añadir marca de agua
edit-watermark-hint = La marca de agua se incorpora al contenido de las páginas y se deshace en un solo paso.
edit-no-document = Abre un PDF para editar el texto y las imágenes de sus páginas.
edit-text-selected = Texto seleccionado: arrástralo para moverlo, pulsa Supr para eliminarlo o haz doble clic o pulsa F2 para reescribirlo.
edit-no-image-selected = Haz clic en una imagen de la página para seleccionarla.
edit-image-selected = Imagen seleccionada: puedes reemplazarla o eliminarla.

## Edit PDF: mode activation messages

edit-insert-text-armed = Inserción de texto activada: haz clic en la página para colocar un nuevo cuadro de texto.
edit-insert-image-armed = Inserción de imágenes activada: haz clic en la página para insertar una imagen.

## Edit PDF: content edit results and refusals

edit-cancelled = Edición cancelada.

## Edit PDF: multi-select and content clipboard

edit-multi-nothing = No hay nada que seleccionar ahí.
edit-multi-cleared = Selección borrada.

## Edit PDF: Windows only (panel wording, numeric geometry dialogs, statuses
## that end in "Save to keep the change.")

edit-description-text-images = Modifica el texto y las imágenes que ya están en la página.
edit-mode-run-tooltip = Activa la edición de contenido y haz clic en un fragmento de texto de la página
edit-delete-text-run-tooltip = Elimina de la página el fragmento de texto que estás editando (no es un borrado seguro)
edit-watermark-picture-tooltip = Aplica el mismo texto o imagen en las páginas que elijas
edit-delete-shape-line-tooltip = Elimina de la página la línea o el recuadro seleccionado
edit-resize-image = Cambiar tamaño de imagen
edit-resize-image-tooltip = Cambia el tamaño de una imagen del contenido de la página visible
edit-move-image = Mover imagen
edit-move-image-tooltip = Mueve una imagen del contenido de la página visible
edit-move-text = Mover texto
edit-move-text-tooltip = Mueve un fragmento de texto de la página visible
edit-no-pages = Este PDF no tiene páginas que editar.
edit-busy = Espera mientras se actualiza el documento.
edit-return-to-document = Vuelve al documento para editar su texto y sus imágenes.
edit-text-run-hint = Haz clic en un fragmento de texto para reescribirlo en su sitio.
edit-text-run-selected = Fragmento de texto seleccionado: elimínalo o reescríbelo en su sitio.
edit-no-text-selected-retype = Haz clic en el texto para seleccionarlo; haz doble clic para reescribirlo en su sitio.
edit-image-pending-edit = Esta imagen tiene un cambio sin guardar: puedes moverla, cambiar su tamaño o eliminarla. Guarda antes de reemplazarla.
edit-image-page-changed = La página ha cambiado: vuelve a seleccionar la imagen.
edit-no-shape-selected-line = Haz clic en una línea o en el borde de un recuadro para seleccionarlo.
edit-shape-selected-resize = Forma seleccionada: arrástrala, arrastra una esquina para cambiar su tamaño o pulsa Supr.
edit-shape-page-changed = La página ha cambiado: vuelve a seleccionar la forma.
edit-content-editing-off = Edición de contenido desactivada.
edit-content-editing-armed = Edición de contenido activada: haz clic en el texto para seleccionarlo o haz doble clic para reescribirlo.
edit-content-editing-armed-run = Edición de contenido activada: haz clic en un fragmento de texto para reescribirlo.
edit-no-editable-text = Ahí no hay texto editable: haz clic en una palabra para reescribirla.
edit-retype-hint = Escribe para editar el texto; Esc lo deja como estaba.
edit-retype-paragraph-hint = Escribe para editar el párrafo; Intro añade una línea, Ctrl+Intro lo aplica y Esc lo deja como estaba.
edit-retype-substituted = Escribe el texto de sustitución; usará Helvetica. Esc lo deja como estaba.
edit-font-substitution-title = ¿Reemplazar la fuente de este texto?
edit-font-substitution-body = Este PDF usa una fuente compuesta que no se puede reescribir con seguridad. Al editarlo, este texto pasará a usar Helvetica y conservará su posición y tamaño. Su aspecto puede cambiar ligeramente.
edit-font-substitution-accept = Reemplazar la fuente y editar
edit-font-substitution-cancel = Cancelar
edit-insert-text-typing = Escribe el texto nuevo: Intro lo inserta, Esc cancela.
edit-insertion-cancelled = Inserción cancelada.
edit-text-changed-before-delete = El texto ha cambiado. Vuelve a hacer clic en el fragmento antes de eliminarlo.
edit-image-unreadable = No se pudo leer la imagen seleccionada.
edit-text-updated-save = Texto actualizado. Guarda para conservar el cambio.
edit-text-inserted-save = Texto insertado. Guarda para conservar el cambio.
edit-text-moved-save = Texto movido. Guarda para conservar el cambio.
edit-text-deleted-save = Texto eliminado. Guarda para conservar el cambio.
edit-image-inserted-save = Imagen insertada. Guarda para conservar el cambio.
edit-image-replaced-save = Imagen reemplazada. Guarda para conservar el cambio.
edit-image-moved-save = Imagen movida. Guarda para conservar el cambio.
edit-image-resized-save = Imagen redimensionada. Guarda para conservar el cambio.
edit-image-deleted-save = Imagen eliminada. Guarda para conservar el cambio.
edit-shape-moved-save = Forma movida. Guarda para conservar el cambio.
edit-shape-resized-save = Forma redimensionada. Guarda para conservar el cambio.
edit-shape-deleted-save = Forma eliminada. Guarda para conservar el cambio.
edit-selection-moved-save = Selección movida. Guarda para conservar el cambio.
edit-selection-deleted-save = Selección eliminada. Guarda para conservar el cambio.
edit-items-selected =
    { $count ->
        [one] { $count } elemento seleccionado: arrástralo dentro del recuadro discontinuo para moverlo, pulsa Supr para eliminarlo o Mayús+clic para añadir o quitar uno.
       *[other] { $count } elementos seleccionados: arrástralos dentro del recuadro discontinuo para moverlos, pulsa Supr para eliminarlos o Mayús+clic para añadir o quitar uno.
    }
edit-clipboard-cut-hint = Cortado. Señala dónde debe ir y pulsa Ctrl+V.
edit-clipboard-copied-hint =
    { $count ->
        [one] { $count } elemento copiado. Señala dónde debe ir y pulsa Ctrl+V.
       *[other] { $count } elementos copiados. Señala dónde deben ir y pulsa Ctrl+V.
    }
edit-clipboard-pasted-hint = Pegado. Arrástralo a su sitio o guarda para conservar el cambio.
edit-clipboard-pasted-count =
    { $count ->
        [one] { $count } elemento pegado: arrástralo dentro del recuadro discontinuo para colocarlo.
       *[other] { $count } elementos pegados: arrástralos dentro del recuadro discontinuo para colocarlos.
    }
edit-inspector-text = Texto · Página { $page }
edit-inspector-image = Imagen · Página { $page }
edit-inspector-shape = Forma · Página { $page }
edit-inspector-group = Selección · Página { $page }
edit-inspector-x = X
edit-inspector-y = Y
edit-inspector-width = An
edit-inspector-height = Al
edit-inspector-x-name = Posición X desde el borde izquierdo de la página, en { $unit }
edit-inspector-y-name = Posición Y desde el borde superior de la página, en { $unit }
edit-inspector-width-name = Ancho, en { $unit }
edit-inspector-height-name = Alto, en { $unit }
edit-inspector-lock = Mantener proporciones
edit-inspector-invalid = Ese valor dejaría la selección fuera de la página o demasiado pequeña. Se ha restaurado el campo.
edit-inspector-center = Centrar en la página
edit-inspector-center-horizontal = Centrar horizontalmente en la página
edit-inspector-center-vertical = Centrar verticalmente en la página
edit-inspector-already-centered = La selección ya está centrada así.
edit-inspector-align = Alinear
edit-inspector-align-left = Alinear bordes izquierdos
edit-inspector-align-center = Centrar horizontalmente
edit-inspector-align-right = Alinear bordes derechos
edit-inspector-align-top = Alinear bordes superiores
edit-inspector-align-middle = Centrar verticalmente
edit-inspector-align-bottom = Alinear bordes inferiores
edit-inspector-aligned = Selección alineada.
edit-inspector-already-aligned = La selección ya está alineada así.
edit-inspector-distribute = Repartir
edit-inspector-distribute-horizontal = Repartir en horizontal con huecos iguales
edit-inspector-distribute-vertical = Repartir en vertical con huecos iguales
edit-inspector-distributed = Selección repartida.
edit-inspector-already-distributed = La selección ya está repartida así.
edit-inspector-match = Igualar tamaño
edit-inspector-match-width = Igualar ancho: las imágenes y formas toman el ancho de la más ancha (el texto no cambia)
edit-inspector-match-height = Igualar alto: las imágenes y formas toman el alto de la más alta (el texto no cambia)
edit-inspector-matched = Tamaños igualados.
edit-inspector-already-matched = Las imágenes y formas ya tienen ese tamaño.
edit-inspector-match-too-small = El elemento más grande no llega al tamaño mínimo de un elemento, así que no se ha cambiado nada.
nudge-off-page = La selección no puede salir de la página.
restack-order = Orden
restack-forward = Traer adelante
restack-backward = Enviar atrás
restack-to-front = Traer al frente
restack-to-back = Enviar al fondo
restack-done-forward = Se trajo adelante.
restack-done-backward = Se envió atrás.
restack-done-to-front = Se trajo al frente.
restack-done-to-back = Se envió al fondo.
restack-nothing-above = Nada por encima se superpone con él.
restack-nothing-below = Nada por debajo se superpone con él.
restack-already-front = Ya está al frente.
restack-already-back = Ya está al fondo.
restack-in-form = Lo dibujado dentro de un objeto de formulario aún no puede cambiar de orden.
restack-marked-content = Lo que está dentro de contenido etiquetado (marcado) aún no puede cambiar de orden.
restack-text-clip = Lo recortado por un texto no puede cambiar de orden.
restack-spacing-operator = Este texto está dibujado de una forma que aún no puede cambiar de orden.
restack-file-annotation = Las anotaciones que traía el archivo mantienen el orden del archivo.
restack-not-painted = Las respuestas y los estados de revisión no tienen un lugar propio en el orden.
annotate-selection-gone = La anotación seleccionada ya no existe.
annotate-comment-locked-change = Este comentario está bloqueado. Desbloquéalo para cambiarlo.
mirror-title = Reflejar
mirror-button-horizontal = Horizontalmente
mirror-button-vertical = Verticalmente
mirror-horizontal = Reflejar horizontalmente
mirror-vertical = Reflejar verticalmente
mirror-done-horizontal = Se reflejó horizontalmente.
mirror-done-vertical = Se reflejó verticalmente.
mirror-text = El texto no se puede reflejar. Selecciona solo imágenes y formas.
mirror-drawn-again = La selección incluye algo que la página dibuja en más de un lugar, así que no se puede reflejar.
mirror-collapses = No se puede leer la posición de la selección, así que no se puede reflejar.
rotate-left = Girar 90° a la izquierda
rotate-right = Girar 90° a la derecha
rotate-done = Se giró.
rotate-text = El texto no se puede girar. Selecciona solo imágenes y formas.
rotate-drawn-again = La selección incluye algo que la página dibuja en más de un lugar, así que no se puede girar.
rotate-collapses = No se puede leer la posición de la selección, así que no se puede girar.
rotate-unmeasured = No se puede leer el contorno exacto de la selección, así que solo se puede girar en múltiplos de 90°.
edit-inspector-lock-oblique = Los lados de esta imagen no van en la dirección de los de la página, así que siempre mantiene sus proporciones. Con otras se deformaría.
rotate-angle = Ángulo
rotate-angle-name = Ángulo de la imagen, en grados hacia la derecha
rotate-by = Girar
rotate-by-name = Grados que se gira la selección, hacia la derecha
rotate-invalid = Eso no es un ángulo. Escribe grados, por ejemplo 45 o -12,5. Se ha restaurado el campo.
group-title = Grupo
group-group = Agrupar
group-ungroup = Desagrupar
group-grouped =
    { $count ->
        [one] Se agrupó { $count } elemento. Los grupos duran mientras el documento está abierto.
       *[other] Se agruparon { $count } elementos. Los grupos duran mientras el documento está abierto.
    }
group-ungrouped = Se deshizo el grupo.
group-needs-items = Para agrupar hacen falta dos o más elementos en una misma página.
group-already = Estos elementos ya forman un solo grupo.
group-nothing-grouped = No hay nada agrupado en la selección.
group-align-needs-items = Para alinear hacen falta dos o más elementos. Un grupo cuenta como uno.
group-distribute-needs-items = Para repartir hacen falta tres o más elementos. Un grupo cuenta como uno.
group-match-needs-items = Para igualar tamaños hacen falta dos o más imágenes o formas sin agrupar.
drag-cancelled = Arrastre cancelado.
edit-clipboard-duplicated =
    { $count ->
        [one] { $count } elemento duplicado. Los cambios están pendientes de guardar.
       *[other] { $count } elementos duplicados. Los cambios están pendientes de guardar.
    }
edit-no-content-images = La página visible no tiene imágenes de contenido editables.
edit-image-choice = Imagen
edit-image-choice-item = Imagen { $index }: X { $x }; Y { $y } pt
edit-image-move-title = Mover imagen — página { $page }
edit-image-resize-title = Cambiar tamaño de imagen — página { $page }
edit-image-move-explanation = Las coordenadas usan el espacio PDF: X aumenta hacia la derecha e Y hacia arriba. La imagen conserva su tamaño. Guarda antes de hacer otro cambio de geometría en la misma imagen.
edit-image-resize-explanation = La imagen mantiene su origen actual. El ancho y el alto son independientes. Guarda antes de hacer otro cambio de geometría en la misma imagen.
edit-image-position-unchanged = La posición de la imagen no ha cambiado.
edit-image-dimensions-unchanged = Las dimensiones de la imagen no han cambiado.
edit-no-text-runs = La página visible no tiene fragmentos de texto editables.
edit-text-run-choice = Fragmento de texto
edit-text-move-title = Mover texto — página { $page }
edit-text-move-explanation = Las coordenadas usan el espacio PDF: X aumenta hacia la derecha e Y hacia arriba. El texto conserva su fuente y su tamaño. Los movimientos repetidos comparten un solo paso de deshacer; mover texto recién insertado actualiza su inserción. Si el texto existente se ha reescrito, guarda y vuelve a abrir el documento antes.
edit-text-position-unchanged = La posición del texto no ha cambiado.

## Comments: Windows only (the Comments tools page lists the document's comments)

comments-empty = Este documento no tiene comentarios.
# $page (Number) - one-based page number; $count (Number) - its shown comments.
comments-page-heading =
    { $count ->
        [one] Página { $page } · 1 comentario
       *[other] Página { $page } · { $count } comentarios
    }
# $page (Number) - one-based page number; $count (Number) - its shown comments.
comments-page-heading-label =
    { $count ->
        [one] Página { $page }, 1 comentario. Ir a la página { $page }
       *[other] Página { $page }, { $count } comentarios. Ir a la página { $page }
    }
# $page (Number) - one-based page number.
comments-page-heading-tooltip = Ir a la página { $page }
comments-bulk-delete-all = Eliminar todos los comentarios
comments-bulk-delete-shown = Eliminar los comentarios mostrados
comments-bulk-delete = Eliminar
# $count (Number) - how many comments.
comments-bulk-confirm =
    { $count ->
        [one] ¿Eliminar 1 comentario?
       *[other] ¿Eliminar { $count } comentarios?
    }
comments-bulk-confirm-detail = También se eliminan sus respuestas. Puedes deshacerlo.
# $count (Number) - how many comments.
comments-bulk-confirm-kept =
    { $count ->
        [one] Se conservará 1 comentario que no se puede eliminar.
       *[other] Se conservarán { $count } comentarios que no se pueden eliminar.
    }
# $count (Number) - how many comments.
comments-bulk-did-delete =
    { $count ->
        [one] 1 comentario eliminado.
       *[other] { $count } comentarios eliminados.
    }
comments-bulk-none = Ninguno de los comentarios mostrados se puede eliminar.
# $count (Number) - how many comments.
comments-bulk-kept-locked =
    { $count ->
        [one] 1 comentario bloqueado no se eliminó.
       *[other] { $count } comentarios bloqueados no se eliminaron.
    }
# $count (Number) - how many comments.
comments-bulk-kept-certified =
    { $count ->
        [one] Se conservó 1 comentario: la certificación del documento no permite cambiarlo.
       *[other] Se conservaron { $count } comentarios: la certificación del documento no permite cambiarlos.
    }
# $count (Number) - how many comments.
comments-bulk-kept-read-only =
    { $count ->
        [one] Se conservó 1 comentario de un PDF añadido: no se puede cambiar.
       *[other] Se conservaron { $count } comentarios de un PDF añadido: no se pueden cambiar.
    }
# The review summary: $document and $file are file names, $stem one without its
# extension; $shown and $count (Number) count comments; $color is "#RRGGBB".
comments-export = Exportar resumen
comments-export-markdown = Markdown (.md)…
comments-export-csv = Hoja de cálculo CSV (.csv)…
comments-export-scope-title = ¿Qué comentarios quieres exportar?
comments-export-scope-detail = La búsqueda y los filtros muestran { $shown } de { $count } comentarios.
comments-export-scope-shown = Mostrados ({ $shown })
comments-export-scope-all = Todos ({ $count })
comments-export-accept = Exportar
comments-export-filter-markdown = Markdown
comments-export-filter-csv = CSV
comments-export-file-name = { $stem }-comentarios
comments-export-cancelled = No se exportó el resumen de comentarios.
comments-export-did =
    { $count ->
        [one] Resumen de 1 comentario guardado en { $file }.
       *[other] Resumen de { $count } comentarios guardado en { $file }.
    }
comments-export-failed = No se pudo escribir { $file }: { $error }
comments-export-none = No hay comentarios que exportar.
comments-export-heading = Comentarios de { $document }
comments-export-count-all =
    { $count ->
        [one] 1 comentario.
       *[other] { $count } comentarios.
    }
comments-export-count-shown = { $shown } de { $count } comentarios: los que muestran la búsqueda y los filtros.
comments-export-open = Abierto
comments-export-no-text = (sin texto)
comments-export-color = Color: { $color }
comments-export-thread = Hilo
comments-export-page = Página
comments-export-type = Tipo
comments-export-entry = Entrada
comments-export-entry-comment = Comentario
comments-export-entry-reply = Respuesta
comments-export-author = Autor
comments-export-date = Fecha
comments-export-color-column = Color
comments-export-status = Estado
comments-export-text = Texto
comments-read-title = Comentario — página { $page }
comments-close = Cerrar
# $count (Number) - comments in the document.
comments-title = Comentarios ({ $count })
comments-search = Buscar comentarios
# $shown (Number), $count (Number) - comments found and in the document.
comments-search-count = { $shown } de { $count }
comments-search-empty = Ningún comentario coincide con la búsqueda.
comments-filter = Filtrar
# $count (Number) - values picked.
comments-filter-active = Filtrar ({ $count })
comments-filter-tooltip = Filtrar comentarios por autor, página, color y tipo
# $count (Number) - values picked.
comments-filter-active-label = Filtrar comentarios, { $count } activos
comments-filter-clear = Quitar filtros
comments-filter-empty = Ningún comentario coincide con los filtros.
comments-filter-author = Autor
comments-filter-no-author = Sin autor
comments-filter-page = Página
# $page (Number) - one-based page number.
comments-filter-page-number = Página { $page }
comments-filter-color = Color
comments-filter-type = Tipo
comments-kind-note = Nota
comments-kind-highlight = Resaltado
comments-kind-underline = Subrayado
comments-kind-strikeout = Tachado
comments-kind-ink = Tinta
comments-kind-shape = Forma
comments-kind-free-text = Texto libre
comments-kind-stamp = Sello
comments-kind-other = Otro
comments-resolved = Resuelto
comments-locked = Bloqueado para evitar cambios accidentales
comments-resolve = Resolver
comments-reopen = Reabrir
comments-more = Más acciones
comments-edit = Editar
comments-copy = Copiar texto
comments-lock = Bloquear
comments-unlock = Desbloquear
comments-delete-thread = Eliminar hilo
comments-reply = Responder
comments-save = Guardar
comments-cancel = Cancelar
comments-read-only = Los comentarios de un PDF añadido no se pueden cambiar.
comments-did-resolve = Comentario resuelto.
comments-did-reopen = Comentario reabierto.
comments-did-reply = Respuesta añadida.
comments-did-edit = Comentario editado.
comments-did-lock = Comentario bloqueado.
comments-did-unlock = Comentario desbloqueado.
comments-did-delete = Hilo de comentarios eliminado.
comments-did-copy = Texto del comentario copiado.
comments-copy-failed = No se pudo copiar el texto del comentario.
# $time (String) - hours and minutes.
comments-date-today = Hoy, { $time }
comments-date-yesterday = Ayer
# $day (Number), $month (String) - the short month name.
comments-date-day = { $day } { $month }
# $day (Number), $month (String), $year (String).
comments-date-day-year = { $day } { $month } { $year }
# $month (Number) - 1 to 12.
comments-month =
    { $month ->
        [1] ene
        [2] feb
        [3] mar
        [4] abr
        [5] may
        [6] jun
        [7] jul
        [8] ago
        [9] sept
        [10] oct
        [11] nov
       *[12] dic
    }

## Forms: toolbar, field kinds and fill panel

forms-kind-text = Campo de texto
forms-kind-checkbox = Casilla de verificación
forms-kind-radio-group = Grupo de opciones
forms-kind-dropdown = Lista desplegable
forms-edit-mode = Editar formularios
forms-color = Color
forms-delete-field = Eliminar campo
forms-fill-placeholder = Abre un PDF con campos de formulario para rellenarlos o coloca uno en el modo Editar formularios.
forms-heading-fields = Campos de formulario
forms-heading-style = Estilo del campo
forms-heading-fill = Rellenar campos
forms-unsupported-field = Campo no compatible

## Forms: edit mode and field results

forms-mode-armed = Edición de formularios activada: elige un tipo de campo para colocarlo o haz clic en un campo existente para seleccionarlo.
forms-mode-disarmed = Edición de formularios desactivada.
forms-deleted = Campo eliminado. Guarda para conservar el cambio o deshazlo para recuperarlo.
forms-moved = Campo movido. Los cambios están pendientes de guardar.
forms-resized = Campo redimensionado. Los cambios están pendientes de guardar.
forms-color-title = Elegir el color del campo

## Forms: Windows only (style controls, field names, placement hints and
## statuses that end in "Save to keep the change.")

forms-style-font = Fuente
forms-style-size = Tamaño (pt)
forms-delete-field-tooltip = Eliminar el campo seleccionado (Supr)
forms-fill-forbidden = Este documento no permite rellenar su formulario.
forms-field-name = Nombre del campo: { $name }
forms-field-name-tooltip = Escribe para cambiar el nombre. Intro acepta; Esc cancela.
forms-place-text-hint = Haz clic o arrastra en una página para colocar un campo de texto.
forms-place-checkbox-hint = Haz clic o arrastra en una página para colocar una casilla de verificación.
forms-place-radio-group-hint = Haz clic o arrastra en una página para colocar un grupo de opciones.
forms-place-dropdown-hint = Haz clic o arrastra en una página para colocar una lista desplegable.
forms-placed-text = Campo de texto colocado. Guarda para conservar el cambio.
forms-placed-checkbox = Casilla de verificación colocada. Guarda para conservar el cambio.
forms-placed-radio-group = Grupo de opciones colocado. Guarda para conservar el cambio.
forms-placed-dropdown = Lista desplegable colocada. Guarda para conservar el cambio.
forms-renamed-save = Campo renombrado. Guarda para conservar el cambio.
forms-moved-save = Campo movido. Guarda para conservar el cambio.
forms-resized-save = Campo redimensionado. Guarda para conservar el cambio.
forms-font-size-changed-save = Tamaño de fuente del campo cambiado. Guarda para conservar el cambio.
forms-font-changed-save = Fuente del campo cambiada. Guarda para conservar el cambio.
forms-color-changed-save = Color del texto del campo cambiado. Guarda para conservar el cambio.
forms-filled-save = Campo rellenado. Guarda para conservar el cambio.

## Add watermark: refusals and dialog

watermark-cancelled = Marca de agua cancelada.
watermark-dialog-title = Añadir marca de agua
watermark-kind-text = Texto
watermark-kind-picture = Imagen
watermark-text-label = Texto
watermark-default-text = BORRADOR
watermark-size-label = Tamaño (pt)
watermark-choose-picture = Elegir imagen…
watermark-scale-label = Tamaño (% de la página)
watermark-pages-label = Páginas
watermark-all-pages = Todas las páginas
watermark-current-page = Página actual
watermark-custom-pages = Páginas
watermark-opacity-label = Opacidad (%)
watermark-over = Sobre el contenido de la página
watermark-under = Detrás del contenido de la página
watermark-cancel = Cancelar

## Add watermark: Windows only (dialog wording and the result that ends in
## "Save to keep the change.")

watermark-kind-header = Marca de agua
watermark-no-picture-hint = No se ha elegido ninguna imagen. PNG o JPEG.
watermark-picture-chosen = Imagen elegida ({ $size } kB).
watermark-page-range = Intervalo de páginas
watermark-angle-degrees-label = Ángulo (°)
watermark-placement-label = Colocación
watermark-add = Añadir
watermark-summary-save =
    { $count ->
        [one] Marca de agua añadida a { $count } página. Guarda para conservar el cambio.
       *[other] Marca de agua añadida a { $count } páginas. Guarda para conservar el cambio.
    }

## Organize: header, view switch and hints

organize-heading = Organizar páginas
organize-import-progress-name = Progreso de la importación de PDF
organize-undo = Deshacer
organize-redo = Rehacer
organize-add-pdfs = Añadir PDF
organize-extract = Extraer
organize-split = Dividir
organize-split-tooltip = Dividir este PDF en varios PDF nuevos
organize-save = Guardar
organize-view-documents = Documentos
organize-view-pages = Páginas
organize-documents-hint = Arrastra un documento para mover todas sus páginas.
organize-pages-hint = Arrastra una página para cambiarla de posición.

## Organize: page and document cards (accessible names and tooltips)

organize-block-title-part = { $name } — Parte { $part }
organize-block-meta-one = 1 página · { $first }
organize-block-meta = { $count } páginas · { $first }–{ $last }
organize-block-name = { $title }, { $meta }, documento { $position } de { $total }
organize-block-move-up = Subir: { $name }
organize-block-move-down = Bajar: { $name }
organize-block-rotate-left = Girar a la izquierda: { $name }
organize-block-rotate-right = Girar a la derecha: { $name }
organize-blank-pages = Páginas en blanco
organize-blank-page = Página en blanco
organize-imported-pdf = PDF importado
organize-page-rotate-left = Girar la página a la izquierda
organize-page-rotate-right = Girar la página a la derecha
organize-page-delete = Eliminar la página

## Organize: adding PDFs (progress, passwords and results)

organize-import-cancelled = Importación de PDF cancelada.
organize-import-checking = Comprobando los PDF seleccionados...
organize-import-progress = { $completed } de { $total } PDF
organize-import-failed = No se pudo importar { $name }: { $error }
organize-import-password-title = Se necesita una contraseña
organize-import-password-prompt = Introduce la contraseña de { $name }.
organize-import-password-wrong = La contraseña no es correcta. Inténtalo de nuevo.
organize-import-password-cancel = Cancelar la importación
organize-import-unlock = Desbloquear
organize-import-password-waiting = Esperando la contraseña de { $name }.
organize-import-warning-title = Parte de la información del documento no se conservará
organize-import-warning-cancel = Cancelar
organize-import-anyway = Importar de todos modos

## Organize: Windows only (toolbar, page-card menu and statuses that end in
## "Changes are pending save.")

organize-add-pdfs-tooltip = Añadir todas las páginas de otros PDF al final
organize-cancel-import-button = Cancelar la importación
organize-add-blank-page = Añadir página A4 en blanco
organize-add-landscape-page = Añadir página A4 horizontal
organize-rotate-all-left = Girar todo a la izquierda
organize-rotate-all-left-tooltip = Girar todas las páginas un cuarto de vuelta en sentido antihorario
organize-rotate-all-right = Girar todo a la derecha
organize-rotate-all-right-tooltip = Girar todas las páginas un cuarto de vuelta en sentido horario
organize-return = Volver al documento
organize-entered-hint = Arrastra una página para moverla. Cada cambio es un paso de deshacer.
organize-page-name = Página { $page }
organize-page-actions = Acciones de página
organize-page-move-earlier = Mover la página antes
organize-page-move-later = Mover la página después
organize-page-insert-portrait = Insertar A4 vertical antes
organize-page-insert-landscape = Insertar A4 horizontal antes
organize-block-delete-named = Eliminar: { $name }
organize-blank-page-added-pending = Página en blanco añadida. Los cambios están pendientes de guardar.
organize-page-moved-pending = Página movida. Los cambios están pendientes de guardar.
organize-page-deleted-pending = Página eliminada. Los cambios están pendientes de guardar.
organize-page-rotated-pending = Página girada. Los cambios están pendientes de guardar.
organize-document-moved-pending = Documento movido. Los cambios están pendientes de guardar.
organize-document-deleted-pending = Documento eliminado. Los cambios están pendientes de guardar.
organize-document-rotated-pending = Documento girado. Los cambios están pendientes de guardar.
organize-import-pick-failed = No se pudieron seleccionar los PDF que importar.
organize-import-cancelling = Cancelando después del PDF actual...
organize-import-unreadable = No se pudo importar { $name }: no se pudo leer el archivo.
organize-import-adding = Añadiendo los PDF seleccionados...
organize-import-selected-failed = No se pudieron importar los PDF seleccionados.
organize-import-password-placeholder = Contraseña
organize-import-password-name = Contraseña de { $name }
organize-import-warning-detail = Todavía no se ha añadido ninguna página. Importa de todos modos para añadir todo el lote como un solo paso de deshacer.
organize-imported-summary =
    { $pages ->
        [one] { $pages } página importada
       *[other] { $pages } páginas importadas
    } de { $files ->
        [one] { $files } PDF
       *[other] { $files } PDF
    }. Los cambios están pendientes de guardar.

## Write chains: shared by every write (destination chooser)

write-accept = Guardar

## Protect: password dialog, hints and progress

protect-dialog-title = Proteger con contraseña
protect-open-label = Contraseña para abrir el documento
protect-permissions-label = Contraseña de permisos
protect-permissions-tooltip = Determina qué pueden hacer los lectores con el documento una vez abierto y levanta esas restricciones para quien la tenga. No puede ser igual que la contraseña de apertura.
protect-cancel = Cancelar
protect-accept = Proteger
protect-open-missing = Introduce la contraseña que pedirá el documento al abrirlo.
protect-permissions-missing = Introduce la contraseña de permisos.
protect-same-passwords = Las dos contraseñas deben ser distintas. Si fueran iguales, cualquiera que pueda abrir el documento podría cambiar también lo que permite.
protect-cancelled = Protección cancelada.

## Compress: dialog, presets and sizes

compress-dialog-title = Comprimir PDF
compress-current-size = Este archivo ocupa { $size } en el disco.
compress-preset-lossless = Sin pérdida
compress-preset-lossless-description = Solo reorganiza el archivo. Todas las páginas se ven exactamente igual que ahora.
compress-preset-balanced = Equilibrado
compress-preset-balanced-description = Además, reduce las imágenes a 150 DPI. En pantalla no se aprecia la diferencia y en el disco ocupa bastante menos.
compress-preset-small = Pequeño
compress-preset-small-description = Además, reduce las imágenes a 96 DPI. Para cuando el archivo tiene que caber en algún sitio y los píxeles importan menos que eso.
compress-cancel = Cancelar
compress-accept = Comprimir
compress-writing = Escribiendo el PDF comprimido...
compress-size-megabytes = { $whole },{ $tenth } MB
compress-size-kilobytes = { $size } kB
compress-size-bytes =
    { $count ->
        [one] { $count } byte
       *[other] { $count } bytes
    }

## Compress: results

compress-refusals = No se pudo hacer todo: { $reasons }.
compress-reduced = { $before } sin comprimir → { $after } comprimido ({ $percent } % menos). Elige dónde guardarlo.
compress-no-gain = No hay nada que ganar: comprimido, este documento ocupa los mismos { $size } que al guardarlo sin comprimir, así que no se ha escrito ningún archivo.
compress-written = PDF comprimido guardado en { $path } ({ $before } → { $after }, { $percent } % menos).
compress-cancelled = Compresión cancelada.
compress-busy = Comprimiendo el PDF...

## Split: dialog, folder and results

split-dialog-title = Dividir PDF
split-cuts-label = Dividir después de la página
split-range-hint = Este documento tiene { $total } páginas. Cada corte empieza un archivo nuevo.
split-cancel = Cancelar
split-accept = Dividir
split-replace-title =
    { $count ->
        [one] ¿Reemplazar { $count } PDF existente?
       *[other] ¿Reemplazar { $count } PDF existentes?
    }
split-replace-detail =
    { $count ->
        [one] Al dividir en esta carpeta se escriben { $total } archivos con el nombre del documento, y { $count } de ellos ya existe allí.
       *[other] Al dividir en esta carpeta se escriben { $total } archivos con el nombre del documento, y { $count } de ellos ya existen allí.
    }
split-replace = Reemplazar
split-summary = PDF dividido en { $count } archivos en { $folder }.
split-signed-note = El documento original está firmado, así que la firma de cada parte ya no es válida.
split-cancelled = División cancelada.

## Extract: dialog and results

extract-dialog-title = Extraer páginas
extract-pages-label = Páginas que extraer
extract-range-hint =
    { $count ->
        [one] Este documento tiene { $count } página.
       *[other] Este documento tiene { $count } páginas.
    }
extract-cancel = Cancelar
extract-accept = Extraer
extract-summary =
    { $count ->
        [one] Se ha extraído { $count } página en { $path }.
       *[other] Se han extraído { $count } páginas en { $path }.
    }
extract-signed-note = El documento original está firmado, así que la firma del PDF extraído ya no es válida.

## Flattening the annotations into a copy: $stem is a file name without its
## extension, $path (String) the file written, $count (Number) annotations.

comments-flatten = Aplanar anotaciones en una copia…
flatten-file-name = { $stem }-aplanado
flatten-summary =
    { $count ->
        [one] Se ha aplanado { $count } anotación en { $path }.
       *[other] Se han aplanado { $count } anotaciones en { $path }.
    }
flatten-summary-none = No había anotaciones que aplanar. La copia se ha guardado en { $path }.
flatten-kept-without-appearance =
    { $count ->
        [one] Se ha conservado { $count } anotación sin apariencia.
       *[other] Se han conservado { $count } anotaciones sin apariencia.
    }
flatten-signed-note = El documento original está firmado, así que la firma del PDF aplanado ya no es válida.
flatten-cancelled = Aplanado cancelado.
flatten-busy = Aplanando las anotaciones...
flatten-rewrite-blocked = Aplanar reescribe todo el archivo, y el cifrado de este documento o las credenciales disponibles no lo permiten.

## Export images: dialog, folder and results

export-dialog-title = Exportar páginas como imágenes
export-pages-label = Páginas
export-all-pages = Todas las páginas
export-current-page = Página actual
export-custom-pages = Páginas
export-format-label = Formato
export-resolution-label = Resolución (DPI)
export-cancel = Cancelar
export-accept = Exportar
export-cancelled = Exportación cancelada.
export-prepare-failed = No se pudo preparar el documento para exportarlo: { $error }

## Output tools: Windows only (cancelled pickers, progress and partial writes)

protect-saved-reopened = PDF protegido guardado y reabierto.
compress-nothing-written = Compresión cancelada. No se ha escrito ningún archivo.
compress-no-source-size = No se conoce el tamaño del archivo de origen de este documento nuevo.
split-nothing-written = División cancelada. No se ha escrito ningún archivo.
split-writing-part = Escribiendo la parte { $part } de { $total }...
split-stopped =
    La división se detuvo tras escribir { $written ->
        [one] { $written } archivo
       *[other] { $written } archivos
    }: no se pudo escribir { $name }: { $error }
extract-dialog-cancelled = Extracción cancelada.
extract-nothing-written = Extracción cancelada. No se ha escrito ningún archivo.
extract-busy-count =
    { $count ->
        [one] Extrayendo { $count } página...
       *[other] Extrayendo { $count } páginas...
    }
export-nothing-written = Exportación cancelada. No se ha escrito ningún archivo.
export-preparing = Preparando la exportación...
export-page-range = Intervalo de páginas
export-busy-page = Exportando la página { $page } ({ $index } de { $total })...
export-page-failed-written = No se pudo exportar la página { $page }: { $error } Imágenes escritas: { $written }.
export-stopped =
    La exportación se detuvo tras escribir { $written ->
        [one] { $written } imagen
       *[other] { $written } imágenes
    }: { $error }
export-summary-format =
    { $count ->
        [one] { $count } página exportada como { $format } a { $folder }.
       *[other] { $count } páginas exportadas como { $format } a { $folder }.
    }

## Signing: certificate section, unlock prompts and identity picker

sign-heading = Firma digital
sign-choose-pfx = Elegir certificado de firma (.pfx)…
sign-use-token = Usar tarjeta o token…
sign-use-nss = Usar un certificado de este equipo…
sign-signed-indicator = ✓ Este documento está firmado digitalmente.
sign-cancel = Cancelar
sign-unlock = Desbloquear
sign-pfx-password-title = Se necesita la contraseña del certificado
sign-pfx-reading = Leyendo el archivo de certificado...
sign-pfx-waiting = Esperando la contraseña del certificado.
sign-pfx-wrong-password = La contraseña no es correcta o el archivo no es un certificado PKCS#12 válido.
sign-certificate-cancelled = Selección de certificado cancelada.
sign-picker-title = Elegir una identidad de firma
sign-picker-prompt = Firmar este documento con:
sign-picker-sign = Firmar
sign-picker-none-chosen = Elige una identidad de firma.
sign-cancelled = Firma cancelada.

## Drawn signature: entry, pad, saved-signature offer and placement

signature-draw = Dibujar firma…
signature-pad-title = Dibuja tu firma
signature-clear = Borrar
signature-cancel = Cancelar
signature-use = Usar
signature-offer-title = Tu firma
signature-offer-preview = Tu firma guardada
signature-offer-unshowable = Esta firma guardada ya no se puede mostrar.
signature-draw-new = Dibujar otra
signature-delete = Eliminar
signature-unrenderable = No se pudo convertir la firma en una imagen.
signature-not-remembered = No se pudo recordar tu firma. Haz clic en una página para colocarla.
signature-armed = Haz clic en una página para colocar tu firma.
signature-disarmed = Firma desactivada.

## Signing and drawn signature: Windows only

sign-choose-pfx-tooltip = Elige un certificado de firma PKCS#12 (.pfx o .p12).
sign-no-identities = Este origen de certificados no tiene identidades de firma utilizables.
sign-busy-document = Firmando el documento...
sign-saved-reopened = PDF firmado guardado y reabierto.
sign-token-pin-name = PIN del token
sign-token-pin-prompt = Introduce el PIN del token o déjalo vacío para usar el aviso de autenticación del propio token.
sign-token-title = Autenticación de la tarjeta o el token
sign-continue = Continuar
sign-pfx-password-name = Contraseña del certificado
sign-identity-name = Identidad de firma
signature-heading = Firma
signature-remember-pc = Recordar en este equipo
signature-draw-name = Dibujar firma
signature-draw-tooltip-short = Dibuja una firma con el ratón y haz clic en una página para colocarla.
signature-not-drawn = No se pudo dibujar la firma.
signature-forgotten-pc = Tu firma guardada se ha eliminado de este equipo.

## Viewer: printing

print-open-first = Abre un PDF antes de imprimir.
print-prepare-failed = No se pudo preparar el documento para imprimirlo: { $error }
print-no-pages = El PDF no tiene páginas que imprimir.
print-failed = No se pudo imprimir.
print-error = No se pudo imprimir: { $error }

## Printing and sharing: Windows only

print-preparing-status = Preparando la impresión...
print-unavailable = La impresión no está disponible en esta instalación de Windows.
print-preview-failed = No se pudo preparar la vista previa de impresión: { $error }
print-page-blank = No se pudo representar la página { $page } para imprimirla. Saldrá en blanco.
share-open-first = Abre un PDF antes de compartirlo.
share-unavailable = Compartir no está disponible en esta instalación de Windows.
share-failed = No se pudo compartir: { $error }
share-no-document = No hay ningún documento que compartir.

## Write chains: signature warning before a save rewrites a signed document

write-signature-title = Al guardar se romperá la firma de este documento
write-signature-detail =
    Este documento está firmado. Al guardar se reescribe el archivo, así que la firma dejará de coincidir con lo que cubre.

    No se elimina: el archivo guardado sigue llevando la firma, y los lectores de PDF la mostrarán como no válida, no como ausente.

    Para conservar una copia que siga siendo válida, cancela y guarda en otro archivo.

write-signature-cancel = Cancelar
write-signature-proceed = Guardar de todos modos

## Save: refusals and progress

save-cancelled = Guardado cancelado.

## Opening documents: unsaved-changes prompt (before opening another document
## or closing the window)

open-unsaved-title = Cambios sin guardar
open-unsaved-detail-opening = El documento abierto tiene cambios que no se han guardado. Si abres otro documento, se descartarán.
open-unsaved-detail-closing = El documento abierto tiene cambios que no se han guardado. Si cierras Vitela, se descartarán.
open-unsaved-cancel = Cancelar
open-unsaved-discard = Descartar
open-unsaved-save = Guardar
open-unsaved-kept = Se han conservado los cambios sin guardar.

## Opening documents: password prompt for an encrypted PDF

open-password-title = Se necesita una contraseña
open-password-cancel = Cancelar
open-password-open = Abrir
open-password-busy = Abriendo el PDF protegido con contraseña...
open-password-waiting = Esperando la contraseña del documento.
open-password-wrong = La contraseña no es correcta. Inténtalo de nuevo.
open-password-cancelled = Se canceló la introducción de la contraseña.

## Lifecycle, save, share and text copy: Windows only

open-resolve-inline-edit = Termina o cancela la edición de texto en línea antes de continuar.
open-password-placeholder = Contraseña
open-password-name = Contraseña del documento
save-done-editable = PDF guardado. Los cambios siguen siendo editables en esta sesión.
share-cancelled = Compartir cancelado.
write-signature-share-title = Al compartir se romperá la firma de este documento
write-signature-share-detail =
    Este documento está firmado. Al compartir se envía una copia reescrita, así que su firma dejará de coincidir con lo que cubre.

    No se elimina: la copia sigue llevando la firma, y los lectores de PDF la mostrarán como no válida, no como ausente.

    Para enviar una copia que siga siendo válida, cancela y comparte el archivo original.

write-signature-share-proceed = Compartir de todos modos
selection-copy-select-first = Selecciona texto en una página antes de copiar.
selection-text-copied = Texto copiado.
selection-copy-failed = No se pudo copiar el texto seleccionado.
selection-actions = Acciones del texto seleccionado
selection-more = Más
selection-find-in-document = Buscar en el documento
# $color (String) - one of the annotate-color-* names, or a #RRGGBB value.
selection-markup-color = Color de marcado: { $color }
annotate-color-yellow = Amarillo
annotate-color-green = Verde
annotate-color-blue = Azul
annotate-color-pink = Rosa
annotate-color-red = Rojo
annotate-recent-colors = Colores recientes
annotate-recent-colors-tooltip = Aplica a la anotación seleccionada un color que usaste hace poco

## Viewer: dropping and pasting files

drop-unsupported = El archivo soltado no es un PDF ni una imagen compatible.
paste-no-image = El portapapeles no contiene una imagen de mapa de bits.

## Viewer: dropping and pasting files: Windows only

drop-unsupported-file = Vitela abre archivos PDF. Suelta un PNG o JPEG sobre una página para añadirlo como sello.
drop-unreadable = No se pudo leer el archivo soltado.
drop-open-first = Abre primero un PDF y después suelta una imagen sobre una página para estamparla.
drop-image-onto-page = Suelta la imagen sobre una página para colocarla como sello.
drop-annotation-forbidden = Este documento no permite editar anotaciones.
paste-open-editable-first = Abre un PDF editable antes de pegar una imagen.
paste-image-unusable = No se pudo usar la imagen del portapapeles.

## Opening documents, page rendering and form fill

open-no-pages = El PDF no contiene páginas.
render-page-failed = No se pudo mostrar la página { $page } de { $total }: { $error }
forms-none-choice = (ninguna)

## Window chrome, file names and failure references: Windows only

editor-document-panels = Paneles del documento
editor-status-bar = Estado
editor-page-dimensions = Tamaño de página (ancho × alto). Haz clic para cambiar la unidad
editor-page-dimensions-name = Tamaño de página: { $size }
editor-unit-mm = Milímetros (mm)
editor-unit-cm = Centímetros (cm)
editor-unit-in = Pulgadas (in)
editor-unit-pt = Puntos (pt)
save-state-saved = Guardado
save-state-unsaved = Cambios sin guardar
save-state-saving = Guardando…
save-state-not-saved-yet = Sin guardar aún
save-state-tooltip = Si el documento coincide con su archivo
signature-pad-name = Área de firma
error-reference = Referencia: { $id }
editor-untitled = Sin título
write-default-name = documento
sign-suggested-name = { $name }-firmado

## Document properties: date validation (field names are localized arguments)

metadata-year = año
metadata-month = mes
metadata-day = día
metadata-hour = hora
metadata-minute = minuto
metadata-second = segundo
metadata-component-range = el campo «{ $field }» tiene el valor { $value }, fuera del rango ({ $min }-{ $max })

## Document properties: Windows only date validation

metadata-date-format = se esperaba AAAA-MM-DD
metadata-time-format = se esperaba HH:MM o HH:MM:SS
metadata-component-not-number = el campo «{ $field }» no es un número

## Refusals the facade writes, shared with the GTK shell

refusal-text-forbidden = Este documento no permite copiar ni extraer su texto.
refusal-print-forbidden = Este documento no permite imprimirlo.
annotate-color-stale = La selección de color ya no está vigente.
annotate-style-stale = La anotación ha cambiado desde que se eligió su estilo.
edit-text-moved-unsaved = Este texto se movió y aún no se ha guardado: guarda y vuelve a abrir el documento antes de reescribirlo.
extract-no-pages = Este documento no tiene páginas que extraer.
extract-empty-selection = Escribe qué páginas quieres extraer, por ejemplo 1-3,7.
export-document-no-pages = Este documento no tiene páginas que exportar.
split-one-page = Un documento de una sola página no se puede dividir.
watermark-no-pages = Este documento no tiene páginas que marcar.
watermark-text-required = Escribe el texto que se estampará en las páginas.
watermark-picture-required = Elige una imagen PNG o JPEG para estamparla en las páginas.
watermark-invalid-picture = No se pudo leer ese archivo como una imagen PNG o JPEG. Elige otro.

## Refusals and failures the facade writes: Windows only

error-document-unavailable = El documento ya no está disponible.
error-page-unavailable = La página ya no está disponible.
error-document-changed = El documento ha cambiado. Inténtalo de nuevo.
error-document-changed-reopen = El documento ha cambiado. Vuelve a abrir el cuadro de diálogo.
error-document-changed-click-again = El documento ha cambiado. Vuelve a hacer clic en el texto.
error-password-required = Este documento requiere una contraseña.
error-unsupported = Este documento o esta acción no son compatibles.
error-invalid-image = La imagen está dañada o no es compatible.
error-font-gap = La fuente de este texto no puede mostrar «{ $character }». Prueba con otros caracteres.
error-font-gap-unknown = La fuente de este texto no puede mostrar alguno de esos caracteres.
error-page-selection = No se pudieron leer esas páginas. Escríbelas así: 1-3,7.
error-request-failed = No se pudo completar la acción solicitada.
error-signatures-invalidated = Guardar rompería la firma digital de este documento, así que no se guardó.
error-processing-failed = No se pudo procesar el documento.
open-unsaved-refusal-open = Guarda o descarta los cambios sin guardar antes de abrir otro documento.
open-unsaved-refusal-open-annotations = Guarda o deshaz los cambios de anotaciones pendientes antes de abrir otro documento.
open-unsaved-refusal-create = Guarda o descarta los cambios sin guardar antes de crear otro documento.
open-unsaved-refusal-create-annotations = Guarda o deshaz los cambios de anotaciones pendientes antes de crear otro documento.
annotate-style-forbidden = Este documento no permite editar anotaciones.
annotate-paste-not-finite = Las coordenadas de pegado deben ser finitas.
selection-offsets-not-finite = Los desplazamientos de la selección deben ser finitos.
edit-image-position-invalid = Las coordenadas de la imagen deben ser finitas.
edit-image-size-invalid = Las dimensiones de la imagen deben ser finitas y mayores que cero.
edit-shape-bounds-invalid = Los límites de la forma deben ser finitos y no negativos.
edit-text-position-invalid = Las coordenadas del texto deben ser finitas.
edit-insert-text-invalid = Escribe una sola línea de texto que no esté vacía.
edit-insert-text-geometry-invalid = Las coordenadas deben ser finitas y el tamaño del texto debe estar entre 1 y 72 pt.
forms-move-forbidden = Este documento no permite mover campos de formulario.
forms-resize-forbidden = Este documento no permite cambiar el tamaño de los campos de formulario.
forms-rename-forbidden = Este documento no permite cambiar el nombre de los campos de formulario.
forms-style-forbidden = Este documento no permite cambiar el estilo de los campos de formulario.
forms-delete-forbidden = Este documento no permite eliminar campos de formulario.
forms-create-forbidden = Este documento no permite crear campos de formulario.
forms-position-invalid = Introduce coordenadas finitas para el campo.
forms-size-invalid = Introduce dimensiones finitas y positivas para el campo.
forms-font-size-invalid = Introduce un tamaño de fuente entre 1 y 72 pt.
forms-font-unsupported = Elige una fuente compatible.
organize-insert-blank-forbidden = Este documento no permite añadir una página en blanco.
organize-pages-forbidden = Este documento no permite reordenar, girar ni quitar sus páginas.
protect-changes-forbidden = Este documento no permite cambiar su protección.
extract-forbidden = Este documento no permite extraer sus páginas.
extract-rewrite-blocked = Extraer páginas reescribe todo el archivo, y el cifrado de este documento o las credenciales disponibles no lo permiten.
split-rewrite-blocked = Dividir páginas reescribe todo el archivo, y el cifrado de este documento o las credenciales disponibles no lo permiten.
export-forbidden = Este documento no permite extraer sus páginas como imágenes.
export-dpi-out-of-range = Elige una resolución entre { $min } y { $max } DPI.
export-page-oversized = La página { $page } es demasiado grande para exportarla a { $dpi } DPI. Elige una resolución más baja.
watermark-empty-selection = Escribe qué páginas quieres estampar, por ejemplo 1-3,7.

## Document tabs: the strip, closing a tab and the switching refusals

tabs-strip = Documentos abiertos
tabs-close-tooltip = Cerrar (Ctrl+W)
# $name (String) - the document's file name.
tabs-close-named = Cerrar { $name }
# $name (String) - the document's file name.
tabs-tab-unsaved = { $name }, cambios sin guardar
# $name (String) - the active document's file name.
tabs-window-title = { $name } — Vitela
# $name (String) - the document's file name.
tabs-closed = Se cerró { $name }.
tabs-busy = Espera a que termine la operación en curso en este documento antes de cambiar o cerrar pestañas.
tabs-dialog-open = Cierra el diálogo abierto antes de cambiar o cerrar pestañas.
tabs-finish-editing = Termina o cancela primero el texto que estás editando.
tabs-gone = Esa pestaña ya no está abierta.
tabs-no-document = No hay ningún documento abierto.
tabs-unsaved-detail-closing = Este documento tiene cambios que no se han guardado. Si lo cierras, se descartarán.
tabs-path-open-elsewhere = Ese archivo está abierto en otra pestaña. Cierra esa pestaña primero o elige otro nombre.
# $name (String) - the document's file name.
tabs-opened-in-background = Se abrió { $name } en una pestaña nueva.
tabs-close-held = Vitela sigue abierto: todavía se está trabajando en un documento. Vuelve a cerrar la ventana cuando termine.
tabs-reload-skipped = El documento no se volvió a cargar porque cambió mientras se leía.
tabs-unsaved-detail-reloading = Este documento tiene cambios que no se han guardado. Si vuelves a leerlo del disco, se descartarán.
# Menús contextuales (MainWindow.ContextMenus.cs).
tabs-menu-close = Cerrar
tabs-menu-close-others = Cerrar las demás pestañas
organize-menu-move-up = Subir
organize-menu-move-down = Bajar
organize-menu-rotate-left = Girar a la izquierda
organize-menu-rotate-right = Girar a la derecha
organize-menu-delete = Eliminar
page-menu-copy = Copiar
page-menu-add-note = Añadir nota…
page-menu-edit-text = Editar texto
page-menu-export-images = Exportar como imágenes…
page-menu-organize = Organizar páginas
