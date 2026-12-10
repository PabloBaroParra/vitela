<p align="center"><a href="README.md">English</a> · <strong>Español</strong></p>

<p align="center">
  <picture>
    <source media="(prefers-color-scheme: dark)" srcset="assets/brand/vitela-app-mark-dark.svg">
    <img src="assets/brand/vitela-app-mark.svg" alt="Logotipo de Vitela" width="120">
  </picture>
</p>

<h1 align="center">Vitela</h1>

<p align="center">
  <strong>Un editor de PDF multiplataforma, pensado para funcionar sin conexión y con un núcleo en Rust.</strong><br>
  Lee, anota, firma y reorganiza PDF sin que tus documentos salgan nunca de tu equipo.
</p>

<p align="center">
  <a href="https://github.com/PabloBaroParra/vitela/actions/workflows/core.yml"><img src="https://img.shields.io/github/actions/workflow/status/PabloBaroParra/vitela/core.yml?branch=main&label=core&logo=rust" alt="Estado de la CI del núcleo"></a>
  <a href="https://github.com/PabloBaroParra/vitela/releases"><img src="https://img.shields.io/github/v/release/PabloBaroParra/vitela?include_prereleases&label=release" alt="Última versión"></a>
  <a href="#licencia"><img src="https://img.shields.io/badge/license-MIT%20OR%20Apache--2.0-blue" alt="Licencia: MIT OR Apache-2.0"></a>
  <img src="https://img.shields.io/badge/telemetry-none-brightgreen" alt="Sin telemetría">
  <img src="https://img.shields.io/badge/platforms-Windows%20%C2%B7%20Linux%20%C2%B7%20Android%20%C2%B7%20macOS%20%C2%B7%20iOS-lightgrey" alt="Plataformas">
</p>

<p align="center">
  <a href="https://apps.microsoft.com/detail/9n5cxsh1t5dm"><img src="https://get.microsoft.com/images/en-us%20dark.svg" alt="Descárgalo en Microsoft Store" height="52"></a>
</p>

<p align="center">
  <img src="docs/store/windows/screenshots/es/01-read.png" alt="Vitela en Windows: un PDF abierto con la lista de páginas a la izquierda y las herramientas de anotación a la derecha" width="880">
</p>

<table align="center">
  <tr>
    <td align="center"><img src="docs/store/windows/screenshots/es/02-organize.png" alt="Vitela en Windows: organización de páginas en una cuadrícula de miniaturas" width="280"><br><sub>Organizar páginas</sub></td>
    <td align="center"><img src="docs/store/windows/screenshots/es/03-sign.png" alt="Vitela en Windows: firma de un PDF" width="280"><br><sub>Firmar</sub></td>
    <td align="center"><img src="docs/store/windows/screenshots/es/04-protect.png" alt="Vitela en Windows: protección de un PDF con contraseña" width="280"><br><sub>Proteger con contraseña</sub></td>
  </tr>
</table>

<table align="center">
  <tr>
    <td align="center"><img src="docs/store/play/screenshots/es/02-read.png" alt="Vitela en Android: lectura de un PDF" width="220"><br><sub>Leer en Android</sub></td>
    <td align="center"><img src="docs/store/play/screenshots/es/04-organize.png" alt="Vitela en Android: organización de páginas" width="220"><br><sub>Organizar en Android</sub></td>
    <td align="center"><img src="docs/store/play/screenshots/es/05-sign.png" alt="Vitela en Android: firma de un PDF" width="220"><br><sub>Firmar en Android</sub></td>
  </tr>
</table>

<p align="center">
  <a href="#herramientas-y-funciones">Funciones</a> ·
  <a href="#estado-por-plataforma">Plataformas</a> ·
  <a href="#instalar-en-windows">Instalar</a> ·
  <a href="#compilar">Compilar</a> ·
  <a href="#hoja-de-ruta">Hoja de ruta</a>
</p>

---

*Vitela* es la piel finísima que se preparaba como soporte de escritura, hecha
para durar siglos. Así trata este editor tus documentos: conserva las
anotaciones de otras herramientas, nunca elimina el cifrado sin avisar y
mantiene intactas las firmas existentes cuando editas.

