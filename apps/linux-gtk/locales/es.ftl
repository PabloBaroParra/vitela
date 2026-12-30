# Spanish strings for the Linux GTK shell. Must define exactly the same
# message ids as en.ftl (a unit test enforces it).

## Home: header

home-search-placeholder = Buscar archivos recientes y herramientas
home-open-file = Abrir PDF…
home-open-file-tooltip = Abrir un PDF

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

## Home: version footer

home-version = Vitela { $version }
home-version-dev = desarrollo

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
editor-sample = Abrir ejemplo
editor-sample-plain = Ejemplo de Vitela
# Keep the sample passwords unchanged: users enter them to open the files.
editor-sample-aes128 = Ejemplo AES-128 (user-aes-pass)
editor-sample-rc4128 = Ejemplo RC4-128 (user-rc4-pass)
editor-save = Guardar
editor-save-as = Guardar como…
editor-print = Imprimir
editor-export = Exportar imágenes
editor-export-tooltip = Exportar páginas como imágenes
editor-undo = Deshacer
editor-redo = Rehacer
editor-page-position-tooltip = Página actual / total de páginas
editor-zoom-out = Alejar
editor-zoom-in = Acercar
editor-fit-width = Ajustar al ancho
editor-fit-page = Ajustar a la página
editor-go-to-page = Ir a la página
editor-zoom-level = Nivel de zoom
view-show-annotations = Mostrar anotaciones
view-annotations-hidden = Anotaciones ocultas. { $keys } las vuelve a mostrar.
view-annotations-shown = Anotaciones visibles.
editor-pages = Páginas
# The scrolling area that shows the open document, as a screen reader names it.
editor-document-pages = Páginas del documento
# One page on the canvas, as a screen reader names it when it takes the focus.
canvas-page-name = Página { $page } de { $total }
editor-tools = Herramientas
editor-find = Buscar en el documento
editor-search-document = Buscar en el documento
editor-find-previous = Coincidencia anterior
editor-find-next = Coincidencia siguiente
editor-find-match-case = Distinguir mayúsculas
editor-find-hint = Pulsa Intro para buscar.
editor-idle-status = Elige un archivo PDF para verlo.
# Debug builds only: they offer the built-in sample.
editor-idle-status-sample = Elige un archivo PDF para verlo o abre el ejemplo integrado.
editor-tools-panel = Herramientas y propiedades

## Toasts: the notification that reports an outcome over the window

toast-dismiss = Descartar

## Search: status messages

search-enter-text = Introduce el texto que quieras buscar.
search-open-first = Abre un PDF antes de buscar.
search-running = Buscando «{ $query }»...
search-no-matches = No hay coincidencias para «{ $query }».
search-failed = No se pudo buscar: { $error }
search-match = Coincidencia { $index } de { $total } para «{ $query }».
search-match-progress = Coincidencia { $index } de { $total } por ahora para «{ $query }» (revisadas { $page } de { $pages } páginas)...
search-count = { $index } de { $total }
search-count-none = Sin coincidencias
search-count-searching = Buscando… { $page } de { $pages } páginas
search-count-progress = { $index } de { $total } (revisadas { $page } de { $pages } páginas)
search-stopped = Búsqueda de «{ $query }» detenida tras revisar { $page } de { $pages } páginas.

## Tools panel: page headings

tools-annotations = Anotaciones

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

## Document properties: date validation (field names are localized arguments)

metadata-year = año
metadata-month = mes
metadata-day = día
metadata-hour = hora
metadata-minute = minuto
metadata-second = segundo
metadata-date-missing = se esperaba AAAA-MM-DD; falta el campo «{ $field }»
metadata-date-not-number = se esperaba AAAA-MM-DD; el campo «{ $field }» no es un número
metadata-date-extra = se esperaba AAAA-MM-DD; hay partes adicionales separadas por «-»
metadata-year-overflow = el año { $year } no cabe en el rango admitido
metadata-time-missing = se esperaba HH:MM o HH:MM:SS; falta el campo «{ $field }»
metadata-time-not-number = se esperaba HH:MM o HH:MM:SS; el campo «{ $field }» no es un número
metadata-time-extra = se esperaba HH:MM o HH:MM:SS; hay partes adicionales separadas por «:»
metadata-component-range = el campo «{ $field }» tiene el valor { $value }, fuera del rango ({ $min }-{ $max })

## Edit PDF: panel controls, tooltips and gesture hints

edit-heading = Editar PDF
edit-description = Modifica el texto, las imágenes y las formas que ya están en la página.
edit-card-text = Texto
edit-card-images = Imágenes
edit-card-shapes = Formas
edit-card-pages = Páginas
edit-inspector-page = Página { $page }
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
edit-inspector-lock-oblique = Los lados de esta imagen no van en la dirección de los de la página, así que siempre mantiene sus proporciones. Con otras se deformaría.
edit-inspector-invalid = Ese valor dejaría la selección fuera de la página o demasiado pequeña. Se ha restaurado el campo.
edit-inspector-align = Alinear
edit-inspector-align-left = Alinear bordes izquierdos
edit-inspector-align-center = Centrar horizontalmente
edit-inspector-align-right = Alinear bordes derechos
edit-inspector-align-top = Alinear bordes superiores
edit-inspector-align-middle = Centrar verticalmente
edit-inspector-align-bottom = Alinear bordes inferiores
edit-inspector-aligned = Selección alineada.
edit-inspector-already-aligned = La selección ya está alineada así.
edit-inspector-center = Centrar en la página
edit-inspector-center-horizontal = Centrar horizontalmente en la página
edit-inspector-center-vertical = Centrar verticalmente en la página
edit-inspector-already-centered = La selección ya está centrada así.
edit-inspector-distribute = Repartir
edit-inspector-distribute-horizontal = Repartir en horizontal con huecos iguales
edit-inspector-distribute-vertical = Repartir en vertical con huecos iguales
edit-inspector-distributed = Selección repartida.
edit-inspector-already-distributed = La selección ya está repartida así.
edit-inspector-match = Igualar tamaño
edit-inspector-match-width = Igualar ancho: las imágenes y formas toman el ancho de la más ancha (el texto no cambia y una imagen girada un ángulo que no es múltiplo de 90° mantiene sus proporciones)
edit-inspector-match-height = Igualar alto: las imágenes y formas toman el alto de la más alta (el texto no cambia y una imagen girada un ángulo que no es múltiplo de 90° mantiene sus proporciones)
edit-inspector-matched = Tamaños igualados.
edit-inspector-already-matched = Las imágenes y formas ya tienen ese tamaño.
edit-inspector-match-too-small = El elemento más grande no llega al tamaño mínimo de un elemento, así que no se ha cambiado nada.
# Menú contextual de la selección en Editar PDF (issue #922).
edit-menu-align-left = Izquierda
edit-menu-align-center = Centro
edit-menu-align-right = Derecha
edit-menu-align-top = Arriba
edit-menu-align-middle = En medio
edit-menu-align-bottom = Abajo
edit-menu-center-horizontal = Horizontalmente
edit-menu-center-vertical = Verticalmente
edit-menu-distribute-horizontal = Espaciado horizontal
edit-menu-distribute-vertical = Espaciado vertical
edit-menu-match-width = Ancho
edit-menu-match-height = Alto
edit-menu-align-needs = Para alinear hacen falta dos o más elementos en una misma página.
edit-menu-center-needs = Solo se puede centrar una selección que esté en una sola página.
edit-menu-distribute-needs = Para repartir hacen falta tres o más elementos en una misma página.
edit-menu-match-grouped = Los elementos de un grupo conservan su tamaño. Desagrúpalos para igualar tamaños.
edit-menu-match-needs = Para igualar tamaños hacen falta dos o más imágenes o formas.
edit-menu-match-side-needs = Menos de dos imágenes o formas de la selección tienen ese lado que igualar.
edit-menu-selection-gone = La selección cambió antes de ejecutar la opción del menú, así que no se ha hecho nada.
edit-menu-replace-image = Reemplazar imagen…
edit-menu-extract-image = Extraer imagen…
edit-menu-extract-image-unsaved = Esta imagen tiene cambios sin guardar. Guarda el documento antes de extraerla.
edit-menu-extract-image-inline = Esta imagen está guardada dentro del contenido de la página y todavía no se puede extraer.
edit-menu-extract-image-unsupported = Esta imagen está guardada en una codificación que todavía no se puede extraer.
edit-menu-extract-image-not-found = No se pudo leer la imagen de la página: { $reason }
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
group-locked = La selección incluye un objeto bloqueado. Desbloquéala primero.
lock-title = Bloqueo
lock-toggle = Bloquear o desbloquear
lock-lock = Bloquear
lock-unlock = Desbloquear
lock-locked =
    { $count ->
        [one] Se bloqueó { $count } elemento. Los bloqueos duran mientras el documento está abierto.
       *[other] Se bloquearon { $count } elementos. Los bloqueos duran mientras el documento está abierto.
    }
lock-unlocked =
    { $count ->
        [one] Se desbloqueó { $count } elemento.
       *[other] Se desbloquearon { $count } elementos.
    }
lock-refused = Este objeto está bloqueado. Desbloquéalo para cambiarlo.
lock-refused-several = La selección incluye un objeto bloqueado. Desbloquéala para cambiarla.
lock-refused-line = La línea debajo de este texto o a través de él está bloqueada. Selecciona esa línea y desbloquéala.
lock-selection-changed = La selección ha cambiado. Vuelve a seleccionar los objetos.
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
mirror-one-page = Solo se puede reflejar una selección en una sola página.
rotate-angle = Ángulo
rotate-angle-name = Ángulo de la imagen, en grados hacia la derecha
rotate-by = Girar
rotate-by-name = Grados que se gira la selección, hacia la derecha
rotate-invalid = Eso no es un ángulo. Escribe grados, por ejemplo 45 o -12,5. Se ha restaurado el campo.
rotate-left = Girar 90° a la izquierda
rotate-right = Girar 90° a la derecha
rotate-done = Se giró.
rotate-text = El texto no se puede girar. Selecciona solo imágenes y formas.
rotate-drawn-again = La selección incluye algo que la página dibuja en más de un lugar, así que no se puede girar.
rotate-collapses = No se puede leer la posición de la selección, así que no se puede girar.
rotate-unmeasured = No se puede leer el contorno exacto de la selección, así que solo se puede girar en múltiplos de 90°.
rotate-one-page = Solo se puede girar una selección en una sola página.
# $unit (String) - the unit symbol, such as mm.
crop-title = Recortar ({ $unit })
crop-left = Izquierda
crop-top = Arriba
crop-right = Derecha
crop-bottom = Abajo
crop-left-name = Parte oculta a la izquierda de la imagen, en { $unit }
crop-top-name = Parte oculta arriba en la imagen, en { $unit }
crop-right-name = Parte oculta a la derecha de la imagen, en { $unit }
crop-bottom-name = Parte oculta abajo en la imagen, en { $unit }
crop-reset = Quitar el recorte
crop-none = Esta imagen no está recortada.
crop-note = La parte oculta sigue en el archivo y otras personas pueden recuperarla. No recortes para eliminar información privada.
crop-done = Imagen recortada.
crop-reset-done = La imagen vuelve a verse entera.
crop-invalid = Escribe cuánto quieres ocultar, 0 o más. Se ha restaurado el campo.
crop-too-much = Eso ocultaría toda la imagen o casi toda. Se ha restaurado el campo.
crop-inline = Esta imagen está guardada dentro del contenido de la página y no se puede recortar.
crop-in-form = Esta imagen forma parte de un grupo de dibujos que el archivo puede usar en más de un lugar, así que no se puede recortar.
crop-unmeasured = No se puede leer la posición de esta imagen, así que no se puede recortar.
restack-one-page = Solo una selección en una sola página puede cambiar de orden.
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
edit-extract-image-title = Extraer imagen
edit-extract-image-accept = Extraer
edit-extract-image-filter-png = Imagen PNG
edit-extract-image-filter-jpeg = Imagen JPEG
edit-extract-image-file-name = { $document }-pagina{ $page }-imagen.{ $extension }
edit-extract-image-did = Imagen extraída en { $file }.
edit-extract-image-did-whole = Imagen entera extraída en { $file }, incluida la parte oculta por el recorte.
edit-extract-image-failed = No se pudo escribir { $file }: { $error }
edit-mode = Editar contenido
edit-mode-tooltip = Activa la edición de contenido y haz clic en el texto de la página para seleccionarlo
edit-insert-text = Insertar texto
edit-insert-text-tooltip = Haz clic en la página para colocar un nuevo cuadro de texto
edit-delete-text = Eliminar texto
edit-delete-text-tooltip = Elimina de la página el texto seleccionado o el que estás reescribiendo
edit-style-bold = Negrita
edit-style-bold-tooltip = Pone en negrita el texto seleccionado o el que estás reescribiendo
edit-style-italic = Cursiva
edit-style-italic-tooltip = Pone en cursiva el texto seleccionado o el que estás reescribiendo
edit-style-underline = Subrayado
edit-style-underline-tooltip = Subraya el texto seleccionado o el que estás reescribiendo
edit-style-bold-fixed = La fuente de este texto es negrita y la página no tiene su versión normal, así que no se puede quitar la negrita
edit-style-italic-fixed = La fuente de este texto es cursiva y la página no tiene su versión recta, así que no se puede quitar la cursiva
edit-style-unavailable = No se puede leer el estilo de este texto: guarda el documento antes de cambiarlo.
edit-style-select-whole-run = La selección parte un trozo de texto que tiene un único estilo. Selecciónalo entero para cambiarle el estilo.
edit-style-commit-edit-first = El texto ha cambiado. Confirma primero la edición y después selecciona la parte cuyo estilo quieras cambiar.
edit-text-restyled = Estilo del texto cambiado.
edit-format-copy = Copiar formato
edit-format-copy-tooltip = Copia el formato del texto seleccionado; después haz clic en un texto para darle ese formato
edit-format-paste = Pegar formato
edit-format-copied = Formato copiado. Selecciona un texto y pulsa { $keys } para darle ese formato.
edit-format-armed = Formato copiado: haz clic en un texto para darle ese formato.
edit-format-done = Formato aplicado.
edit-format-same = El texto ya tiene ese formato.
edit-format-none = Todavía no se ha copiado ningún formato. Selecciona un texto y pulsa { $keys } para copiar el suyo.
edit-format-no-text = Selecciona primero un texto.
edit-format-editing = Termina de reescribir el texto para copiar su formato.
edit-format-mixed = Los textos seleccionados no tienen ningún formato en común.
edit-format-size-out-of-range = El texto puede medir de 1 a 1000 puntos, y el tamaño copiado no está en ese margen.
edit-format-letters-out-of-range = El espaciado entre letras copiado es demasiado amplio o demasiado estrecho para un texto de este tamaño.
edit-text-look-font = Fuente
edit-text-look-size = Tamaño
edit-text-look-letters = Espacio entre letras
edit-text-look-color = Color
edit-text-look-alignment = Alineación
edit-text-look-spacing = Interlineado
edit-text-look-left = Izquierda
edit-text-look-center = Centro
edit-text-look-right = Derecha
edit-text-look-justified = Justificado
edit-text-look-align-left = Alinear las líneas a la izquierda
edit-text-look-align-center = Centrar las líneas
edit-text-look-align-right = Alinear las líneas a la derecha
edit-text-look-align-justified = Justificar las líneas, de borde a borde salvo la última
edit-text-look-spacing-name = Interlineado del párrafo seleccionado, en puntos
edit-text-look-mixed = Varios
edit-text-look-unknown = Desconocido
# $font (String) - the name of a font, edit-text-look-mixed or edit-text-look-unknown.
edit-text-look-font-name = Fuente del texto seleccionado: { $font }
edit-text-look-size-name = Tamaño del texto seleccionado, en puntos
edit-text-look-size-name-mixed = Tamaño del texto seleccionado, en puntos: varios
edit-text-look-letters-name = Espacio entre letras del texto seleccionado, en puntos
edit-text-look-letters-name-mixed = Espacio entre letras del texto seleccionado, en puntos: varios
# $color (String) - its #RRGGBB value, edit-text-look-mixed or edit-text-look-unknown.
edit-text-look-color-name = Color del texto seleccionado: { $color }
edit-text-look-color-title = Elegir el color del texto
edit-text-look-done = Texto cambiado.
edit-text-look-editing = Termina de reescribir el texto para cambiar su aspecto.
edit-text-look-size-invalid = El tamaño del texto es un número de puntos del 1 al 1000. Se ha restaurado el campo.
edit-text-look-invisible = Este texto es invisible, como el que hay detrás de una página escaneada, así que no se puede cambiar su aspecto.
edit-text-look-clips = Este texto recorta lo que se dibuja después, así que no se puede cambiar su aspecto.
edit-text-look-outline = De este texto solo se dibuja el contorno, así que no se puede cambiar su color de relleno.
edit-text-look-drawn-glyphs = La fuente de este texto dibuja sus propias letras, así que no se puede cambiar su aspecto.
edit-text-look-drawn-again = Este texto forma parte de un contenido que la página dibuja más de una vez, así que no se puede cambiar su aspecto en un solo sitio.
edit-text-look-no-size = Este texto se dibuja sin ningún tamaño, así que no se puede cambiar.
edit-text-look-borrowed-color = El color de este texto se define fuera del contenido del que forma parte, así que no se puede cambiar.
edit-text-look-not-a-paragraph = Solo se pueden mover las líneas de un párrafo entero, con todo su texto seleccionado.
edit-text-look-shared-line = Una línea de este párrafo tiene otro texto al lado, así que no se pueden mover sus líneas.
edit-text-look-painted-twice = Este texto se dibuja dos veces casi en el mismo sitio, así que no se pueden mover sus líneas sin dejar atrás una de las copias.
edit-text-look-in-the-way = Hay otro texto entre las líneas de este párrafo, o donde irían, así que no se pueden mover.
edit-text-look-text-beside = Hay texto al lado de líneas de este párrafo, como en columnas o en una tabla, así que no se puede cambiar su interlineado.
edit-text-look-not-level = Este texto no está horizontal en la página tal como se ve, así que no se pueden mover sus líneas.
edit-text-look-in-form = Este texto forma parte de un contenido que la página dibuja de una pieza, así que no se pueden mover sus líneas.
edit-text-look-clipped = Las líneas de este texto podrían salirse de la página, o de la zona de ella en la que se ven, así que no se pueden mover.
edit-text-look-spacing-invalid = El interlineado es un número de puntos entre 0,9 y 2,4 veces el tamaño del texto. Se ha restaurado el campo.
edit-text-look-letters-invalid = El espacio entre letras es un número de puntos entre -0,2 y 1 veces el tamaño del texto. Se ha restaurado el campo.
edit-text-look-no-spaces = Los espacios entre las palabras de este texto no se pueden ensanchar, así que no se puede justificar.
edit-text-look-gaps-too-wide = Una línea de este párrafo es demasiado corta para llenar el ancho sin huecos muy grandes, así que no se puede justificar.
edit-text-look-words-put-apart = Los espacios entre las palabras de este texto justificado no se pueden estrechar, así que solo puede seguir justificado.
edit-text-look-letters-missing = Algunas letras de este texto no se pueden escribir con esa fuente, así que no se puede cambiar su fuente.
edit-insert-image = Insertar imagen
edit-insert-image-tooltip = Haz clic en la página para insertar una imagen
edit-replace-image = Reemplazar imagen
edit-replace-image-tooltip = Sustituye la imagen seleccionada por un archivo del disco
edit-delete-image = Eliminar imagen
edit-delete-image-tooltip = Elimina de la página la imagen seleccionada
edit-delete-shape = Eliminar forma
edit-delete-shape-tooltip = Elimina de la página la línea, el borde o el recuadro seleccionado
edit-quick-actions = Acciones rápidas
selection-markup-color = Color de marcado { $color }
selection-more = Más
selection-find-in-document = Buscar en el documento
edit-quick-retype = Editar texto
edit-quick-retype-tooltip = Reescribe el texto seleccionado en su sitio
edit-quick-replace = Reemplazar
edit-quick-cut = Cortar
edit-quick-cut-tooltip = Corta la selección al portapapeles
edit-quick-copy = Copiar
edit-quick-copy-tooltip = Copia la selección al portapapeles
edit-quick-delete = Eliminar
edit-quick-delete-tooltip = Elimina la selección de la página
edit-watermark = Añadir marca de agua
edit-watermark-tooltip = Aplica el mismo texto en las páginas que elijas
edit-watermark-hint = La marca de agua se incorpora al contenido de las páginas y se deshace en un solo paso.
edit-no-document = Abre un PDF para editar el texto y las imágenes de sus páginas.
edit-no-text-selected = Haz clic en el texto para seleccionarlo; haz doble clic para reescribirlo o arrástralo para moverlo.
edit-text-selected = Texto seleccionado: arrástralo para moverlo, pulsa Supr para eliminarlo o haz doble clic o pulsa F2 para reescribirlo.
edit-text-editing = Reescribiendo texto: pulsa Intro para conservarlo o Esc para cancelar, o elimínalo.
edit-paragraph-editing = Reescribiendo un párrafo: Intro empieza una línea nueva, Ctrl+Intro o hacer clic fuera lo conserva, Esc cancela.
edit-no-image-selected = Haz clic en una imagen de la página para seleccionarla.
edit-image-selected = Imagen seleccionada: puedes reemplazarla o eliminarla.
edit-image-pending = Esta imagen tiene un cambio sin guardar: guarda el documento antes de reemplazarla.
edit-image-replaced-unsaved = La selección incluye una imagen que se reemplazó y aún no se ha guardado: guarda el documento antes de cambiarla.
edit-no-shape-selected = Haz clic en una línea, un borde o un recuadro sombreado de la página para seleccionarlo.
edit-shape-selected = Forma seleccionada: arrástrala para moverla, arrastra una esquina para cambiar su tamaño o pulsa Supr.