**Estado: versión preliminar, en desarrollo activo.** El motor del núcleo
(renderizado, operaciones con páginas, anotaciones, guardado cifrado, superficie
FFI) está completo y probado; las interfaces de cada plataforma (Linux, macOS,
Windows, Android, iOS) están en desarrollo. Hasta ahora, la única versión
publicada es la de Windows en
[Microsoft Store](https://apps.microsoft.com/detail/9n5cxsh1t5dm).

## Hecho con IA

Vitela se escribe con mucha ayuda de IA. La mayor parte del código, las pruebas
y esta documentación la han producido agentes de programación con IA que
trabajan a partir de la arquitectura, las convenciones y las revisiones de un
mantenedor humano, que es responsable de cada cambio que se integra. Las reglas
que siguen esos agentes están en el propio repositorio: consulta
[CONTRIBUTING.md](CONTRIBUTING.md) para las reglas de arquitectura y el flujo de
trabajo, y [CLAUDE.md](CLAUDE.md) para el resumen breve dirigido a los agentes.

Esto describe *cómo* se construye el proyecto; no es una excusa para lo que
hace. Cada cambio pasa los mismos controles, lo escriba quien lo escriba:
`cargo fmt`, `clippy -D warnings`, la batería completa de pruebas del workspace
y el trabajo de CI que ejecuta las pruebas dentro de un espacio de nombres de
red sin rutas. Ninguna capacidad se marca con `✅` en las tablas de abajo hasta
que sus pruebas pasan. Si algo falla, es un error normal y corriente: abre una
incidencia.

## Principios

- **Sin conexión por defecto y sin telemetría.** Ninguna llamada de red, nunca.
  La CI lo garantiza ejecutando las pruebas dentro de un espacio de nombres de
  red sin rutas.
- **Tus documentos quedan intactos.** Se conservan las anotaciones de otros
  editores, el cifrado se vuelve a aplicar al guardar de forma predeterminada
  (nunca se elimina sin avisar) y, siempre que es posible, se guarda de forma
  incremental, de modo que editar no invalida las firmas digitales existentes.
- **Salida conforme a los estándares.** Las anotaciones se escriben como objetos
  PDF estándar que se muestran correctamente en Acrobat, Vista Previa y otros
  visores que respetan la especificación.
- **Un solo núcleo, interfaces nativas.** Toda la lógica de documentos vive en
  crates de Rust; cada plataforma recibe una interfaz nativa ligera (GTK4,
  SwiftUI, WinUI3, Jetpack Compose) sobre los mismos bindings de UniFFI.

## Arquitectura

```
core/
  pdf-document   Pure document model: pages, annotations, undoable EditLog,
                 non-undoable audit log, security context. No I/O.
  pdf-render     Rendering via pdfium, serialized through a single-threaded
                 actor with priority queueing and cancellation.
  pdf-manip      lopdf-backed document manipulation: merge, split, page ops,
                 decrypt-on-open (RC4-128 / AES-128, user & owner passwords).
  pdf-annotate   Builders for the standard annotation types, including image
                 stamps with alpha (/AP appearance streams with SMask).
  pdf-save       Incremental and full-rewrite writers, encryption
                 preservation, deterministic output hooks for CI, PNG/JPEG
                 export.
  pdf-ffi        The UniFFI boundary: document/bitmap handles, typed errors,
                 bytes-based open/save as the canonical cross-platform
                 contract. The only crate that depends on uniffi.
  pdf-wasm       The wasm-bindgen boundary for the web engine
                 (packages/vitela-core): the same open/render/text rules as
                 pdf-ffi, compiled to wasm32.
apps/            Platform shells (in progress). The Linux GTK4 shell consumes
                 the core crates directly; macOS/Windows/Android/iOS consume
                 generated Swift/C#/Kotlin bindings; the web shell consumes
                 @vitela/core.
packages/        npm packages (workspaces at the root package.json).
  vitela-core    @vitela/core: pdf-wasm + pdfium in a Web Worker behind a
                 typed, framework-agnostic client. Embeddable in any site.
assets/          Product assets packaged into the shells — currently the
                 built-in sample document (see assets/README.md).
```

En resumen: `pdf-document` es el modelo puro del documento (sin E/S);
`pdf-render` renderiza con pdfium; `pdf-manip` une, divide, opera con páginas y
descifra al abrir; `pdf-annotate` construye las anotaciones estándar;
`pdf-save` escribe de forma incremental o completa, conserva el cifrado y
exporta a PNG/JPEG; `pdf-ffi` es la frontera de UniFFI que usan las interfaces
nativas, y `pdf-wasm` la frontera de wasm-bindgen que usa el motor web
(`packages/vitela-core`).

## Herramientas y funciones

En Linux y Windows, mantén pulsado **Ctrl** y gira la rueda del ratón sobre el
documento para acercar (rueda hacia arriba) o alejar (rueda hacia abajo), con
los pasos y límites de zoom de la barra de herramientas. El zoom sigue al
puntero y mantiene bajo el cursor el mismo punto de la página siempre que los
límites de desplazamiento lo permiten. Sin Ctrl, la rueda desplaza con
normalidad; los paneles laterales mantienen su propio desplazamiento.

En Linux y Windows, mantén pulsada la **barra espaciadora** y arrastra con el
botón izquierdo sobre el documento para moverlo en ambas direcciones, o arrastra
con el botón central sin pulsar la barra espaciadora. El puntero muestra una
mano mientras la barra espaciadora está pulsada y cambia al arrastrar (una mano
cerrada en Linux, un cursor de mover en Windows). La barra espaciadora sigue
escribiendo en un campo de texto con el foco, y una pulsación izquierda sin ella
llega a las herramientas de página como antes.

En Linux, pulsa **Ctrl+K** para abrir la paleta de comandos: escribe parte del
nombre de un comando o un sinónimo, en inglés o en el idioma de la interfaz y
con o sin tildes, y pulsa Intro para ejecutarlo. Los comandos que el documento
abierto no permite siguen en la lista, atenuados y con el motivo. Esc cierra la
paleta sin mover la página.

Este es el conjunto completo de herramientas al que apunta Vitela. El motor del
núcleo (`pdf-manip`, `pdf-save`, `pdf-annotate`, `pdf-render`) ya implementa
las operaciones marcadas como **Listo en el núcleo**; llegan a cada interfaz de
plataforma a medida que esta se completa. El resto está en la hoja de ruta.

Leyenda: ✅ **Listo en el núcleo**: motor implementado y probado · 🚧 **En
desarrollo / siguiente**: en construcción · 🔮 **Previsto**: en la hoja de ruta,
sin empezar.

| Herramienta | Qué hace | Crate | Estado |
| ----------- | -------- | ----- | ------ |
| Unir PDF | Combina varios PDF en uno | `pdf-manip` | ✅ Listo en el núcleo |
| Dividir PDF | Divide un PDF en varios archivos | `pdf-manip` | ✅ Listo en el núcleo |
| Organizar páginas | Reordena las páginas arrastrándolas | `pdf-manip` | ✅ Listo en el núcleo |
| Eliminar páginas | Quita las páginas seleccionadas | `pdf-manip` | ✅ Listo en el núcleo |
| Extraer páginas | Saca páginas a un PDF nuevo | `pdf-manip` | ✅ Listo en el núcleo |
| Girar PDF | Gira una página o todas | `pdf-manip` | ✅ Listo en el núcleo |
| Proteger PDF | Cifra con contraseña (la protección nueva es AES-128; RC4-128 se reproduce, nunca se crea) | `pdf-save` | ✅ Listo en el núcleo |
| Desbloquear PDF | Quita una contraseña conocida (descifrado al abrir) | `pdf-manip` | ✅ Listo en el núcleo |
| PDF a imágenes | Exporta páginas como PNG / JPEG | `pdf-save` | ✅ Listo en el núcleo |
| Firmar PDF | Firmas dibujadas + PKCS#7/PAdES (sin conexión, sin TSA/OCSP) | `pdf-sign` | 🚧 En desarrollo / siguiente |
| Crear PDF | Crea un PDF nuevo, incluidos formularios rellenables | `pdf-form` *(previsto)* | 🚧 En desarrollo / siguiente |
| Añadir marca de agua | Estampa una marca de agua de texto o de imagen PNG/JPEG en las páginas elegidas, por encima o por debajo del contenido, como una sola edición que se puede deshacer | `pdf-edit` | ✅ Listo en el núcleo (texto + imagen, encima/debajo) |
| Añadir números de página | Superpone la numeración de páginas | `pdf-annotate` | 🚧 En desarrollo / siguiente |
| Superponer PDF | Estampa un PDF encima de otro | `pdf-annotate` | 🚧 En desarrollo / siguiente |
| Imágenes a PDF | Crea un PDF a partir de archivos de imagen | — | 🔮 Previsto |
| Extraer imágenes | Saca las imágenes incrustadas de un PDF | — | 🔮 Previsto |
| Comprimir PDF | Reduce el tamaño del archivo | `pdf-compress` | ✅ Listo en el núcleo |
| Optimizar para la web | Linealiza para una visualización web rápida | `pdf-save` | 🔮 Previsto |
| Convertir PDF | Convierte desde y hacia otros formatos de documento | — | 🔮 Previsto |
| Comparar PDF | Compara dos PDF lado a lado | — | 🔮 Previsto |
| Editar PDF | Edita el contenido de la página (texto / imágenes) en su sitio, sin redistribuir el texto | `pdf-edit` *(previsto)* | 🚧 En desarrollo / siguiente |
| Censurar PDF | Tapa y elimina contenido sensible | — | 🔮 Previsto |
| OCR de PDF | Permite buscar en PDF escaneados | — | 🔮 Previsto |
| Editar metadatos | Edita el diccionario de información del PDF (título, autor, asunto, palabras clave, fechas) | `pdf-document`/`pdf-save` | ✅ Listo en el núcleo |

Nota: convertir páginas web remotas a PDF queda **excluido a propósito**:
descargar una URL rompería la garantía de funcionar sin conexión y sin red.

### Formularios rellenables

Vitela trata los formularios como una función de creación de primera clase, no
solo como algo que rellenar. Al crear un PDF, puedes colocar **campos
rellenables** (texto, casilla de verificación, lista de opciones y más)
directamente en la página. Esos campos aparecen después en un **panel de
formulario en una barra lateral**: rellena una entrada en el panel y el valor se
escribe al momento en el campo correspondiente del PDF. El mismo panel sirve
para formularios creados con otras herramientas: Vitela lee los campos AcroForm
existentes y te permite rellenarlos igual. La salida es AcroForm estándar, de
modo que el documento rellenado se muestra correctamente en Acrobat, Vista
Previa y otros visores que respetan la especificación.

## Estado por plataforma

Dónde está hoy cada interfaz nativa. El motor del núcleo es compartido; estas
filas reflejan lo que cada interfaz ha conectado y publicado de verdad, no lo
que el motor es capaz de hacer. Linux (GTK4) enlaza directamente los crates del
núcleo; las demás usan los bindings generados con UniFFI.

Leyenda: ✅ hecho y probado · 🚧 en desarrollo · — todavía no.

| Capacidad | Linux (GTK4) | Windows (WinUI 3) | macOS (SwiftUI) | Android (Compose) | iOS (SwiftUI) |
| --------- | :----------: | :---------------: | :-------------: | :---------------: | :-----------: |
| Abrir un PDF | ✅ | ✅ | 🚧 | ✅ | 🚧 |
| Documento de ejemplo integrado | ✅ | ✅ | 🚧 | ✅ | 🚧 |
| Documentos recientes (se pueden quitar) | ✅ | ✅ | 🚧 | ✅ | — |
| PDF protegido con contraseña | ✅ | ✅ | 🚧 | ✅ | 🚧 |
| Vista y desplazamiento de varias páginas | ✅ | ✅ | 🚧 | ✅ | 🚧 |
| Ajuste al ancho | ✅ | ✅ | 🚧 | ✅ | — |
| Buscar texto y navegar | ✅ | ✅ | 🚧 | ✅ | — |
| Imprimir | ✅ | ✅ | 🚧 | ✅ | — |
| Compartir con otro dispositivo | — | ✅ | 🚧 | — | — |
| Anotar | ✅ | ✅ | 🚧 | ✅ | — |
| Editar el contenido de la página | 🚧 | 🚧 | 🚧 | 🚧 | — |
| Editar metadatos | ✅ | ✅ | 🚧 | ✅ | — |
| Organizar y montar páginas | ✅ | ✅ | 🚧 | ✅ | — |
| Extraer páginas a un PDF nuevo | ✅ | ✅ | 🚧 | ✅ | — |
| Dividir en varios PDF | ✅ | ✅ | 🚧 | ✅ | — |
| Guardar | ✅ | ✅ | 🚧 | ✅ | — |
| Proteger con contraseña | ✅ | ✅ | 🚧 | ✅ | — |
| Exportar a imágenes | ✅ | ✅ | 🚧 | ✅ | — |
| Comprimir a un PDF más pequeño | ✅ | ✅ | 🚧 | ✅ | — |
| Añadir una marca de agua de texto | ✅ | ✅ | 🚧 | ✅ | — |
| Añadir una marca de agua de imagen, encima o debajo del contenido | ✅ | ✅ | 🚧 | ✅ | — |
| Firmar | ✅ | ✅ | 🚧 | ✅ | — |
| Dibujar una firma | ✅ | ✅ | 🚧 | ✅ | — |
| Formularios rellenables | ✅ | 🚧 | 🚧 | ✅ | — |
| Paleta de comandos (Ctrl+K) | 🚧 | — | — | — | — |

Las dos interfaces de Apple están en `🚧` y no en `✅` por un motivo concreto.
GitHub Actions aporta pruebas solo de desarrollo: en macOS compila la interfaz,
ejecuta sus pruebas de Swift y verifica el paquete; en iOS (aún marcado como
experimental) compila la interfaz, ejecuta sus pruebas unitarias en un
simulador y falla de forma segura si los binarios generados no declaran el
mínimo de iOS 15. Son pruebas automatizadas reales, pero no equivalen a un
producto validado: todavía no se ha ejecutado ninguna prueba en un Mac o un
iPhone físicos. Cada versión adjunta a su GitHub Release una compilación
universal de Mac sin firmar; la notarización, la Mac App Store y cualquier
distribución para iOS esperan a una cuenta de pago de Apple Developer (consulta
`scripts/package-macos.sh`). Las dos interfaces comparten su capa de modelo
(`apps/apple/Shared`); solo el punto de entrada de la app, la selección de
documentos y las vistas son propios de cada plataforma.

Cada celda `✅` de Android se ha probado de principio a fin en un emulador de
Android (x86_64, páginas de 16 KB) con la compilación de depuración y el mismo
PDFium fijado que incluye el paquete de Play (`scripts/fetch-android-pdfium.sh`),
y los archivos resultantes se han comprobado fuera del dispositivo (anotaciones
guardadas, metadatos, orden y giro de páginas, valores de formularios, cifrado,
DPI de las imágenes comprimidas y firma CMS), además del control de pruebas
unitarias. Ningún teléfono físico ha pasado aún esa revisión. La edición del
contenido de la página sigue en `🚧`, igual que en Linux y Windows, y Android
solo recibe archivos compartidos; no los envía.

Windows ya no se queda sin edición: su primera vertical se cerró en B10
(petición de contraseña, anotaciones con deshacer/rehacer, guardar, imprimir,
atajos de teclado), y también está conectado ya el reescribir un fragmento de
texto directamente en la página (el modo de edición de contenido de la interfaz
de Linux, al que se llega mediante la FFI en lugar de enlazar directamente los
crates). Las herramientas de imagen siguen siendo más completas en Linux;
Windows puede mover y redimensionar imágenes existentes del contenido mediante
un cuadro de diálogo sobre la página visible. Windows exporta páginas como PNG o
JPEG con los mismos rangos de páginas y de DPI que Linux, y extrae del mismo
modo un rango de páginas elegido a un PDF nuevo, usando el mismo recorte de
páginas del núcleo (`pdf_document::prune`) en lugar de una segunda
implementación. Windows puede mover, girar y eliminar páginas desde una
cuadrícula de miniaturas, o documentos completos desde la vista Documentos, y
añade páginas de otros PDF mediante la importación por lotes en dos fases de la
FFI: un solo paso de deshacer para toda la selección, igual que en Linux y
Android. Windows puede rellenar, renombrar y eliminar campos existentes, y
colocar campos de texto, casillas, grupos de opciones y listas desplegables
haciendo clic o arrastrando sobre una página; en Windows se puede cambiar la
familia y el tamaño de fuente, así como el color del texto y la posición X/Y,
el ancho y el alto de un campo existente en puntos PDF, escribiéndolos o
arrastrando el campo y sus tiradores de esquina sobre la página.

> **Mantener esta tabla honesta (para personas y para la IA):** cuando una
> capacidad llega a una interfaz **y sus pruebas pasan**, cambia su celda de `—`
> (o `🚧`) a `✅` en el mismo cambio. Nunca marques una celda con `✅` antes de
> que la función esté construida y probada.
>
> La CI respalda parte de esto: [`scripts/check_readme_tables.py`](scripts/check_readme_tables.py)
> (que se ejecuta en el workflow `docs`) hace fallar la compilación si la tabla
> *Tools & features* del README en inglés nombra un crate que no existe en
> `core/`, o si alguna de las dos tablas usa un símbolo de estado que no está en
> su leyenda. No puede verificar que una celda `✅` tenga de verdad pruebas que
> pasan: eso sigue siendo cosa tuya. Esta traducción no la comprueba la CI;
> mantenla al día con [README.md](README.md).

## Instalar en Debian / Ubuntu (beta)

> **Aún no está publicado.** El repositorio APT y las GitHub Releases se
> activarán con la primera versión etiquetada; hasta entonces, los comandos de
> abajo fallarán.

La compilación de Linux se publica en un repositorio APT firmado (x86_64). Es
una beta: puede tener asperezas. Una sola línea añade el repositorio y lo
instala:

```sh
curl -fsSL https://pablobaroparra.github.io/vitela/install.sh | sh
```

El script ([`scripts/install.sh`](scripts/install.sh)) hace exactamente lo mismo
que los pasos manuales de abajo, así que puedes leerlo antes o ejecutarlos a
mano:

```sh
sudo install -d -m 0755 /etc/apt/keyrings
curl -fsSL https://pablobaroparra.github.io/vitela/vitela-archive-keyring.gpg \
  | sudo tee /etc/apt/keyrings/vitela-archive-keyring.gpg >/dev/null
curl -fsSL https://pablobaroparra.github.io/vitela/vitela.sources \
  | sudo tee /etc/apt/sources.list.d/vitela.sources >/dev/null
sudo apt-get update
sudo apt-get install vitela
```

A partir de ahí, `apt upgrade` sigue las nuevas versiones. Cada versión adjunta
también el `.deb` y un `.AppImage` a su
[GitHub Release](https://github.com/PabloBaroParra/vitela/releases).

## Instalar en Windows

Vitela está en
[Microsoft Store](https://apps.microsoft.com/detail/9n5cxsh1t5dm). La Store la
instala y la mantiene actualizada.

### Publicar versiones (mantenedores)

Todas las plataformas publican la misma versión, y la etiqueta de la versión es
su única fuente de verdad. Para publicar, ejecuta un solo comando desde
cualquier copia del repositorio:

```sh
scripts/release.sh 0.2.0-beta.1
```

El script:

- etiqueta el `origin/main` actual, nunca tu copia local;
- rechaza una versión que no sea más nueva que la última publicada;
- pregunta antes de hacer push.

Las versiones son `MAJOR.MINOR.PATCH`, seguidas opcionalmente de `-alpha.N`,
`-beta.N` o `-rc.N`. [`scripts/release-version.sh`](scripts/release-version.sh)
las traduce al formato propio de cada plataforma.

La etiqueta enviada pone en marcha
[`.github/workflows/release.yml`](.github/workflows/release.yml), el único
workflow que dispara una etiqueta. Ejecuta la batería de pruebas de **todas**
las plataformas sobre el commit etiquetado, las mismas que controlan las pull
requests. Solo si todas pasan publica en el repositorio APT, la GitHub Release,
Microsoft Store y Google Play. Nada se publica saltándose ese control, porque
los workflows de publicación no tienen disparador propio.

Para ensayar una publicación, ejecuta `release.yml` a mano (*Run workflow*).
Pasa todo el control en cualquier rama y no publica nada.

La configuración inicial de cada destino está en la cabecera de su workflow:
[`linux-release.yml`](.github/workflows/linux-release.yml),
[`windows-store.yml`](.github/workflows/windows-store.yml) y
[`android-release.yml`](.github/workflows/android-release.yml).

## Compilar

Requiere Rust estable (edición 2021).

```sh
cargo build --workspace
```

### Ejecutar las pruebas

Las pruebas de `pdf-render` necesitan la biblioteca dinámica precompilada de
pdfium, que no está en el repositorio. Llena la caché local una vez (un `curl` +
`tar`, unos 5 MB) siguiendo
[core/pdf-render/vendor/pdfium/README.md](core/pdf-render/vendor/pdfium/README.md)
y después:

```sh
cargo test --workspace
```

Todo lo demás, incluidos los PDF cifrados de prueba, se genera o está en el
repositorio y funciona en una copia recién clonada.

### El documento de ejemplo integrado

Cada interfaz incluye `assets/sample/vitela-sample.pdf` y lo ofrece tras un
botón **Abrir ejemplo**, para que una instalación nueva tenga algo que mostrar
sin que el usuario aporte antes un PDF. Todas las interfaces incluyen el mismo
archivo; para regenerarlo (de forma reproducible byte a byte):

```sh
cargo run -p gen-sample
```

Consulta [assets/README.md](assets/README.md) para ver cómo lo empaqueta y lo
lee cada interfaz.

### Generar los bindings de la FFI

```sh
cargo run -p pdf-ffi --features bindgen --bin uniffi-bindgen -- \
    generate --library target/debug/libpdf_ffi.so \
    --language swift --out-dir target/bindings/swift
```

(Cambia la extensión de la biblioteca según la plataforma: `.dll` / `.dylib` /
`.so`. Los bindings de C# usan la herramienta externa `uniffi-bindgen-cs`;
consulta [spikes/uniffi-cs/README.md](spikes/uniffi-cs/README.md) para fijar la
versión exacta, que es importante).

## Hoja de ruta

El renderizado, las operaciones con páginas, las anotaciones, el guardado
cifrado y la superficie FFI están terminados. En desarrollo o próximamente: las
cinco interfaces de plataforma, las firmas dibujadas, la firma criptográfica
PKCS#7/PAdES (sin conexión, sin TSA/OCSP), los formularios AcroForm rellenables
(crear, dar estilo y rellenar campos de formulario estándar, incluidos los
formularios creados con otras herramientas) y la edición del contenido de la
página en su sitio: sustituir el texto de un fragmento existente (misma fuente,
tamaño y posición, sin redistribuir párrafos), además de mover, redimensionar,
sustituir e insertar imágenes como contenido real de la página. Más adelante,
después del MVP: OCR y censura de contenido. Consulta
[Herramientas y funciones](#herramientas-y-funciones) para ver el estado
completo de cada herramienta. Convertir páginas web remotas a PDF sigue fuera
del alcance: rompería la garantía de funcionar sin conexión y sin red.

## Licencia

Con licencia, a tu elección, de

- Apache License, Version 2.0 ([LICENSE-APACHE](LICENSE-APACHE))
- MIT license ([LICENSE-MIT](LICENSE-MIT))

Salvo que indiques expresamente lo contrario, cualquier contribución que envíes
intencionadamente para su inclusión en este trabajo, según la definición de la
licencia Apache-2.0, tendrá la doble licencia indicada arriba, sin términos ni
condiciones adicionales.

pdfium se usa como binario precompilado de
[bblanchon/pdfium-binaries](https://github.com/bblanchon/pdfium-binaries)
bajo su propia licencia derivada de BSD/Apache. iOS es la única excepción: usa
la misma revisión del código fuente recompilada con `ios_deployment_target`
fijado, porque las compilaciones de iOS de origen heredan el valor
predeterminado del SDK y obligarían a subir el mínimo de iOS de Vitela a 26.
Consulta [apps/ios/README.md](apps/ios/README.md).