## Edit PDF: mode activation messages

edit-mode-armed = Edición de contenido activada: haz clic en el texto para seleccionarlo o haz doble clic para reescribirlo.
edit-mode-disarmed = Edición de contenido desactivada.
edit-insert-text-armed = Inserción de texto activada: haz clic en la página para colocar un nuevo cuadro de texto.
edit-insert-image-armed = Inserción de imágenes activada: haz clic en la página para insertar una imagen.

## Signing: certificate section, choosers and unlock prompts
# Adapter and module error details arrive untranslated as { $error }.

sign-heading = Firma digital
sign-choose-pfx = Elegir certificado de firma (.pfx)…
sign-use-token = Usar tarjeta o token…
sign-use-nss = Usar un certificado de este equipo…
sign-signed-indicator = ✓ Este documento está firmado digitalmente.
sign-open = Abrir
sign-cancel = Cancelar
sign-unlock = Desbloquear
sign-not-local-file = La ubicación seleccionada no es un archivo local.
sign-not-local-folder = La ubicación seleccionada no es una carpeta local.
sign-pfx-filter = Certificados PKCS#12
sign-pfx-chooser-title = Elegir certificado de firma
sign-pfx-password-title = Se necesita la contraseña del certificado
sign-pfx-reading = Leyendo el archivo de certificado...
sign-pfx-no-identities = Este archivo de certificado no contiene identidades de firma utilizables.
sign-pfx-waiting = Esperando la contraseña del certificado.
sign-pfx-wrong-password = La contraseña no es correcta o el archivo no es un certificado PKCS#12 válido.
sign-pfx-read-failed = No se pudo leer el archivo de certificado: { $error }
sign-certificate-cancelled = Selección de certificado cancelada.
sign-found-identities =
    { $count ->
        [one] Se encontró { $count } identidad de firma: { $names }
       *[other] Se encontraron { $count } identidades de firma: { $names }
    }
sign-pkcs11-filter = Módulos PKCS#11
sign-pkcs11-chooser-title = Elegir módulo PKCS#11
sign-pkcs11-pin-title = Se necesita el PIN de la tarjeta o el token
sign-pkcs11-reading = Leyendo la tarjeta o el token...
sign-pkcs11-waiting = Esperando el PIN del token.
sign-pkcs11-no-identities = No se encontraron identidades de firma. Comprueba el PIN y que la tarjeta o el token contenga un certificado.
sign-pkcs11-load-failed = No se pudo cargar el módulo PKCS#11: { $error }
sign-pkcs11-cancelled = Selección de tarjeta o token cancelada.
sign-nss-filter = Módulos NSS
sign-nss-module-chooser-title = Elegir el módulo de certificados NSS (libsoftokn3.so)
sign-nss-profile-chooser-title = Elegir la carpeta de la base de datos de certificados
sign-nss-password-title = Contraseña de la base de datos de certificados
sign-nss-password-hint = Déjalo en blanco si tus certificados no tienen contraseña.
sign-nss-reading = Leyendo la base de datos de certificados...
sign-nss-waiting = Esperando la contraseña de la base de datos de certificados.
sign-nss-no-identities = No se encontraron certificados de firma. Comprueba la contraseña y que este equipo tenga certificados importados.
sign-nss-load-failed = No se pudo cargar la base de datos de certificados: { $error }
sign-nss-invalid-path = No se puede usar la ruta de la base de datos de certificados { $path }.

## Signing: identity picker, refusals and writing the signed PDF

sign-picker-title = Elegir una identidad de firma
sign-picker-prompt = Firmar este documento con:
sign-picker-sign = Firmar
sign-picker-none-chosen = Elige una identidad de firma.
sign-cancelled = Firma cancelada.
sign-chooser-title = Guardar el PDF firmado
sign-busy = Firmando el PDF...
sign-done = PDF firmado y vuelto a abrir.
sign-failed = No se pudo firmar el PDF: { $error }
sign-no-document = Abre un PDF antes de firmar.
sign-unsaved-changes = Guarda los cambios antes de firmar este documento.
sign-not-signable = Este documento no se puede firmar.

## Drawn signature: entry, pad, saved-signature offer and placement

signature-draw = Dibujar firma…
signature-draw-tooltip = Dibuja tu firma con el ratón y haz clic en una página para colocarla como imagen
signature-pad-title = Dibuja tu firma
signature-remember = Recordar en este equipo
signature-clear = Borrar
signature-cancel = Cancelar
signature-use = Usar
signature-offer-title = Tu firma
signature-offer-preview = Tu firma guardada
signature-offer-unshowable = Esta firma guardada ya no se puede mostrar.
signature-draw-new = Dibujar otra
signature-delete = Eliminar
signature-no-document = Abre un PDF antes de dibujar una firma.
signature-unrenderable = No se pudo convertir la firma en una imagen.
signature-not-remembered = No se pudo recordar tu firma. Haz clic en una página para colocarla.
signature-forgotten = Tu firma guardada se ha eliminado de este equipo.
signature-armed = Haz clic en una página para colocar tu firma.
signature-disarmed = Firma desactivada.
signature-stale = Esa firma se dibujó para otro documento. Vuelve a dibujarla para colocarla.

## Organize: header, view switch and hints

organize-heading = Organizar páginas
organize-import-progress-name = Progreso de la importación de PDF
organize-cancel-import = Cancelar
organize-undo = Deshacer
organize-redo = Rehacer
organize-add-pdfs = Añadir PDF
organize-extract = Extraer
organize-extract-tooltip = Guardar las páginas elegidas como un PDF nuevo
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
organize-block-delete = Eliminar { $name }
organize-blank-pages = Páginas en blanco
organize-blank-page = Página en blanco
organize-imported-pdf = PDF importado
organize-page-rotate-left = Girar la página a la izquierda
organize-page-rotate-right = Girar la página a la derecha
organize-page-move-earlier = Mover la página antes
organize-page-move-later = Mover la página después
organize-page-delete = Eliminar la página

## Organize: page operation results and refusals

organize-no-document = Abre un PDF antes de organizar sus páginas.
organize-invalid-position = La posición de la página no es válida.
organize-page-gone = La página ya no existe.
organize-pages-gone = Esas páginas ya no existen.
organize-move-page-failed = No se pudo mover la página.
organize-move-document-failed = No se pudo mover el documento.
organize-delete-page-failed = No se pudo eliminar la página.
organize-delete-document-failed = No se pudo eliminar el documento.
organize-rotate-page-failed = No se pudo girar la página.
organize-rotate-document-failed = No se pudo girar el documento.
organize-moved-page = Página { $from } movida a la posición { $to }.
organize-moved-pages =
    { $count ->
        [one] { $count } página movida a la posición { $to }.
       *[other] { $count } páginas movidas a la posición { $to }.
    }
organize-deleted-page = Página { $page } eliminada.
organize-deleted-pages =
    { $count ->
        [one] { $count } página eliminada.
       *[other] { $count } páginas eliminadas.
    }
organize-rotated-page-left = Página { $page } girada a la izquierda.
organize-rotated-page-right = Página { $page } girada a la derecha.
organize-rotated-pages-left =
    { $count ->
        [one] { $count } página girada a la izquierda.
       *[other] { $count } páginas giradas a la izquierda.
    }
organize-rotated-pages-right =
    { $count ->
        [one] { $count } página girada a la derecha.
       *[other] { $count } páginas giradas a la derecha.
    }

## Organize: adding PDFs (chooser, progress, passwords and results)

organize-import-filter = Archivos PDF
organize-import-chooser-title = Añadir PDF
organize-import-accept = Añadir
organize-import-cancelled = Importación de PDF cancelada.
organize-import-changed = Importación de PDF cancelada porque el documento ha cambiado.
organize-import-not-local = Todos los PDF seleccionados deben ser archivos locales.
organize-import-checking = Comprobando los PDF seleccionados...
organize-import-progress = { $completed } de { $total } PDF
organize-import-worker-stopped = El proceso de importación de PDF se detuvo de forma inesperada.
organize-import-unnamed = PDF seleccionado
organize-import-failed = No se pudo importar { $name }: { $error }
organize-import-no-copying = No se pudo importar { $name }: el PDF no permite copiar sus páginas.
organize-import-no-pages = No se pudo importar { $name }: el PDF no tiene páginas.
organize-import-too-many-pages = Los PDF seleccionados tienen demasiadas páginas.
organize-import-source-ids-exhausted = Se han agotado los identificadores de PDF importados.
organize-import-page-ids-exhausted = Se han agotado los identificadores de página.
organize-import-password-title = Se necesita una contraseña
organize-import-password-prompt = Introduce la contraseña de { $name }.
organize-import-password-wrong = La contraseña no es correcta. Inténtalo de nuevo.
organize-import-password-cancel = Cancelar la importación
organize-import-unlock = Desbloquear
organize-import-password-waiting = Esperando la contraseña de { $name }.
organize-import-warning-title = Parte de la información del documento no se conservará
organize-import-warning-cancel = Cancelar
organize-import-anyway = Importar de todos modos
organize-import-apply-failed = No se pudieron añadir los PDF seleccionados.
organize-imported-pages =
    { $count ->
        [one] { $count } página importada.
       *[other] { $count } páginas importadas.
    }

## Write chains: shared by every write (destination chooser, replace guard,
## signature warning). File-system details arrive untranslated as { $error }.

write-no-save-backing = Este documento no tiene una copia base desde la que guardarse.
write-pdf-filter = Archivos PDF
write-accept = Guardar
write-not-local-file = La ubicación seleccionada no es un archivo local.
write-check-failed = No se pudo comprobar si { $path } ya existe: { $error }
write-replace-title = ¿Reemplazar el PDF existente?
write-replace-cancel = Cancelar
write-replace = Reemplazar
# A save onto the document's own symbolic link writes the file the link
# points at. { $target } is that file's full path; { $link } is the link's
# file name.
write-replace-through-link-title = ¿Reemplazar «{ $target }», al que apunta «{ $link }»?
write-link-target-not-replaceable = «{ $link }» apunta a { $target }, que no se puede reemplazar. Elige otro nombre.
write-link-target-open-elsewhere = «{ $link }» apunta a { $target }, que está abierto en otra pestaña. Cierra esa pestaña primero o elige otro nombre.
write-link-target-folder-unavailable = «{ $link }» apunta a { $target }, en una carpeta que no existe o en la que no se puede escribir. Elige otro nombre.
write-link-target-appeared = «{ $link }» apunta a { $target }, que ahora existe: otro programa lo creó mientras se guardaba. No se sobrescribió nada y tus cambios aún no están guardados. Vuelve a guardar para decidir si quieres reemplazarlo.
# The save went to recreate the missing file { $target }, but its folder has
# no hard links (as on some network or FAT drives). Without them the save
# cannot make sure it creates a new file instead of replacing one that
# appeared there meanwhile, so it wrote nothing.
write-link-target-create-unsupported = «{ $link }» apunta a { $target }, que no existe, y su carpeta no permite crearlo sin arriesgarse a reemplazar un archivo que aparezca mientras tanto. No se escribió nada. Elige otro nombre.
write-signature-title = Al guardar se romperá la firma de este documento
write-signature-detail =
    Este documento está firmado. Al guardar se reescribe el archivo, así que la firma dejará de coincidir con lo que cubre.

    No se elimina: el archivo guardado sigue llevando la firma, y los lectores de PDF la mostrarán como no válida, no como ausente.

    Para conservar una copia que siga siendo válida, cancela y guarda en otro archivo.
write-signature-cancel = Cancelar
write-signature-proceed = Guardar de todos modos

## Save: refusals and progress

save-no-document = Abre un PDF antes de guardarlo.
save-not-editable = Este documento no se puede guardar como un PDF editable.
save-chooser-title = Guardar PDF
save-cancelled = Guardado cancelado.
save-busy = Guardando el PDF...
save-done = PDF guardado y vuelto a abrir.
save-failed = No se pudo guardar el PDF: { $error }
save-wait-for-job = Espera a que termine la operación en curso en este documento antes de guardar.

## Preview refresh after an edit

preview-refreshing = Actualizando la vista previa...
preview-failed = No se pudo actualizar la vista previa: { $error }

## Protect: password dialog, hints and progress

protect-no-document = Abre un PDF antes de protegerlo.
protect-not-protectable = Este documento no se puede proteger.
protect-dialog-title = Proteger con contraseña
protect-open-label = Contraseña para abrir el documento
protect-permissions-label = Contraseña de permisos
protect-permissions-tooltip = Determina qué pueden hacer los lectores con el documento una vez abierto y levanta esas restricciones para quien la tenga. No puede ser igual que la contraseña de apertura.
protect-cancel = Cancelar
protect-accept = Proteger
protect-open-missing = Introduce la contraseña que pedirá el documento al abrirlo.
protect-permissions-missing = Introduce la contraseña de permisos.
protect-same-passwords = Las dos contraseñas deben ser distintas. Si fueran iguales, cualquiera que pueda abrir el documento podría cambiar también lo que permite.
protect-chooser-title = Guardar el PDF protegido
protect-cancelled = Protección cancelada.
protect-busy = Protegiendo el PDF...
protect-done = PDF protegido, guardado y vuelto a abrir.
protect-failed = No se pudo proteger el PDF: { $error }

## Compress: refusals, dialog, presets and sizes

compress-no-document = Abre un PDF antes de comprimirlo.
compress-not-editable = Este documento no se puede guardar como un PDF editable.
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
compress-chooser-title = Guardar el PDF comprimido
compress-cancelled = Compresión cancelada.
compress-busy = Comprimiendo el PDF...
compress-done = PDF comprimido.
compress-failed = No se pudo comprimir el PDF: { $error }

## Split: refusals, dialog, folder and results

split-no-document = Abre un PDF antes de dividirlo.
split-no-pages = Este documento no tiene páginas que dividir.
split-one-page = Un documento de una sola página no se puede dividir.
split-not-editable = Este documento no se puede dividir como un PDF editable.
split-document-changed = El documento cambió mientras se elegían los cortes. Inténtalo de nuevo.
split-dialog-title = Dividir PDF
split-cuts-label = Dividir después de la página
split-range-hint = Este documento tiene { $total } páginas. Cada corte empieza un archivo nuevo.
split-cancel = Cancelar
split-accept = Dividir
split-not-local-folder = La ubicación seleccionada no es una carpeta local.
split-check-failed = No se pudo comprobar si { $name } ya existe: { $error }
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
split-part-failed = No se pudo escribir { $name }: { $error }
split-summary = PDF dividido en { $count } archivos en { $folder }.
split-signed-note = El documento original está firmado, así que la firma de cada parte ya no es válida.
split-chooser-title = Dividir el PDF en una carpeta
split-cancelled = División cancelada.
split-busy = Dividiendo el PDF...
split-done = PDF dividido.
split-failed = No se pudo dividir el PDF: { $error }

## Extract: refusals, dialog and results

extract-no-document = Abre un PDF antes de extraer páginas de él.
extract-no-pages = Este documento no tiene páginas que extraer.
extract-not-editable = No se pueden extraer páginas de este documento como un PDF editable.
extract-document-changed = El documento cambió mientras se elegía el destino. Inténtalo de nuevo.
extract-empty-selection = Escribe qué páginas quieres extraer, por ejemplo 1-3,7.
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
extract-chooser-title = Guardar el PDF extraído
extract-cancelled = Extracción cancelada.
extract-busy = Extrayendo páginas...
extract-done = Páginas extraídas.
extract-failed = No se pudieron extraer las páginas: { $error }

## Flatten annotations into a copy (#916)

flatten-no-document = Abre un PDF antes de aplanar sus anotaciones.
flatten-not-editable = Este documento no se puede aplanar como un PDF editable.
# $stem (String) - the document's file name without its extension.
flatten-file-name = { $stem }-aplanado
# $count (Number) - annotations flattened; $path (String) - destination path.
flatten-summary =
    { $count ->
        [one] Se ha aplanado { $count } anotación en { $path }.
       *[other] Se han aplanado { $count } anotaciones en { $path }.
    }
# $path (String) - destination path.
flatten-summary-none = No había anotaciones que aplanar. La copia se ha guardado en { $path }.
# $count (Number) - annotations kept because nothing could draw them.
flatten-kept-without-appearance =
    { $count ->
        [one] Se ha conservado { $count } anotación sin apariencia.
       *[other] Se han conservado { $count } anotaciones sin apariencia.
    }
flatten-signed-note = El documento original está firmado, así que la firma del PDF aplanado ya no es válida.
flatten-chooser-title = Guardar el PDF aplanado
flatten-cancelled = Aplanado cancelado.
flatten-busy = Aplanando las anotaciones...
flatten-done = Anotaciones aplanadas.
# $error (String) - technical detail, kept verbatim.
flatten-failed = No se pudieron aplanar las anotaciones: { $error }

## Opening documents: chooser, progress, results and page navigation

open-chooser-title = Abrir PDF
open-accept = Abrir
open-not-local-file = La ubicación seleccionada no es un archivo local.
open-window-unavailable = La ventana de la aplicación no está disponible.
open-blank-failed = No se pudo crear un PDF en blanco.
open-busy = Abriendo el PDF...
open-failed = No se pudo abrir el PDF: { $error }
open-no-pages = El PDF no contiene páginas.
open-go-to-page = Ir a la página { $page }
open-name-fallback = PDF abierto
open-name-sample = Documento de ejemplo
open-name-untitled = Documento sin título

## Unsaved-changes prompt (before closing a tab or the window)

open-unsaved-title = Cambios sin guardar
open-unsaved-detail-closing = El documento abierto tiene cambios que no se han guardado. Si cierras Vitela, se descartarán.
open-unsaved-cancel = Cancelar
open-unsaved-discard = Descartar
open-unsaved-save = Guardar
open-unsaved-kept = Se han conservado los cambios sin guardar.

## Crash recovery: offered on startup when a previous session closed
## unexpectedly with unsaved changes

recovery-title = ¿Recuperar los cambios sin guardar?
recovery-detail = Vitela se cerró inesperadamente mientras «{ $name }» tenía cambios sin guardar. Se puede restaurar una copia guardada el { $time }.
recovery-discard = Descartar
recovery-restore = Restaurar
recovery-restored = Se han recuperado los cambios sin guardar. Guarda el documento para conservarlos.
recovery-kept = Se ha conservado la copia recuperada para el próximo inicio.
recovery-unreadable = La copia recuperada no se pudo abrir y se ha descartado.
recovery-restore-failed = La copia recuperada no se pudo abrir ahora. Se ha conservado para el próximo inicio.
recovery-autosave-unavailable = El guardado automático no está disponible: los cambios sin guardar no se pueden escribir en la carpeta de recuperación. Guarda tu trabajo para conservarlo.

## Opening documents: password prompt for an encrypted PDF

open-password-title = Se necesita una contraseña
open-password-cancel = Cancelar
open-password-open = Abrir
open-password-busy = Abriendo el PDF protegido con contraseña...
open-password-waiting = Esperando la contraseña del documento.
open-password-wrong = La contraseña no es correcta. Inténtalo de nuevo.
open-password-cancelled = Se canceló la contraseña.

## Export images: refusals, dialog, folder and results
# Page-range parsing errors come from the core and stay English.

export-no-document = Abre un PDF antes de exportarlo.
export-no-pages = El PDF no tiene páginas que exportar.
export-document-no-pages = Este documento no tiene páginas que exportar.
export-dialog-title = Exportar páginas como imágenes
export-pages-label = Páginas
export-all-pages = Todas las páginas
export-current-page = Página actual
export-custom-pages = Páginas
export-format-label = Formato
export-resolution-label = Resolución (DPI)
export-cancel = Cancelar
export-accept = Exportar
export-page-too-large = La página { $page } es demasiado grande para generarla a { $dpi } DPI. Elige una resolución más baja.
export-cancelled = Exportación cancelada.
export-chooser-title = Exportar las imágenes a una carpeta
export-not-local-folder = La ubicación seleccionada no es una carpeta local.
export-busy =
    { $count ->
        [one] Exportando { $count } página…
       *[other] Exportando { $count } páginas…
    }
export-unfinished = La exportación no terminó.
export-summary =
    { $count ->
        [one] Se exportó { $count } página a { $folder }.
       *[other] Se exportaron { $count } páginas a { $folder }.
    }
export-prepare-failed = No se pudo preparar el documento para exportarlo: { $error }
export-page-failed = No se pudo exportar la página { $page }: { $error }
export-write-failed = No se pudo escribir { $name }: { $error }

## Add watermark: refusals and dialog
# Page-range parsing errors come from the core and stay English.

watermark-no-document = Abre un PDF antes de añadir una marca de agua.
watermark-cancelled = Marca de agua cancelada.
watermark-dialog-title = Añadir marca de agua
watermark-kind-label = Sello
watermark-kind-text = Texto
watermark-kind-picture = Imagen
watermark-text-label = Texto
# Pre-filled in the text entry and stamped into the PDF as typed.
watermark-default-text = BORRADOR
watermark-size-label = Tamaño (pt)
watermark-choose-picture = Elegir imagen…
watermark-no-picture = No se ha elegido ninguna imagen
watermark-picture-label = Imagen (PNG o JPEG)
watermark-scale-label = Tamaño (% de la página)
watermark-pages-label = Páginas
watermark-all-pages = Todas las páginas
watermark-current-page = Página actual
watermark-custom-pages = Páginas
watermark-opacity-label = Opacidad (%)
watermark-angle-label = Ángulo (grados)
watermark-position-label = Posición
watermark-over = Sobre el contenido de la página
watermark-under = Detrás del contenido de la página
watermark-cancel = Cancelar
watermark-accept = Añadir marca de agua
watermark-chooser-title = Elegir la imagen de la marca de agua
watermark-chooser-accept = Elegir
watermark-not-local-file = La ubicación seleccionada no es un archivo local.
watermark-read-failed = No se pudo leer { $path }: { $error }

## Add watermark: validation and results

watermark-no-pages = Este documento no tiene páginas que marcar.
watermark-text-required = Escribe el texto que se estampará en las páginas.
watermark-picture-required = Elige una imagen PNG o JPEG para estamparla en las páginas.
watermark-no-such-page = Este documento no tiene la página { $page }.
watermark-font-gap = La fuente de la marca de agua no puede mostrar «{ $character }». Usa letras latinas, dígitos y signos de puntuación.
watermark-invalid-picture = No se pudo leer ese archivo como una imagen PNG o JPEG. Elige otro.
watermark-not-recordable = No se puede añadir esta marca de agua a estas páginas.
watermark-summary =
    { $count ->
        [one] Marca de agua añadida a { $count } página.
       *[other] Marca de agua añadida a { $count } páginas.
    }

## Shared refusals: document permissions and editable-model availability

refusal-text-forbidden = Este documento no permite copiar ni extraer su texto.
refusal-text-unreadable = No se pudieron leer los permisos de este documento, así que no se puede extraer su texto.
refusal-annotation-forbidden = Este documento no permite cambiar sus anotaciones.
refusal-annotation-model-unavailable = No se pudo preparar este documento para cambiar sus anotaciones.
refusal-content-forbidden = Este documento no permite cambiar su contenido.
refusal-content-model-unavailable = No se pudo preparar este documento para cambiar su contenido.
refusal-assembly-forbidden = Este documento no permite añadir, quitar ni reordenar sus páginas.
refusal-assembly-unreadable = No se pudieron leer los permisos de este documento, así que no se pueden cambiar sus páginas.
refusal-print-forbidden = Este documento no permite imprimirlo.
refusal-rewrite-needs-passwords = Cambiar las páginas de este documento cifrado reescribe el archivo completo, lo que requiere sus contraseñas de usuario y de propietario. Vuelve a abrirlo con ambas para continuar.
refusal-rewrite-unsupported-encryption = El cifrado de este documento todavía no se puede reproducir al reescribir el archivo, así que no se pueden cambiar sus páginas.
refusal-page-no-longer-present = Esa página ya no forma parte del documento.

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
annotate-recent-colors = Colores recientes
annotate-recent-colors-tooltip = Aplica a la anotación seleccionada un color que usaste hace poco
annotate-stroke-width = Grosor de trazo
annotate-opacity = Opacidad
annotate-dash = Estilo de línea
annotate-dash-solid = Continua
annotate-dash-dashed = Discontinua
annotate-dash-dotted = Punteada
annotate-drawing-style-tooltip = Para el próximo trazo o forma que dibujes
annotate-smooth = Suavizar trazos
annotate-smooth-tooltip = Suaviza y simplifica cada trazo de tinta al terminar de dibujarlo, sin alejarlo más de unos 1,5 pt de lo que dibujaste
annotate-edit-text = Editar texto
annotate-delete = Eliminar
annotate-keep-tool = Mantener herramienta seleccionada
annotate-keep-tool-tooltip = Mantén activa la herramienta de anotación después de colocar cada anotación, hasta que elijas otra herramienta, vuelvas a pulsarla o pulses Escape
annotate-color-title = Elegir el color de la anotación

## Annotate: the selected annotation's Appearance card

annotate-appearance-title = Apariencia
annotate-appearance-color = Color
annotate-appearance-text-color = Color del texto
# $caption (String) - annotate-appearance-color or annotate-appearance-text-color; $color (String) - its #RRGGBB value.
annotate-appearance-color-name = { $caption }: { $color }
annotate-appearance-font = Fuente
annotate-appearance-size = Tamaño
annotate-appearance-opacity-name = Opacidad, en porcentaje
annotate-appearance-width-name = Grosor de trazo, en puntos
annotate-appearance-size-name = Tamaño del texto, en puntos
annotate-appearance-opacity-invalid = La opacidad es un número entero del 1 al 100. Se ha restaurado el campo.
annotate-appearance-width-invalid = El grosor de trazo es un número entero de puntos del 1 al 255. Se ha restaurado el campo.
annotate-appearance-size-invalid = El tamaño del texto es un número de puntos del 4 al 400. Se ha restaurado el campo.
annotate-appearance-text-no-room = El texto no cabría en su cuadro, y el cuadro no puede crecer lo suficiente donde está. Agrándalo o muévelo antes. No se ha cambiado nada.

## Annotate: the annotation's right-click menu

annotate-menu-edit = Editar
annotate-menu-recolor = Cambiar color
annotate-menu-other-color = Otro color…
annotate-menu-duplicate = Duplicar
annotate-color-yellow = Amarillo
annotate-color-green = Verde
annotate-color-blue = Azul
annotate-color-pink = Rosa
annotate-color-red = Rojo
annotate-menu-no-text = Esta anotación no tiene texto que editar.
annotate-menu-file-text = Este comentario venía en el archivo y su texto no se puede cambiar aquí.
annotate-menu-no-color = El color de esta anotación no se puede cambiar.
annotate-menu-no-thread = Solo las notas y los resaltados con comentario admiten respuestas.
annotate-menu-lock-comments-only = Solo se pueden bloquear los comentarios.

## Annotate: status messages and refusals

# $tool (String) - the localized tool name (annotate-tool-*).
annotate-tool-armed = Herramienta { $tool } activada: arrastra en una página para colocar la anotación.
annotate-tool-disarmed = Herramienta { $tool } desactivada.
annotate-markup-applied = Anotación ({ $tool }) aplicada al texto seleccionado. Los cambios están pendientes de guardar.
annotate-added = Anotación añadida ({ $tool }). Los cambios están pendientes de guardar.
annotate-not-markup = La herramienta { $tool } no marca texto.
# $error (String) - technical detail from the image decoder, kept verbatim.
annotate-image-unusable = No se pudo usar la imagen: { $error }
annotate-stamp-added = Sello de imagen añadido. Los cambios están pendientes de guardar.
annotate-undone = Cambio deshecho.
annotate-redone = Cambio rehecho.
annotate-undone-pending = Cambio deshecho. Los cambios están pendientes de guardar.
annotate-redone-pending = Cambio rehecho. Los cambios están pendientes de guardar.
annotate-edited = Anotación editada. Los cambios están pendientes de guardar.
annotate-deleted = Anotación eliminada. Los cambios están pendientes de guardar.
annotate-comment-locked = Este comentario está bloqueado. Desbloquéalo para eliminarlo.
annotate-comment-certified = La certificación de este documento no permite cambiar sus comentarios.
annotate-comment-locked-change = Este comentario está bloqueado. Desbloquéalo para cambiarlo.
annotate-unsupported = Vitela no puede hacer este cambio en esta anotación.
annotate-duplicated = Anotación duplicada. Los cambios están pendientes de guardar.
# $id (Number) - the annotation's internal number.
annotate-selected = Anotación { $id } seleccionada.
annotate-moved = Anotación movida. Los cambios están pendientes de guardar.
annotate-resized = Anotación redimensionada. Los cambios están pendientes de guardar.
annotate-color-stale = La selección de color ya no está vigente.
annotate-restyled = Estilo de la anotación cambiado. Los cambios están pendientes de guardar.
annotate-ink-needs-drag = Arrastra para dibujar una anotación de tinta.
annotate-note-needs-text = Escribe el texto de la nota antes de añadirla.
annotate-no-document = Abre un PDF antes de editar las anotaciones.
annotate-selection-gone = La anotación seleccionada ya no existe.
annotate-select-first = Selecciona primero una anotación.
annotate-drag-unsupported = Esa anotación no se puede cambiar de esta forma.

## Annotate: note and text box dialogs

annotate-note-canceled = Colocación de la nota cancelada.
annotate-note-no-dialog = No se pudo abrir el cuadro de diálogo de la nota.
# $page (Number) - one-based page number.
annotate-note-title = Añadir nota — página { $page }
annotate-note-text = Texto de la nota
annotate-dialog-cancel = Cancelar
annotate-dialog-add = Añadir
annotate-dialog-save = Guardar
annotate-dialog-text = Texto
annotate-note-added = Nota de texto añadida. Los cambios están pendientes de guardar.
annotate-text-box-add-canceled = Colocación del cuadro de texto cancelada.
annotate-text-box-edit-canceled = Edición del cuadro de texto cancelada.
annotate-text-box-needs-text = Escribe el texto del cuadro antes de añadirlo.
annotate-text-box-too-small = Ese cuadro de texto es demasiado pequeño.
annotate-text-box-select-first = Selecciona primero un cuadro de texto.
annotate-text-box-document-changed = El documento cambió mientras el cuadro de diálogo estaba abierto; no se añadió nada.
annotate-text-box-no-dialog = No se pudo abrir el cuadro de diálogo del cuadro de texto.
annotate-text-box-unchanged = El texto no ha cambiado.
# $character (String) - the first character the text box font cannot show.
annotate-text-box-encoding-gap = El carácter '{ $character }' no se puede usar en un cuadro de texto: se dibuja en Helvetica, que solo cubre texto de Europa occidental. Elimínalo y vuelve a intentarlo.
# $page (Number) - one-based page number.
annotate-text-box-add-title = Añadir cuadro de texto — página { $page }
annotate-text-box-edit-title = Editar cuadro de texto
annotate-text-box-added = Cuadro de texto añadido. Los cambios están pendientes de guardar.
annotate-text-box-edited = Cuadro de texto editado. Los cambios están pendientes de guardar.

## Edit PDF: content edit results and refusals

edit-no-window = La ventana de la aplicación no está disponible.
edit-text-deleted = Texto eliminado.
edit-text-moved-unsaved = Este texto se movió y aún no se ha guardado: guarda y vuelve a abrir el documento antes de reescribirlo.
edit-text-edit-unavailable = Este texto forma parte de un cambio sin guardar que ya no está disponible: guarda y vuelve a abrir el documento antes de volver a editarlo.
edit-text-updated = Texto actualizado.
edit-text-inserted = Texto insertado.
edit-insertion-not-deletable = Este texto aún no se ha guardado: deshaz la inserción para quitarlo.
edit-cancelled = Edición cancelada.
edit-text-retyped-unsaved = Este texto tiene un cambio sin guardar: guarda el documento antes de moverlo.
edit-save-first = Aquí ya hay un cambio sin guardar. Guarda el documento antes de volver a cambiarlo.
edit-save-first-other-edits = No se puede hacer antes de guardar porque este documento también tiene cambios sin guardar en anotaciones, formularios o páginas.
edit-save-first-imported = No se puede hacer antes de guardar porque se añadieron páginas de otro PDF.
edit-save-first-encrypted = No se puede hacer antes de guardar porque este documento está protegido con contraseña.
edit-save-first-signed = No se puede hacer antes de guardar porque este documento está firmado digitalmente.
edit-no-text-there = No hay texto que editar ahí.
edit-open-to-edit = Abre un PDF para editar su contenido.
edit-open-to-copy = Abre un PDF para copiar su contenido.
edit-text-moved = Texto movido.
edit-image-moved = Imagen movida.
edit-image-resized = Imagen redimensionada.
edit-image-deleted = Imagen eliminada.
edit-replace-image-title = Reemplazar imagen
edit-replace-image-accept = Reemplazar
edit-not-local-file = La ubicación seleccionada no es un archivo local.
# $path (String) - file path; $error (String) - technical detail, kept verbatim.
edit-read-failed = No se pudo leer { $path }: { $error }
edit-image-replaced = Imagen reemplazada.
edit-image-files = Archivos de imagen
edit-insert-image-title = Insertar imagen
edit-insert-image-accept = Insertar
# $error (String) - technical detail from the image decoder, kept verbatim.
edit-image-unusable = No se pudo usar la imagen: { $error }
edit-image-inserted = Imagen insertada.
edit-shape-moved = Forma movida.
edit-shape-resized = Forma redimensionada.
edit-shape-deleted = Forma eliminada.

## Edit PDF: multi-select and content clipboard

# $count (Number) - selected items.
edit-multi-selected =
    { $count ->
        [one] { $count } elemento seleccionado: arrástralo para moverlo, Supr lo elimina, Esc borra la selección.
       *[other] { $count } elementos seleccionados: arrástralos para moverlos, Supr los elimina, Esc borra la selección.
    }
edit-multi-nothing = No hay nada que seleccionar ahí.
edit-multi-moved = Selección movida.
edit-multi-deleted = Selección eliminada.
edit-multi-cleared = Selección borrada.
# $count (Number) - items placed on the content clipboard.
edit-clipboard-copied =
    { $count ->
        [one] { $count } elemento copiado.
       *[other] { $count } elementos copiados.
    }
edit-clipboard-cut =
    { $count ->
        [one] { $count } elemento cortado.
       *[other] { $count } elementos cortados.
    }
edit-clipboard-paste-off-page = El contenido solo se puede pegar en una página del documento.
edit-clipboard-pasted = Pegado.
# $count (Number) - items the duplicate copied.
edit-clipboard-duplicated =
    { $count ->
        [one] { $count } elemento duplicado. Los cambios están pendientes de guardar.
       *[other] { $count } elementos duplicados. Los cambios están pendientes de guardar.
    }

## Edit PDF: the selection repeated on other pages

edit-menu-repeat = Repetir en otras páginas…
edit-menu-repeat-needs = Este documento no tiene otra página en la que repetir.
edit-repeat-title = Repetir en otras páginas
edit-repeat-pages = Páginas que reciben una copia
edit-repeat-all = Todas las demás páginas
edit-repeat-odd = Páginas impares
edit-repeat-even = Páginas pares
edit-repeat-range = Páginas
edit-repeat-cancel = Cancelar
edit-repeat-accept = Repetir
edit-repeat-cancelled = No se repitió nada.
# $count (Number) - pages that get a copy with the choice made so far.
edit-repeat-count =
    { $count ->
        [one] { $count } página recibirá una copia.
       *[other] { $count } páginas recibirán una copia.
    }
edit-repeat-no-other = Así no queda ninguna página aparte de la que tiene la selección.
edit-repeat-range-empty = Escribe qué páginas reciben una copia, por ejemplo 1-3,7.
edit-repeat-range-open = Un intervalo necesita un número de página a cada lado, por ejemplo 1-3.
# $text (String) - what was typed where a page number belongs.
edit-repeat-range-number = «{ $text }» no es un número de página.
# $from (Number), $to (Number) - the two ends as typed.
edit-repeat-range-order = El intervalo { $from }-{ $to } va hacia atrás.
# $page (Number) - the page typed. $count (Number) - pages in the document.
edit-repeat-range-past =
    { $count ->
        [one] Este documento tiene { $count } página, así que la página { $page } no existe.
       *[other] Este documento tiene { $count } páginas, así que la página { $page } no existe.
    }
# $page (Number) - the first page that cannot take a copy, in these four.
edit-repeat-outside = La copia no cabría en la página { $page }, así que no se repitió nada. Excluye esa página o mueve la selección.
edit-repeat-turned = La página { $page } está girada de otra forma que esta, así que no se repitió nada. Excluye esa página o gírala igual.
edit-repeat-unsaved = La página { $page } se agregó y aún no está guardada, así que no se repitió nada. Guarda primero el documento o excluye esa página.
edit-repeat-unreadable = No se pudo leer el contenido de la página { $page }, así que no se repitió nada. Excluye esa página.
edit-repeat-changed = El documento cambió mientras esto estaba abierto, así que no se repitió nada. Ciérralo e inténtalo de nuevo.
# $count (Number) - pages that got a copy.
edit-repeat-did =
    { $count ->
        [one] Repetido en { $count } página. Los cambios están pendientes de guardar.
       *[other] Repetido en { $count } páginas. Los cambios están pendientes de guardar.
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
forms-none-choice = (ninguna)
forms-unsupported-field = Campo no compatible
forms-field-updated = Campo de formulario actualizado.

## Forms: edit mode and field results

forms-value-set = Valor del campo establecido. Los cambios están pendientes de guardar.
forms-renamed = Campo renombrado. Los cambios están pendientes de guardar.
forms-selection-gone = El campo de formulario seleccionado ya no existe.
forms-mode-armed = Edición de formularios activada: elige un tipo de campo para colocarlo o haz clic en un campo existente para seleccionarlo.
forms-mode-disarmed = Edición de formularios desactivada.
# $kind (String) - the localized field kind (forms-kind-*).
forms-kind-armed = { $kind }: arrastra en la página para colocar el campo.
forms-mode-armed-select = Edición de formularios activada: haz clic en un campo existente para seleccionarlo.
forms-no-document = Abre un PDF antes de editar los campos de formulario.
forms-deleted = Campo eliminado. Guarda para conservar el cambio o deshazlo para recuperarlo.
forms-added = Campo añadido ({ $kind }). Los cambios están pendientes de guardar.
forms-moved = Campo movido. Los cambios están pendientes de guardar.
forms-resized = Campo redimensionado. Los cambios están pendientes de guardar.
forms-restyled = Estilo del campo cambiado. Los cambios están pendientes de guardar.
forms-color-title = Elegir el color del campo
forms-color-stale = La selección de color ya no está vigente.

## Viewer: dropping and pasting files

drop-not-local = Solo se pueden soltar archivos PDF e imágenes locales.
paste-open-first = Abre un PDF antes de pegar una imagen.
paste-no-image = El portapapeles no contiene una imagen de mapa de bits.
drop-page-not-ready = La página aún no está lista para colocar la imagen.
drop-loading = Cargando el archivo soltado...
drop-unsupported = El archivo soltado no es un PDF ni una imagen compatible.
# $error (String) - technical detail from the file system, kept verbatim.
drop-read-failed = No se pudo leer el archivo soltado: { $error }
drop-images-one-at-a-time = Suelta las imágenes de una en una para colocarlas en una página.
drop-image-on-page = Suelta la imagen directamente sobre una página de un PDF abierto.

## Viewer: printing

print-open-first = Abre un PDF antes de imprimir.
print-preparing = Preparando la impresión…
# $error (String) - technical detail, kept verbatim.
print-prepare-failed = No se pudo preparar el documento para imprimirlo: { $error }
print-prepare-stopped = No se pudo preparar el documento para imprimirlo.
print-no-pages = El PDF no tiene páginas que imprimir.
print-failed = No se pudo imprimir.
# $error (String) - technical detail from GTK, kept verbatim.
print-error = No se pudo imprimir: { $error }

## Viewer: page rendering status

# $first, $last, $total (Number) - one-based visible page range and page count.
render-showing-pages = Mostrando las páginas { $first }-{ $last } de { $total }.
editor-page-dimensions = Tamaño de página (ancho × alto)
# $page, $total (Number) - one-based first page on screen and page count.
editor-footer-page = Página { $page } de { $total }
editor-footer-page-tooltip = Primera página en pantalla
editor-rulers = Reglas
editor-rulers-tooltip = Mostrar las reglas horizontal y vertical de la página
editor-guides-ruler-tooltip = Arrastra hacia la página para añadir una guía
editor-guides-clear = Borrar guías
editor-guides-clear-tooltip = Quitar todas las guías de las reglas de este documento
editor-grid = Cuadrícula
editor-grid-enabled = Cuadrícula · { $spacing } { $unit }
editor-grid-show = Mostrar cuadrícula
editor-grid-snap = Ajustar a la cuadrícula
editor-pointer-tooltip = Posición del puntero en la página PDF
editor-pointer-coordinates = X: { $x } { $unit } · Y: { $y } { $unit }
editor-edge-snap = Ajustar a los bordes del contenido
editor-effective-zoom = Zoom efectivo
# Footer save state of the active document, shown at all times.
save-state-saved = Guardado
save-state-unsaved = Cambios sin guardar
save-state-saving = Guardando…
# A document with no file behind it (a new blank document, a sample) and no changes.
save-state-not-saved-yet = Sin guardar aún
save-state-tooltip = Si el documento coincide con su archivo
editor-spacing-overlay = Mostrar distancias entre objetos al arrastrar
editor-grid-spacing = Separación ({ $unit })
editor-page-center = Mostrar ejes centrales de la página
editor-page-margin = Mostrar márgenes ({ $unit })
editor-measure-distance = Arrastrar para medir distancia
editor-measure-area = Arrastrar para medir área rectangular
editor-measure-polygon = Marcar vértices · Esc para borrar
editor-measure-angle = Ángulo: punto, vértice, punto · Esc para borrar
editor-calibrate = Arrastrar referencia ({ $unit })
editor-unit = Unidades
editor-unit-mm = Milímetros (mm)
editor-unit-cm = Centímetros (cm)
editor-unit-in = Pulgadas (in)
editor-unit-pt = Puntos (pt)
editor-scale-reset = Restablecer escala 1:1
editor-scaled = a escala
editor-measure-crossing = Los lados se cruzan
# $page (Number) - one-based page number.
render-page-too-large = La página { $page } no se puede mostrar de forma segura con este tamaño.
# $page, $total (Number) - one-based page and page count; $error (String) - renderer detail, kept verbatim.
render-page-failed = No se pudo mostrar la página { $page } de { $total }: { $error }
render-sharpen-failed = No se pudo mostrar con más nitidez la página { $page } de { $total }: { $error }
# $page (Number) - one-based page; $returned, $requested (Number) - tile counts.
render-tile-mismatch = La página { $page } devolvió { $returned } mosaicos de los { $requested } solicitados.

## Viewer: text selection

selection-copy-empty = Selecciona texto antes de copiar.
# $count (Number) - characters copied.
selection-copied =
    { $count ->
        [one] { $count } carácter copiado al portapapeles.
       *[other] { $count } caracteres copiados al portapapeles.
    }

## Command palette (B27)

palette-title = Paleta de comandos
palette-search-placeholder = Buscar comandos…
palette-no-results = Ningún comando coincide.
palette-nothing-to-undo = No hay nada que deshacer.
palette-nothing-to-redo = No hay nada que rehacer.
palette-rotate-all-right = Girar todas las páginas a la derecha
palette-rotate-all-left = Girar todas las páginas a la izquierda

## Command palette search synonyms (B27 T-231): space-separated words a
## user might type for each command, matched alongside its label.

palette-mode-home-keywords = inicio portada recientes archivos
palette-mode-edit-keywords = cambiar modificar contenido texto imagen
palette-mode-annotate-keywords = comentar comentario revisar notas marcar
palette-mode-organize-keywords = páginas página ordenar reordenar borrar eliminar mover miniaturas
palette-mode-sign-keywords = firma certificado rellenar formulario
palette-mode-protect-keywords = contraseña cifrar encriptar bloquear seguridad permisos
palette-file-open-keywords = cargar documento examinar
palette-file-new-keywords = crear vacío documento
palette-file-save-keywords = guardar conservar descargar
palette-file-save-as-keywords = copia renombrar duplicar otro
palette-file-print-keywords = impresora papel
palette-file-close-tab-keywords = pestaña archivo ventana
palette-edit-undo-keywords = revertir volver atrás cancelar
palette-edit-redo-keywords = repetir
palette-edit-find-keywords = buscar búsqueda localizar encontrar texto
palette-annotate-highlight-keywords = resaltar marcador marcar color amarillo
palette-annotate-underline-keywords = subrayar línea marcar
palette-annotate-strikeout-keywords = tachar línea
palette-annotate-ink-keywords = dibujar lápiz bolígrafo mano alzada
palette-annotate-note-keywords = comentario comentar adhesiva
palette-annotate-text-box-keywords = escribir texto libre etiqueta
palette-annotate-shape-keywords = rectángulo cuadrado círculo elipse línea flecha
palette-annotate-stamp-keywords = aprobado timbre imagen
palette-forms-text-keywords = formulario campo entrada
palette-forms-checkbox-keywords = marcar tilde formulario campo
palette-forms-radio-group-keywords = opción botón elegir formulario campo
palette-forms-dropdown-keywords = lista seleccionar desplegable formulario campo opciones
palette-document-export-images-keywords = exportar imagen imágenes png jpeg foto convertir
palette-document-export-comments-markdown-keywords = revision notas reporte lista md texto exportar comentarios
palette-document-export-comments-csv-keywords = revision notas reporte lista hoja calculo excel tabla exportar comentarios
palette-document-flatten-annotations-keywords = aplanar incrustar marcas final
palette-document-watermark-keywords = marca agua sello logo fondo
palette-document-compress-keywords = reducir tamaño comprimir achicar optimizar
palette-pages-add-pdfs-keywords = unir combinar fusionar importar insertar
palette-pages-extract-keywords = páginas página extraer separar selección
palette-pages-split-keywords = páginas página separar partir cortar
palette-pages-rotate-all-right-keywords = rotar girar página horario orientación horizontal vertical
palette-pages-rotate-all-left-keywords = rotar girar página antihorario orientación horizontal vertical
palette-sign-certificate-file-keywords = firma firmar digital pfx p12
palette-sign-token-keywords = firma firmar tarjeta inteligente digital
palette-sign-system-certificate-keywords = firma firmar digital instalado
palette-sign-draw-keywords = firma firmar manuscrita rúbrica iniciales

## Document tabs: the strip, closing a tab and the switching refusals

tabs-strip = Documentos abiertos
tabs-close = Cerrar documento
tabs-close-tooltip = Cerrar
# $name (String) - the document's file name.
tabs-close-named = Cerrar { $name }
# $name (String) - the document's file name.
tabs-tab-unsaved = { $name }, cambios sin guardar
# $name (String) - the active document's file name.
tabs-window-title = { $name } — Vitela
# $name (String) - the active document's file name, which has unsaved changes.
tabs-window-title-unsaved = • { $name } — Vitela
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
tabs-document-changed = El documento al que se refería ya no es la pestaña activa. No se cambió nada.
job-document-changed = El documento cambió mientras esto se ejecutaba, así que no se usó su resultado.
tabs-close-held = Vitela sigue abierto: todavía se está trabajando en un documento. Vuelve a cerrar la ventana cuando termine.
tabs-reload-skipped = El documento no se volvió a cargar porque cambió mientras se leía.
tabs-unsaved-detail-reloading = Este documento tiene cambios que no se han guardado. Si vuelves a leerlo del disco, se descartarán.
tabs-path-being-written = Ese archivo todavía se está escribiendo. Vuelve a abrirlo cuando termine de guardarse.

## Ventana de atajos de teclado (F1) y los comandos que recibieron una tecla con ella

# Modifier key names, as printed on keyboards. Every shortcut shown — in a
# tooltip, the command palette and this window — is these in the order
# Ctrl, Alt, Shift, then the key, joined by "+" (e.g. "Ctrl+Mayús+S").
# The shell adds the key to a tooltip through shortcut-tooltip below:
# never type a key into a tooltip message.
shortcut-modifier-ctrl = Ctrl
shortcut-modifier-alt = Alt
shortcut-modifier-shift = Mayús
# The tooltip of a control that has a key. { $label } is the control's own
# tooltip message; { $keys } is its key as printed above, e.g. "Ctrl+Mayús+S".
shortcut-tooltip = { $label } ({ $keys })

shortcuts-group-file = Archivo
shortcuts-group-edit = Edición
shortcuts-group-find = Buscar
shortcuts-group-view = Vista
shortcuts-group-navigate = Navegación
shortcuts-group-window = Ventana
shortcuts-quit = Salir
shortcuts-cut = Cortar
shortcuts-copy = Copiar
shortcuts-paste = Pegar
shortcuts-delete = Eliminar la selección
shortcuts-duplicate = Duplicar la selección
shortcuts-retype = Reescribir el texto seleccionado
shortcuts-escape = Cancelar la herramienta o quitar la selección
shortcuts-zoom-reset = Tamaño real
shortcuts-toggle-pages = Mostrar u ocultar el panel de páginas
shortcuts-toggle-tools = Mostrar u ocultar el panel de herramientas
shortcuts-show-annotations = Mostrar u ocultar las anotaciones
shortcuts-fullscreen = Pantalla completa
shortcuts-page-down = Avanzar una pantalla
shortcuts-page-up = Retroceder una pantalla
shortcuts-first-page = Ir a la primera página
shortcuts-last-page = Ir a la última página
shortcuts-scroll-up = Desplazar hacia arriba
shortcuts-scroll-down = Desplazar hacia abajo
shortcuts-scroll-left = Desplazar a la izquierda
shortcuts-scroll-right = Desplazar a la derecha
shortcuts-next-page = Ir a la página siguiente
shortcuts-previous-page = Ir a la página anterior
shortcuts-pan = Arrastrar la página
# Teclas tal como se leen: la barra espaciadora pulsada mientras se arrastra con el ratón.
shortcuts-pan-keys = Espacio + arrastrar
shortcuts-nudge = Mover la selección 1 pt
# Teclas tal como se leen: cualquier flecha, con un objeto seleccionado en la página.
shortcuts-nudge-keys = Flechas
shortcuts-nudge-far = Mover la selección 10 pt
# Teclas tal como se leen: Mayús pulsada con cualquier flecha.
shortcuts-nudge-far-keys = Mayús + flechas
shortcuts-drag-duplicate = Soltar una copia de la selección donde acaba el arrastre
# Teclas tal como se leen: la tecla Control pulsada mientras se arrastra con el ratón un objeto seleccionado.
shortcuts-drag-duplicate-keys = Ctrl + arrastrar
drag-cancelled = Arrastre cancelado.
nudge-off-page = La selección no puede salir de la página.
shortcuts-next-tab = Documento siguiente
shortcuts-move-page-earlier = Mover la página antes en Organizar
shortcuts-move-page-later = Mover la página después en Organizar
shortcuts-previous-tab = Documento anterior
tabs-no-other-document = No hay ningún otro documento abierto.
palette-file-next-tab-keywords = pestaña cambiar adelante
palette-file-previous-tab-keywords = pestaña cambiar atrás
palette-file-quit-keywords = cerrar ventana terminar
palette-edit-find-next-keywords = buscar resultado adelante
palette-edit-find-previous-keywords = buscar resultado atrás
palette-view-zoom-in-keywords = ampliar aumentar agrandar
palette-view-zoom-out-keywords = disminuir menos lejos
palette-view-actual-size-keywords = zoom 100 restablecer original
palette-view-fit-width-keywords = zoom encajar ventana
palette-view-fit-page-keywords = zoom entera encajar ventana
palette-view-full-screen-keywords = maximizar ventana
palette-view-go-to-page-keywords = saltar ir número navegar
palette-view-pages-panel-keywords = barra lateral navegador izquierda
palette-view-tools-panel-keywords = barra lateral propiedades derecha
palette-view-annotations-keywords = ocultar marcas comentarios resaltados lectura limpia
palette-help-shortcuts-keywords = teclas ayuda
# Menús contextuales (context_menu).
tabs-menu-close = Cerrar
tabs-menu-close-others = Cerrar las demás pestañas
tabs-menu-close-right = Cerrar las pestañas de la derecha
tabs-menu-reveal = Mostrar en el gestor de archivos
tabs-menu-copy-path = Copiar la ruta del archivo
tabs-menu-no-other-tabs = No hay más pestañas abiertas.
tabs-menu-no-tabs-right = No hay pestañas abiertas a la derecha de esta.
tabs-menu-no-file = Este documento aún no se ha guardado en un archivo.
tabs-menu-file-missing = El archivo ya no está en el disco.
tabs-path-copied = Se copió la ruta de { $name }.
tabs-revealed = Se mostró { $name } en el gestor de archivos.
tabs-folder-opened = Se abrió la carpeta que contiene { $name }.
tabs-reveal-failed = No se pudo mostrar { $name }: { $reason }
organize-menu-move-up = Subir
organize-menu-move-down = Bajar
organize-menu-rotate-left = Girar a la izquierda
organize-menu-rotate-right = Girar a la derecha
organize-menu-delete = Eliminar
page-menu-export-images = Exportar como imágenes…
page-menu-organize = Organizar páginas
page-menu-add-note = Añadir nota…
page-menu-edit-text = Editar texto
page-menu-insert-text = Insertar texto
page-menu-insert-image = Insertar imagen…
page-menu-paste-empty = El portapapeles no contiene ninguna imagen que pegar.
page-menu-insert-blank = Insertar página en blanco
page-menu-insert-blank-before = Antes de esta página
page-menu-insert-blank-after = Después de esta página
page-menu-duplicate-page = Duplicar página
page-menu-extract-page = Extraer página…
page-menu-delete-page = Eliminar página
page-menu-delete-last-page = Un documento necesita al menos una página.
page-menu-duplicate-unsaved = Guarda primero: la copia se hace de la página guardada, sin los cambios sin guardar.
page-menu-duplicate-no-source = El documento del que procede esta página ya no está abierto.
page-menu-duplicate-refused = Esta página no se puede copiar: { $reason }
page-menu-duplicate-failed = No se pudo duplicar la página.
page-menu-insert-blank-failed = No se pudo insertar una página en blanco.
page-menu-page-ids-exhausted = Este documento no admite más páginas.
page-menu-inserted-blank-before = Página en blanco insertada antes de la página { $page }.
page-menu-inserted-blank-after = Página en blanco insertada después de la página { $page }.
page-menu-duplicated-page = Página { $page } duplicada.

# Columna de comentarios (especificación del panel de comentarios §3)
editor-comments = Comentarios
comments-column = Comentarios
comments-title = Comentarios ({ $count })
comments-position = Comentario { $index } de { $count }
comments-previous = Comentario anterior
comments-next = Comentario siguiente
comments-search = Buscar comentarios
comments-search-count = { $shown } de { $count }
comments-search-empty = Ningún comentario coincide con la búsqueda.
comments-filter = Filtrar
comments-filter-active = Filtrar ({ $count })
comments-filter-tooltip = Filtrar comentarios por autor, página, color y tipo
comments-filter-active-label = Filtrar comentarios, { $count } activos
comments-filter-clear = Quitar filtros
comments-filter-empty = Ningún comentario coincide con los filtros.
comments-filter-author = Autor
comments-filter-no-author = Sin autor
comments-filter-page = Página
comments-filter-page-number = Página { $page }
comments-page-heading =
    { $count ->
        [one] Página { $page } · 1 comentario
       *[other] Página { $page } · { $count } comentarios
    }
comments-page-heading-label =
    { $count ->
        [one] Página { $page }, 1 comentario. Ir a la página { $page }
       *[other] Página { $page }, { $count } comentarios. Ir a la página { $page }
    }
comments-page-heading-tooltip = Ir a la página { $page }
comments-filter-color = Color
comments-filter-color-swatch = Color { $color }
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
comments-replies =
    { $count ->
        [one] { $count } respuesta
       *[other] { $count } respuestas
    }
comments-resolved = Resuelto
comments-locked = Bloqueado para evitar cambios accidentales
comments-resolve = Resolver
comments-reopen = Reabrir
comments-more = Más acciones
comments-edit = Editar
comments-copy = Copiar texto
comments-lock = Bloquear
comments-unlock = Desbloquear
comments-lock-tooltip = Protege el comentario frente a cambios accidentales. Cualquiera puede desbloquearlo; no es una firma.
comments-delete-thread = Eliminar hilo
comments-reply = Responder
comments-save = Guardar
comments-cancel = Cancelar
comments-read-only = Los comentarios de un PDF añadido no se pueden cambiar.
comments-gone = Este comentario ya no existe.
comments-did-resolve = Comentario resuelto.
comments-did-reopen = Comentario reabierto.
comments-did-reply = Respuesta añadida.
comments-did-edit = Comentario editado.
comments-did-lock = Comentario bloqueado.
comments-did-unlock = Comentario desbloqueado.
comments-did-delete = Hilo de comentarios eliminado.
comments-did-copy = Texto del comentario copiado.
comments-bulk-delete-all = Eliminar todos los comentarios
comments-bulk-delete-shown = Eliminar los comentarios mostrados
comments-bulk-delete = Eliminar
comments-bulk-confirm =
    { $count ->
        [one] ¿Eliminar 1 comentario?
       *[other] ¿Eliminar { $count } comentarios?
    }
comments-bulk-confirm-detail = También se eliminan sus respuestas. Puedes deshacerlo.
comments-bulk-confirm-kept =
    { $count ->
        [one] Se conservará 1 comentario que no se puede eliminar.
       *[other] Se conservarán { $count } comentarios que no se pueden eliminar.
    }
comments-bulk-did-delete =
    { $count ->
        [one] 1 comentario eliminado.
       *[other] { $count } comentarios eliminados.
    }
comments-bulk-none = Ninguno de los comentarios mostrados se puede eliminar.
comments-bulk-kept-locked =
    { $count ->
        [one] 1 comentario bloqueado no se eliminó.
       *[other] { $count } comentarios bloqueados no se eliminaron.
    }
comments-bulk-kept-certified =
    { $count ->
        [one] Se conservó 1 comentario: la certificación del documento no permite cambiarlo.
       *[other] Se conservaron { $count } comentarios: la certificación del documento no permite cambiarlos.
    }
comments-bulk-kept-read-only =
    { $count ->
        [one] Se conservó 1 comentario de un PDF añadido: no se puede cambiar.
       *[other] Se conservaron { $count } comentarios de un PDF añadido: no se pueden cambiar.
    }
comments-export = Exportar resumen
comments-export-markdown = Markdown (.md)…
comments-export-csv = Hoja de cálculo CSV (.csv)…
comments-export-palette-markdown = Exportar resumen de comentarios como Markdown
comments-export-palette-csv = Exportar resumen de comentarios como CSV
comments-flatten = Aplanar anotaciones en una copia…
comments-flatten-palette = Aplanar anotaciones en una copia
comments-export-scope-title = ¿Qué comentarios quieres exportar?
comments-export-scope-detail = La búsqueda y los filtros muestran { $shown } de { $count } comentarios.
comments-export-scope-shown = Mostrados ({ $shown })
comments-export-scope-all = Todos ({ $count })
comments-export-chooser-title = Exportar resumen de comentarios
comments-export-accept = Exportar
comments-export-filter-markdown = Markdown
comments-export-filter-csv = CSV
comments-export-file-name = { $stem }-comentarios
comments-export-cancelled = No se exportó el resumen de comentarios.
comments-export-replace-title = ¿Reemplazar el archivo existente?
comments-export-did =
    { $count ->
        [one] Resumen de 1 comentario guardado en { $file }.
       *[other] Resumen de { $count } comentarios guardado en { $file }.
    }
comments-export-failed = No se pudo escribir { $file }: { $error }
comments-export-none = No hay comentarios que exportar.
comments-export-no-document = Abre un documento para exportar sus comentarios.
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
comments-date-today = Hoy, { $time }
comments-date-yesterday = Ayer
comments-date-day = { $day } { $month }
comments-date-day-year = { $day } { $month } { $year }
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
