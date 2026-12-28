# Vitela web shell (`apps/web`)

Batch 26. No server: the PDF engine is WASM running in a Web Worker, the UI
is TypeScript + React (Vite). The user's PDF never leaves the browser.

## Layout

```
src/
  main.tsx          boot only: starts the engine (createEngine), loads the
                    editor's stylesheet, renders App
  app/              shell layout and the app's own styles (page frame,
                    landing, tools)
  features/
    tools/          tool registry, routes, home and tool pages
    imagesToPdf/    the Images to PDF page: images, order, options, Create PDF
    recent/         the home page's Recent list (IndexedDB, Chromium)
    recovery/       crash recovery: autosave copies and the Recover section
  ui/               landing pieces (header, hero, footer, tool cards)
  test/             shared test fakes (Vitest only)
e2e/                Playwright flows (production build); pdf.ts builds test PDFs
  host/             embed host fixture page (own Vite build, port 4174)
```

## The editor

The editor UI lives in the [`@vitela/viewer`](../../packages/vitela-viewer)
package (npm workspace, B26 T-244): `DocumentWorkspace` and everything under
its `src/features/` (`document`, `viewer`, `render`, `search`, `text`,
`annotations`, `organize`, `save`), `src/platform/`, the `ui/` pieces the
editor uses, `useEngineStatus`, and the stylesheet (`@vitela/viewer/style.css`:
tokens, base, viewer, organize, dialogs). The feature paths named below are
in that package. Like `@vitela/core`, the app consumes its built `dist/`, so
every script below builds both packages first (`npm run build:packages`).

The stylesheet is scoped to the editor's root class, `.vitela` (B26 T-245):
tokens, colour scheme and font live on `.vitela`, element resets sit under
`:where(.vitela)`, and the editor fills its container instead of the viewport.
The app puts `class="vitela"` on `<html>` (`index.html`), so the whole page —
site header and landing included — reads the same tokens as before.
`e2e/embed.spec.ts` checks the scope on a host page with aggressive styles of
its own (`e2e/host/`, built and served on port 4174 by Playwright's second web
server, never part of `dist/`).

## The engine

The engine lives in the
[`@vitela/core`](../../packages/vitela-core) package (npm workspace): the
typed worker client, the Web Worker, and the WASM build. The app imports only
its public entry (`@vitela/core`), and consumes its built `dist/` exactly as
an npm dependent would, so every script below builds the package first
(`npm run build:core`).

The worker loads two WASM modules:

- **pdfium**: bblanchon `pdfium-binaries` `chromium/7763`, `pdfium-wasm.tgz`,
  downloaded and sha256-checked by `core/pdf-wasm/scripts/fetch-pdfium.sh`
  (which the package's `scripts/build-wasm.sh` calls).
- **[`core/pdf-wasm`](../../core/pdf-wasm)**: the Rust core's wasm-bindgen
  boundary (B26 T-219) — open from bytes (no password, one, or both), page
  count and dimensions, render to RGBA at a DPI, text runs, page characters,
  search, and the placement of text rects on the page as drawn
  (`placeRects` / `pointToPdf`). Built from the root workspace with its
  `wasm-release` profile, then shrunk by Binaryen's `wasm-opt -Oz` (T-278;
  `wasm-opt` is a pinned, sha256-checked release that
  `packages/vitela-core/scripts/fetch-binaryen.sh` downloads, so nothing to
  install). The integrity digests are taken after that pass.
  The package's `src/worker/engine.ts` is the only file that imports it.

Two pdfium-render workarounds live in the package's `src/worker/pdfium.ts`,
and both are covered by tests:

- the `Module._PDFium_Init = Module._FPDF_InitLibrary` alias
- exposing the glue's `wasmExports`, where pdfium-render finds the function
  table when the glue is not loaded as a global script

`pdfium.real.test.ts` (in the package) runs both against the real pinned
pdfium.

## Build and test

Needs Node ≥ 22.12, `rustup target add wasm32-unknown-unknown`, and
`cargo install wasm-bindgen-cli --version 0.2.130 --locked`. Dependencies
install at the repository root (one lockfile for the web workspaces); the
other commands run in `apps/web`.

```bash
npm ci                # at the repository root
```

```bash
npm run build:wasm    # core/pdf-wasm (+ wasm-opt) and pinned pdfium into packages/vitela-core/src/generated/
```

```bash
npm test              # builds both packages, then the app's Vitest
npm test -w @vitela/core   # the engine's own Vitest (includes the real-pdfium test)
npm test -w @vitela/viewer # the editor's own Vitest
```

```bash
npm run build         # builds both packages, type-checks, production build into dist/
```

```bash
npx playwright install chromium firefox webkit
```

```bash
npm run e2e           # Playwright on the production build: Chromium, Firefox, WebKit
```

`npm run dev` serves the app with hot reload, and runs `@vitela/core`'s
watch build (`scripts/dev.mjs`) alongside Vite, so edits inside
`packages/vitela-core/src` reach the running app without a restart. After
`npm run build:wasm`, the watcher re-copies the new WASM into the package's
`dist/` too.

## The viewer

- **Open:** the "Open PDF" picker, or drop a file anywhere on the window. A new
  document replaces the open one only once it opened; a failed or cancelled
  open leaves the current one in place.
- **Passwords:** the worker forwards the core's error `name`. `PasswordRequired`
  and `WrongPassword` bring up a modal `<dialog>` (focus stays inside it,
  Escape cancels); any other failure is shown as "Could not open …".
- **Scrolling:** every page is laid out from the core's `pageDimensions`
  (already turned by `/Rotate`), and only the pages within one viewport of the
  visible area are mounted and rendered. Far-away pages hold no canvas.
- **Status bar:** the page in view, its size as drawn in whole millimetres
  (`pageSize.ts`), and the zoom. While the annotations are hidden it says so
  too; in a window 600 px wide or less, in the page size's place.
- **Zoom:** 25%–400%. 100% is physical size (96 CSS px per inch). +/- step
  through presets, and Ctrl/⌘+wheel zooms around the pointer (a plain wheel
  scrolls). The zoom shown is a menu button (`ZoomMenu.tsx`, as on Linux): Fit
  width, Fit page and seven fixed zooms, the one in use checked. Pages re-render at
  `round(96 × zoom × devicePixelRatio)` dpi, capped at 12 Mpx per page, 150 ms
  after the zoom stops changing; until then the previous bitmap is scaled.
- **Fits** (`fitZoom`, `useKeepFit`): the document has one zoom, so Fit width
  goes by its widest page and Fit page also by its tallest (Linux fits each page
  by itself): any page then fits. Fit page brings the page in view to the middle.
  As on Linux a fit stays on: resizing the window or a panel, or a page changing
  size, fits again about the middle of the view, until another zoom is chosen. What
  it keeps there is a place on a page, never a scroll offset, which means nothing
  at another zoom or size. A
  document that opens at its width (a page wider than the window) has not chosen
  a fit, and keeps its zoom. Opening Organize loses both the zoom and the fit:
  the pages come back at the zoom the document opened at.
- **Zoom keys** (`zoomKeys.ts`, `useZoomKeys.ts`): Ctrl++ (or Ctrl+=), Ctrl+- and
  Ctrl+0 (100%), as on Linux; ⌘ on a Mac. They are the browser's zoom keys too,
  and people who need bigger text use them on the whole page. The editor takes
  them because someone reading a page who presses them wants the page bigger,
  and the browser's zoom would grow the toolbars and leave the pages less
  room; but only with the focus really in the editor (here too, where undo works
  from anywhere on the page), never in a text field, and never behind a dialog.
  The way out: with the focus on the mode bar, in the find box or in the page
  field the same keys zoom the browser, and its own menu does always. Until
  something in the editor is pressed or focused they are the browser's as well.
  Linux's Ctrl+1, Ctrl+2 (the fits) and Ctrl+L (the page field) are not taken:
  in a browser they change tabs and go to the address bar.
- **Page field** (`PageField.tsx`, Linux's `page_field.rs`): the number of the page in
  view can be typed over. Enter goes to the page and gives the pages the focus;
  Escape puts the number back and does the same; leaving the field any other way
  puts it back. What is no page of the document goes nowhere: the number is put
  back, selected, and an alert over the pages says which numbers there are. The
  number follows the scroll except while the field has the focus. A page taller
  than the view is shown from its top, one that fits is shown whole, and one
  wider than the view at the same place across it (the thumbnails too). It is then
  the current page until the pages scroll (`useCurrentPage.ts`): a short one, or
  the last, may not reach the middle, which is what decides otherwise. The field
  asks a phone for the whole keyboard: an iPhone's number pad has no Enter.

E2E (`e2e/zoom-page.spec.ts`; the fits beside classic scrollbars, in Chromium
only, in `e2e/zoom-scrollbars.spec.ts`): each zoom by the page's box, a fit kept through a
resize and a closed panel and 100% left alone, the keys about the middle of the
view and left to the browser in a field, outside the editor and in a host page,
the field over 60 pages (good, past the end, not a number, scrolled while typed,
Escape), pages of other sizes and a turned one, and the menu and the field by
touch at 360 px and in one row at 1280 px, in both languages.

## Search and text selection

- **Text permission:** `open` reports `textExtractionAllowed` (the core's
  rule: PDF permission bit 5, or the owner password). When it is `false` the
  search box and Copy are disabled, pages take no text input, and a note
  says why. Every text read also goes through the core's gate: an engine
  refusal named `TextExtractionDenied` turns the same features off.
- **Geometry:** the worker hands back rects on the page *as drawn* — top-left
  origin, `/Rotate` applied — through the core's own `place_rect` /
  `point_to_pdf` (exported by `core/pdf-wasm` as `placeRects` /
  `pointToPdf`). The UI only multiplies by `CSS_PX_PER_PT × zoom`. Highlights
  and the selection live in each page's `TextLayer`, inside its `PageSlot`.
- **Search:** the core's search, where a space also
  matches a line break; nothing is matched
  in TypeScript. Case is ignored until "Match case" (the "Aa" inside the
  field, where it takes no room from the bar) is on; accents count either way:
  "nino" is not "niño". Changing it searches again and goes on from the match
  closest to the current one (`nearest`), not from the first as Linux does.
  Enter searches (Enter again or ↓ moves on, Shift+Enter or ↑
  goes back, wrapping). Each match is one rect per line (`SearchMatch.lines`).
  Moving to a match scrolls it into view from the layout, so a page that is
  not mounted yet works the same. Emptying the field takes the matches away.
- **Search keys** (`useFindKeys`, the Linux shell's): Ctrl+F (⌘F on a Mac)
  goes to the field and selects what is in it, F3 and Shift+F3 go to the next
  and the previous match, and Escape in the field goes back to the pages with
  the text and the matches still there (a search still running is given up).
  With one short line (up to 100 characters) selected in the document, Ctrl+F
  puts it in the field, to be searched at Enter. They are the browser's find
  keys too, and its find cannot see the pages, which are pictures. So they are
  taken only with the focus really in the editor (after a press, a drop or a
  focus in it), also from a text field or an open text editor, which keeps
  what was typed; elsewhere, behind a dialog and where the PDF withholds its
  text they stay the browser's. Ctrl+F in the field itself is the browser's as
  well: pressed twice, it opens the browser's own find, for the app's other
  text. In Organize, which has no search field, it is always the browser's.
  E2E: `e2e/find.spec.ts`.
- **Selection:** drag on a page (or double-click a word). The selection stays
  on the page the press landed on. The worker keeps the characters of the
  four most recently used pages; one request is in flight at a time and the
  moves made meanwhile collapse into the latest.
- **Copy:** Copy or Ctrl/⌘+C writes the core's text for the selection
  (`textIn`) with `navigator.clipboard.writeText`. Ctrl/⌘+C in a field, or
  over text the browser itself selected, is left to the browser.
- **By the selection:** once a selection is finished (the drag released and its
  last answer in, or a word double-clicked: `settled`), `SelectionToolbar`
  floats by it with Copy, Highlight, Underline and Strikeout — the same copy
  and markup as the buttons elsewhere — in every mode. A PDF that forbids
  annotations leaves only Copy. `placeToolbar` (pure) puts it above the first
  line, else below the last, else beside the selection, always inside what
  shows of the pages; it scrolls with them and keeps its size at any zoom. It
  stays after a copy and goes with the selection, with something armed, in
  Edit content, or while the selection is scrolled out of view. The first
  Escape puts it away and keeps the selection; the next one drops that.
  A touch the browser takes for a scroll (`pointercancel`) selects nothing,
  and a page scrolled away under a drag ends the drag.
- **Right-click menu:** a right click on the selected lines (Ctrl+click on a
  Mac, a long press on a touch screen), or the Menu key / Shift+F10 with the
  focus on the pages and the selection in view, opens `SelectionMenu`: Copy,
  Highlight, Underline and Strikeout, the toolbar's actions again, and, only
  here, Find in document (searches for the selected words at once, from the
  first match). It opens also after Escape put the toolbar away. Anywhere else
  the page's own menu may open (**Page menu**, below). As on Linux the markup is listed but off when the PDF forbids
  annotations (the reason is read out); it is off too while an edit runs. The
  toolbar hides while the menu is open. Escape closes only the menu; so do
  Tab, a press outside, a scroll, a zoom, a resize, leaving the window and the
  selection going, and the focus goes back to the pages, before the action
  runs (but not on leaving the window from inside a frame: that would take it
  from the page around it). `ui/ContextMenu` is a popover (the browser's top
  layer), so nothing a host page does to an ancestor clips or moves it; a
  browser without popovers gets a fixed box, moved to where it was asked for
  if an ancestor displaces it. `placeMenu` (pure) keeps it inside the
  viewport; its list, `ui/MenuList`, is `MenuButton`'s.
  A finger on the selected lines starts no new selection until it travels or
  taps, so the long press finds the selection still there. Safari on iPhone
  and iPad sends no `contextmenu` for a long press: no menu is expected there,
  only the floating toolbar.
- **Page menu** (`features/pageMenu/`): a right click on the bare page,
  in any mode, or the Menu key / Shift+F10 with the focus on the pages (for the
  page in view), opens Linux's page section in its
  order: Insert blank page before / after (a submenu there), Duplicate page,
  Extract page…, Rotate page left / right, Delete page; then Organize pages.
  On a Mac Ctrl+click opens it too, but not in Edit content, nor with a drawing
  tool, a form field or a certificate waiting to be placed: there it is a press.
  Linux's other entries (Copy, Paste, Insert text or image, Add note, Export)
  have their own places here.
  - **What keeps its right click:** the selected text (its own menu), and,
    left to the browser, an annotation of this session, a form field, an item
    in Edit content (and any page still being read there), whatever floats over
    the page, and a page's surroundings. An armed tool stays armed. Only the
    right button opens it: a finger selects text and grabs annotations, so on
    a touch screen these steps are Organize's.
  - **Steps** (`usePageSteps`): Organize's own edits, one undo step each, in
    the viewer's queue (`useAnnotationEdits.run`), so a save or an undo waits
    for them, and what is typed goes in first. The page is kept by its id: the
    step looks up where it is when its turn comes, and says so when it is gone.
    Why something typed just before it was refused stays on show after it.
    Asked for just before a trip to Organize, it still goes in, and so does one
    of Organize's on the way back. Meanwhile the screen shown may still have
    the pages as they were: `OutlivingSteps` holds every step that can move
    pages (these, Organize's, undo and redo) and the document as the last one
    left it, and what is asked for next, an Organize edit (`followPages`), an
    Extract or a certificate's click, is for the pages it was asked for,
    wherever they are by then, or is refused with the reason; and an undo
    pressed for a step that is then refused takes nothing back, on either
    screen. A redo pressed on one screen for an undo still running on the other
    has that step to redo. A picture pasted behind a cut still being read goes
    in before the step. The blank page
    is Organize's A4, standing as the page does (Linux copies its size).
  - **Greyed with the reason** (read out, and the entry's tooltip): every step
    where the PDF forbids changing its pages, and Delete on the only page. What
    only the core knows (a signature on a page to copy, an encryption that a
    rewrite cannot keep, a protected PDF's unsaved edits) is said over the
    pages when tried, as in Organize. Unsaved edits otherwise go with the copy,
    where Linux asks to save first; what a copy lacks is said until the next
    step. A signed PDF asks at Save, but for a turn, which leaves the signed
    bytes as they were.
  - **View:** the scroll stays, as on Linux, so a blank page put before takes
    the page's place and a copy is below. If the turned page, or the one that
    takes a deleted one's place, is left out of view, it is brought into it.
  - E2E: `e2e/page-menu.spec.ts`.

## Annotations

`features/annotations/`, in the viewer.

- **Layer:** each `PageSlot` mounts an `AnnotationLayer` between the bitmap
  and the text layer: one SVG whose `viewBox` is the page's drawn size in
  points, so the engine's snapshot (`EditedDocument.annotations`, boxes and
  points on the page as drawn) goes in as it is and the zoom is only the SVG's
  CSS size. It draws every kind the snapshot carries: markup (highlight at
  45 % with `multiply`, underline/strikeout as a 1.5 pt rule), shape and ink
  (each with its own width, opacity and dash, see **Stroke**), a note icon (its text as the tooltip), free text from the core's
  layout (in the box's own font and colour, its frame turned with the page) and a dashed
  placeholder box for a stamp (the engine hands no image back). The session's
  annotations are not in pdfium's bitmap until a save writes them; the file's
  own annotations are, so a freshly opened document has an empty layer.
- **Turned pages:** an underline follows the PDF rect's bottom edge, which a
  quarter turn clockwise takes to the drawn left (`markupRule`); the saved file
  draws it there too. Pure geometry in `geometry.ts`, with tests.
- **Markup:** Highlight, Underline and Strikeout in the text toolbar act on
  the selection. The core's markup has one box (no `/QuadPoints`), so each
  line of the selection is its own `addMarkup` and its own undo step
  (`markupEdits`), sent in order. The buttons are off while any edit, undo
  or redo runs, and a markup whose page was moved under it (another `PageId`
  or turn at its position) marks nothing. The selection is dropped only once
  every line landed, and only if it is still the one that was marked.
  Colour: the native shells' default (255, 220, 0).
- **Undo / Redo** in the viewer's toolbar, and Ctrl/⌘+Z, Ctrl/⌘+Shift+Z and
  (not on a Mac, where ⌘+Y is History) Ctrl+Y anywhere on the page except in
  a text field (a dropdown is none: it has no undo of its own) or behind a
  modal dialog (`useUndoKeys`; Organize reads the
  same keys through the shared `document/historyKeys.ts`). They
  go through the engine (`undo`/`redo`), which refreshes the preview only for
  a page step, and take back any step — also a page edit made in Organize.
  Steps run in the order asked for: an undo waits for a markup still landing.
  Undos and redos pressed in a burst end as they would pressed slowly
  (`undoQueue`), but for an undo pressed for a change the core then refuses:
  it takes nothing back, and the reason stays on screen.
  Every answer goes to `useDocument.revise` (which keeps `annotations`) and
  marks the document dirty.
- **Positions follow pages:** each slot renders by its page's `PageId` + turn
  (`usePageRender`'s `pageKey`), so an undo that puts another page at a
  position repaints it (without the old bitmap) and drops the selection and
  search matches.
- **Permission:** `annotationEditingAllowed` (the core's rule: bit 6, or the
  owner password) is known at open; without it the markup buttons are
  `aria-disabled` and described by a note saying why. The core refuses anyway
  (`EditNotPermitted`), and that refusal turns them off too.
- **Drawing tools** (`Draw` toolbar): Select (the default: the text layer has
  the pointer) / Ink / Shape / Note / Free text, `aria-pressed`, plus a colour
  for ink and shapes (a five-swatch palette starting at the core's default
  yellow, and any other: see **Colours**; a note has no colour in the core, a text box one of its own: see
  **Text of a box**). An armed tool
  mounts a `DrawingLayer` on top of every page slot that takes the pointer
  (pointer events, captured for the gesture; the text layer gets no input and
  the selection is dropped) and previews the stroke or box in page points; a
  cancelled pointer or a lost capture drops the gesture.
  Escape anywhere — not in a text field or behind a dialog — goes back to
  Select; a tool otherwise stays armed (several strokes make a drawing).
  Geometry is pure (`drawing.ts`, with tests): the pointer divided by the zoom
  is already a point on the page as drawn, and the core turns it into PDF
  space whatever the `/Rotate`. Ink is one `addInk` per stroke (points closer
  than 0.5 pt dropped, kept on the page); a shape is the traced box, or a
  144 × 36 pt box for a click; a note is a 24 pt box at the click; a text box
  is the traced box (at least the core's minimum, one letter by one line: 16 ×
  17.8 pt at 12 pt, less under it) or 200 × 50 pt
  for a click — the native shells' sizes, with an 8 pt drag threshold. Both
  text-box sizes grow with text over 12 pt (the traced one's minimum also shrinks
  under it), and are the box's own text frame, so on a `/Rotate 90`/`270` page
  the drawn box has them sideways (`drawnSize`). Note and Free text open a
  modal dialog (`TextDialog`, its text area focused; Ctrl/⌘+Enter adds;
  Cancel and Escape wait while Add is in flight, since the edit is already
  queued, and a dialog the browser closes on its own — Chromium's second
  Escape in a row — opens again while its draft is shown); the text box's dialog previews the core's layout
  (`freeTextLayout`, asked when typing pauses, in the box's own frame) and
  shows at once a character its font cannot show. Every drawn annotation is
  one undo step through `useAnnotationEdits.add`: refused while a step runs
  (a stroke or shape refused that way says so in the viewer's notice, via
  `notify`), and checked against the page the gesture began on (`pageKey`). An
  `EncodingGap` from the core keeps the dialog open with its message, and so
  does a text box that cannot hold its text (see Text of a box); any
  other failure closes it and shows in the viewer. The tools are
  `aria-disabled` (Select excepted) while a step runs and, with a note saying
  why, when the document forbids annotations.
- **Stroke** (`StrokeControls`, `stroke.ts`): width, opacity and line style of
  ink and shapes, three dropdowns with Linux's presets (1, 2, 3, 4, 6, 8 and
  12 pt; 10, 25, 50, 75, 90 and 100 %; solid, dashed, dotted) and its default
  (1 pt, opaque, solid). They are in the `Draw` toolbar while Ink or Shape is
  armed — each keeps its own while the viewer is open — and in the selected
  annotation's toolbar, where each choice is one undo step
  (`restrokeAnnotation`; a dropdown, unlike a slider, asks once per choice). A
  choice shows at once and gives way to what the annotation has when its
  change ends, so a refused one goes back (`usePending`, shared with the
  forms). A value that is no preset is listed too, so an annotation always
  shows its own. The layer and the live preview draw the line as pdfium
  paints the saved one: square ends, mitred corners cut a width past the
  points of ink (`inkExtent`), dashes that grow with the width, and a shape's
  line wholly inside its box (`strokedBox`). Known limits: where a
  rectangle's dashes start may differ, and so may the ends of a line thicker
  than its box.
- **Text of a box** (`TextBoxControls`, `useTextSize`, `textBoxStyle.ts`): the
  font (Helvetica, Times Roman or Courier), the size (4 to 400 pt, two
  decimals, a comma or a dot) and the colour of a text box, as Linux's
  Appearance card has them. In the `Draw` toolbar while Free text is armed,
  where Linux has none: the next box takes them, and the one after, while the
  viewer is open; the colour is the text's own (black at first), not that of ink
  and shapes. And in the selected box's toolbar, where each is one undo step
  (`restyleFreeText`). The size field is Edit content's (`PointsField`): it goes
  in with Enter, as it is left, with Save, and with the press that places the
  box; one still being typed as another box is selected goes to its own. What is
  no size puts the field back and says so. Typed and not entered before a drag of
  the same box, it goes in with the press as its own step, and the drag still ends
  where it was shown (a size refused is still explained once the drag lands); a dialog of the box (Resize…) asked for meanwhile opens once
  it has landed, with the box as it is then. A box whose text no longer fits grows
  down in the same step (the core's `restyle_free_text`; one whose text already
  ran past it, only if it would run further); with no room left on the page, or
  one letter wider than the box, nothing changes and the notice says which. A new box is held to
  the same: text no box from its top to the page's edge would hold is refused, its
  dialog kept, and the preview says so first; text that only runs past the box is
  added cut off, with the preview's warning. The preview, the page and the file
  have the core's own lines; the letters are the system's face for that font. What a change leaves is said
  in the viewer's live region. A text box the file carries is its own, as on
  Linux: it is not selected, so not changed. E2E: `e2e/text-box-style.spec.ts`.
- **Show annotations** (`visibilityStore.ts`; Linux's zoom-menu check item): a
  toggle (`aria-pressed`) in the Annotate panel, after **Comments** (the bar
  above the pages has no room for it in Spanish at 1280 px), takes every
  annotation off the pages to read without them. It reaches both layers: the
  `AnnotationLayer` is handed none, and the pages in view are rendered again
  with `renderPage`'s `hideAnnotations`, which leaves out what the file
  carries; form fields are form data and stay. The setting is one of
  `usePageRender`'s inputs, so a render in flight under the other setting is
  dropped, and the old bitmap stays up until the new one lands. View only: no
  edit, no history step, no unsaved mark. While hidden, the status bar says
  "Annotations hidden" in every mode, with a **Show** button that brings them
  back and leaves the focus on the pages (`AnnotationsHiddenNotice`). At
  600 px or less the notice takes the page size's place, and at 400 px or less
  the zoom's too; to a finger the button's target reaches 40 px, over the foot of the
  pages, so the bar is no taller. Nothing on the page can be selected or focused as an
  annotation (a press selects text), and hiding lets go of the selected
  annotation, the armed tool or signature and a comment's ring. What makes an
  annotation or leads to one shows them again: arming a drawing tool, a stamp
  or a signature, marking up the selection, an image dropped on a page or
  pasted (once it is in), Previous / Next and going to a comment. Undo and redo do not, as
  on Linux. Save, the recovery copy, Print, Export images and the thumbnails
  (the page rail's and Organize's) never read it: they keep every annotation
  they had. It is the session's (`EditorSession`: all document tabs share it,
  as a Linux window's do), outlives a trip to Organize and the next document,
  and is not remembered between visits. No key: Linux's Ctrl+Shift+H is
  Firefox's Library, and ⌘+Shift+H is Home in Chrome and Safari.
  `e2e/hide-annotations.spec.ts`: a file's highlight and a session's shape
  hidden and shown (the bitmap's pixels and the layer) with a form field
  unchanged, saved while hidden with both, a tool showing them again, the
  status bar's button from Edit and Sign, and the toggle, the notice and its
  button at 360 px in both languages.
- **Colours** (`ColorChoice`, in the `Draw` toolbar and the selected
  annotation's): the palette, the browser's own picker, named with the colour
  in use, and **Recent colours**. The picker's choice is its `change`
  (`usePickedColor`): one undo step, taken once the picker rests for 300 ms,
  or before a press, a key, a save or the control going away. Chromium sends
  the press that closes the picker to the page before the `change`, so that
  press (or the control going away) takes the colour last shown: it goes to
  the annotation it was for, and a stroke begun by the press has it. A swatch
  pressed first takes its place; Escape, and closing without having moved,
  change nothing; the picker is not written over while the user is on it.
  Markup is still made yellow, and takes any colour once selected. The recent
  colours (`recentColors.ts`) follow Linux: newest first, each once, six, one
  the document refused not among them. Unlike Linux, a palette colour is not
  one of them (it is always beside them), and neither are those of page text.
  Every tool and tab shares them (`EditorSession`), and they are kept between
  visits beside the column layout (`localStorage`, `vitela.recentColours.v1`,
  a JSON list of `#rrggbb`), read again before each write so two windows add
  to one list; refused or full, they last the visit. To a finger each colour
  is 44 px; the selected annotation's toolbar keeps to the two rows there is
  room for under the last page. The room it goes by is what the side columns
  leave the pages (a container of its own): the recent colours narrow first
  and scroll sideways, and where two rows would become three (690 px, 780 px
  to a finger) it is one row that scrolls, Delete staying in view at its end. What scrolls shows a thin scrollbar
  to a mouse, whose wheel does not go sideways. `e2e/annotation-colours.spec.ts`: each kind that
  has a colour on the screen, in the file and reopened, one undo for a choice,
  the recent ones over a reload and in two windows, storage refused and full,
  Chromium's own picker opened and closed by a press on the page, the toolbar
  from 1280 to 768 px by mouse and finger, and 360 px in both languages.
- **Image stamps** (T-239): **Image** in the `Draw` toolbar opens a PNG/JPEG
  picker (a hidden `<input type=file>` labelled "Stamp image"); once the file
  reads it arms the `stamp` tool, and each click on a page stamps that image
  there (the tool stays armed; Escape goes back to Select). Only the latest
  pick is kept, and it arms the tool only if no tool was chosen (nor Escape
  pressed) while it loaded. A PNG or JPEG **dropped on a page** is stamped at
  the drop point (kept on the page, like a click) in any tool mode: the page
  slot claims the drop (`preventDefault`), so the workspace's window-wide
  listener opens nothing; a drop with a PDF in it is still the workspace's, to
  open. A file over `MAX_STAMP_BYTES` (20 MB) is refused before it is read;
  then the bytes are checked by their signature before the core sees them
  (`stamps.ts`, pure: anything else is refused with a notice; a file that does
  not read gets its own notice). The core does
  all the placing: `stampPlacement` gives the box (longest side 144 pt, the
  image's own proportions, its top-left corner at the anchor — on a page turned
  90° that is the drawn top-right corner) and `addStamp` adds it, both inside
  one step of `useAnnotationEdits.add` (which takes a function that builds the
  edit in the step): one undo step, and the page is busy from the click, so a
  second click or drop meanwhile is refused before it asks the core anything,
  like a second stroke.
  The engine never hands the image back, so `useStamps` keeps it as a `data:`
  URL (no request, nothing to revoke) by the `addedAnnotationId`:
  `add`'s `onAdded` gets the id in the same step, before the edited document is
  reported, and the URL goes to `OpenDocument.stampImages`
  (`useDocument.keepStampImage`), so it survives undo/redo (a redone stamp
  keeps its id; ids are never reused) and a switch to Organize and back. The
  layer draws it as an SVG `<image>` filling the box's own frame
  (`freeTextFrame`: turned with the page, like the saved appearance); a stamp
  without a kept image keeps the dashed placeholder box. A copied picture or
  a screenshot can also be pasted: see "Pasting a picture". `InvalidImage`,
  "not allowed" and "another step was running" show in the viewer's notice.
- **Drawn signature** (T-269): **Draw signature** in the bar's `Tools` menu
  (off, described, when the PDF does not allow annotations) opens a signature
  pad over the viewer, switching to View first like Edit content. It is not a
  button beside Image: at 1280 px the `Draw` toolbar has no room left, and
  one more button pushes Annotations onto a row of its own (pinned by
  `properties.spec.ts`); the workspace keeps which document the pad was opened
  on (`signingFor`, like `contentFor`), and closing it gives the focus back to
  Tools. The pad (`SignatureDialog`, on `ModalShell`: native modal, Escape
  cancels) has Clear, Cancel and Use — off while there is no line; a bare tap
  is none. The pad is a
  `<canvas>` with a fixed 1000 × 400 backing size scaled by the stylesheet
  (`touch-action: none`), drawn with pointer events and pointer capture, so
  mouse, pen and touch all work and the strokes are in the same pad pixels on
  any screen (`useSignaturePad`). Use turns them into a PNG — black ink, round
  caps, transparent background, cropped to the ink grown by half a stroke,
  long side at most 1200 px, never enlarged — in `signature.ts`, pure: it
  rasterizes and encodes the PNG itself (the browser's `CompressionStream`
  for the zlib data) instead of `canvas.toBlob`, so the bytes are the same in
  every browser and the whole path is unit-tested. The PNG then goes in as a
  picked file through the Image tool's own path (`drawing.pickImage`), so
  there is no new core command: the same checks, the same "latest choice
  wins" arming (the tool arms once the PNG reads, not on the click, and Image
  shows pressed: it is the same `stamp` tool), and the
  same placement (`stampPlacement` keeps its proportions; it saves as a
  `/Stamp` with an `/SMask`). The last signature is kept on the session
  (`signatureStore`, provided by the workspace like the content clipboard),
  so **Use last signature** is offered in the pad, also in the next PDF
  opened — in memory only, never written to disk: it goes with the tab. A
  keyboard user cannot draw on the pad (it takes the focus only so Tab reaches
  the buttons); they can stamp a signature image with Image or reuse the last
  one.
- **Editing an annotation** (T-240): in Select, a press on one of the session's
  annotations selects it (`AnnotationEditLayer`: an invisible button per
  annotation over the text layer, inert everywhere else, so a press beside
  them still selects text and lets go). Drag moves it, its corner handles
  resize it (a stamp in proportion; ink cannot be resized), and the floating
  `Annotation` toolbar has Move to…, Duplicate, Resize…, Edit text… (text boxes), the
  colours (the palette, any other and the recent ones: markup, shapes, ink, text boxes), the stroke (shapes, ink), the font and size (text boxes) and Delete. From the keyboard: Tab reaches it,
  Enter selects, arrows move by 1 pt (Shift 12), Alt+arrows resize, Delete
  removes, Escape lets go; on a focused handle the arrows move that corner.
  The keys belong to the selected annotation's own elements, so the arrows
  still scroll otherwise. Every change is one undo step through
  `useAnnotationEdits.change`, which queues and builds each edit from the
  annotation as the previous step left it (`editBuilds.ts`); a change that
  changes nothing records nothing, and a drag is dropped, with a notice, if the
  annotation or its page changed under it. Dialog lengths are points from the
  top-left corner of the page as drawn. A focused control that goes away hands
  the focus to the pages (`useKeepFocus`).
- **Duplicating an annotation** (`duplicateAnnotation`): Duplicate in the
  `Annotation` toolbar, or Ctrl/⌘+D from anywhere in the editor while an
  annotation is selected (`useDuplicateKey`; with nothing selected, in a text
  field and behind a dialog the key stays the browser's). As in the Linux
  shell, the copy lands 10 pt right and down as the page is drawn, slid back
  onto the page, goes in as one undo step and becomes the selection, so
  duplicating again moves on from it; in the page's corner copies pile up. The
  core makes it from the annotation it holds (its own move under a new id), so
  a stamp's picture, a stroke's points and line, a text box and a note's text
  are the original's; replies stay with the original. The focus goes to the
  copy when it is in the pages (on the original or a handle of it, say) or
  nowhere; on any other control it stays, the toolbar's own buttons and stroke
  dropdowns included. The toolbar's live line says "Annotation duplicated."
  before where it is. The copy is made but not selected (and nothing is said)
  if, by the time it lands, another annotation is selected, or the original has
  a dialog open or is being dragged or resized. Holding the key makes one copy,
  and asking again for the same annotation before its copy lands is ignored. An annotation the file
  already carries cannot be selected, so not duplicated either; Linux refuses
  those too (the core cannot move them).
- **Annotation navigation and comments** (T-241, `features/comments/`): the
  `Annotations` toolbar's arrows go to the previous/next annotation, page by
  page (on each, the comments the file carries, then the session's annotations
  in paint order), wrapping at both ends, and scroll it into view from the
  layout (`useReveal`, shared with search), clear of the floating `Annotation`
  toolbar (one sideways-scrolling row in a narrow editor). One of the session's is selected
  when it can be edited; anything else (a file's comment, annotating forbidden,
  a tool armed) gets a ring (`AnnotationRing`) until a press on a page or
  Escape there. **Comments** opens a panel (beside the pages; under them when
  the editor is narrower than 700px, a container query) with the core's
  `commentThreads`: each row goes to its comment, **Read note** shows all of it
  read-only, and so does "Read note…" in the `Annotation` toolbar of a note.
  A row says the comment's review status in words ("Status: Completed"; the
  core knows Accepted, Rejected and Completed) and holds its replies
  (`CommentReplies`): one level, in thread order, neither rows nor stops of
  their own. As in the Linux shell they are folded to "3 replies" until the
  comment is gone to; here a button unfolds them too, and so does a search or
  an author that matches one of them, and a reply just sent.
  Over the list, a search and (with two authors or more) an author filter leave
  out what does not match, by the Linux shell's rules (`commentFilter.ts`: every
  word, in the author or the text of the comment or its replies, no case or
  accents; any of the authors picked, who may only have replied). They only
  narrow the list: the arrows still stop everywhere. The viewer keeps them (`useCommentFilter`), so they outlive an edit and the panel
  being closed, and go with the document or a switch to Organize. The panel's
  Export summary is under "Export a comment summary".
  `useComments` asks again after every edited document, one request at a time,
  and shows only the answer to the latest; a failure says why and offers Try
  again, and marks the Comments button while the panel is closed. Reading needs no
  permission to annotate. A file's date is shown as written, in its own time
  zone and with the precision it has (`fileDate`: the last change's).
- **Changing a comment** (`useCommentActions`, `CommentControls`): each row of the
  panel has **Reply**, **Edit**, **Resolve**/**Reopen** and **Delete**, for the
  file's comments and the session's alike. Each is one undo step of the viewer's
  queue that names the comment by its id, by the Linux shell's rules: replies
  and states carry no author and no date (the web asks for no name), Edit keeps
  the comment's author, an empty text is taken by Edit but not by Reply, Delete
  takes the replies too and does not ask (Undo brings them back), and a reply
  takes no action of its own. One text is open at a time: Enter is a line break,
  Ctrl/⌘+Enter sends, Escape or Cancel puts back. Leaving the field does nothing,
  but what would lose or miss the text sends it: a save, an export or a print
  (`useSave`'s `sendWithSave`), opening another text, closing the panel or going
  to another mode. While it says something
  the document counts as unsaved, so closing it asks; a crash-recovery copy
  leaves it out, and goes with a save even if a refused text stays (`onDirtyChange`'s
  second argument). A text that is refused opens again with the reason (behind
  another one being typed, once that one is done), unless its comment is gone.
  A text goes with its comment (deleted, undone,
  or its page deleted), and Redo does not bring it back. Deleting a comment takes the comments grouped with it
  (`/RT /Group`) that the list shows as their own: a save takes them off the
  page too, on every shell. They leave the list in the same step, the message
  counts them and Undo brings them back. A comment that takes no change says why in its row: locked
  (there is no locking here), kept by the file's certification, or read straight
  from its file (an added PDF's). So does the panel, once, when the document forbids
  annotating. After a step the focus goes back to the button that opened the
  text, or to the next comment when one goes, and the result is said in a live region.
  E2E: `e2e/comments-edit.spec.ts`.
- **Forms** (T-243, `features/forms/`): **Forms** (beside Comments; one side panel
  at a time) lists the AcroForm fields by page — text, checkbox, radio group and
  dropdown — from the core's `formFields` (asked once at open; after that every edited
  document brings them). Text is filled in when the field is left (Tab, a click away) or
  on Enter in a one-line field; Escape puts the document's value back. A checkbox, a radio
  button or a dropdown choice is filled in as it changes. Each fill is one undo step through
  the viewer's edit queue (`useAnnotationEdits.apply`), and a value the field already holds
  is never sent (the core would record it as a step). pdfium paints fields into the bitmap,
  so each page gets a `paintKey` from its fields' values and is painted again when they
  change. Focusing a field scrolls it into view (`useReveal`) and rings it on its page.
  Where `formFillAllowed` is false the panel is read-only and says so; the core's refusal
  of a value is shown under its field.
- **Form authoring** (T-270, `features/forms/`): the Forms panel's **Add field** section
  (no toolbar button: the toolbar rows have no width left at 1280px) takes an optional
  name and arms a kind — text field, checkbox, radio group, dropdown; the next click on a
  page places it there with the native shells' default size (`FieldPlacementLayer` takes
  the pointer like a drawing tool; Escape, a drawing tool, Edit content or closing the
  panel lets it go). A field placed this session gets its own controls under its row: its
  name (renamed when left), a width and height in points (Resize keeps the top-left
  corner), **Move** (arms a click on its page for the new top-left corner) and **Delete**.
  Each step is one undo step through `useAnnotationEdits.apply`; the rules (default style,
  unique names, radio buttons following their group) are the core's (`pdf-form`
  `authoring`). On a `/Rotate` page the click goes through the core's page transform and
  the field's box turns with the page, like a text box. Where the core's
  `formFieldEditingRefusal` answers (modifying and annotating are both needed), the section
  says why and offers nothing. A page's `paintKey` includes each field's box, so a move or
  resize repaints it.

E2E fixtures come from `tests/fixtures/` (the encrypted one's passwords are in
its README). Documents the corpus lacks — 60 pages, a `/Rotate 90` page, text
at known positions, an RC4-encrypted PDF that forbids copying — are built in
memory by `e2e/pdf.ts` and never written to disk; so are the PNGs the stamp
flows drop and pick (`e2e/png.ts`).

## Saving

`features/save/`. **Save** asks the engine for the document's bytes
(`saveToBytes`, transferred back from the worker, never copied) and delivers them
one of three ways:

- **Over the opened file** when the document came in with a `FileSystemFileHandle`:
  Chromium's `showOpenFilePicker` (the Open button uses it when the browser has
  it; the `<input type=file>` stays as the fallback and the keyboard target) or a
  drop's `getAsFileSystemHandle` (kept only when its name matches the dropped
  file). Write permission is requested as the **first** step of the Save click,
  before the engine runs — Chromium's user activation can expire while the
  worker saves — and the answer travels with the bytes (`delivery.ts`:
  `prepare`, then `deliver`). If it is refused the document is downloaded and
  the status line says the permission was the reason. Chromium writes to a swap
  file and replaces the original on `close()`; a failed `write()`/`close()`
  calls `abort()` first, so a failed write leaves the user's file as it was.
  **If the file changed on disk since it was opened** (its `lastModified` or
  `size` differs from what `platform/fileStamp.ts` recorded at open), nothing is
  written: a dialog (`ChangedOnDiskDialog`, Cancel focused) offers **Cancel**,
  **Save a copy** (a download; the file is not touched) and **Overwrite**. The
  check is part of `prepare`, after the write-permission prompt and before the
  engine, and is repeated right before the write: if the file moved while the
  engine worked, nothing is written and the dialog shows again. Choosing
  Overwrite only counts once the write succeeded. If the file cannot be read
  (`getFile` fails) the document is downloaded and the status says why; the next
  save tries again. On a signed document, a copy's signature question offers only
  Cancel and "Save copy anyway". After a successful
  write the recorded state is refreshed, so the next save does not false-alarm.
- **As a copy** (`saveCopy.ts`), only from the signature question: always a
  download named `name (copy).pdf`. It deliberately does not use
  `showSaveFilePicker`: Chromium truncates an existing file picked there before
  returning its handle, so picking the opened file would empty it. The opened
  file's handle is never touched.
- **As a download** (anchor + Blob URL) everywhere else: Firefox, WebKit, a file
  opened through the plain input, or a handle that refuses the write — in which
  case the status line says it downloaded *instead*.

A save that would break a signature is refused by the core
(`SignaturesWouldBeInvalidated`); the app asks first (`SignatureDialog`, same
words as the Linux shell) with **Cancel** (focused), **Save a copy** and **Save
anyway**, and retries with the acknowledgement. The copy carries the broken
signature; the original, untouched, keeps its valid one. An encrypted document
keeps its encryption (the core's default save intent).

### Save as

In a small menu joined to **Save** (`ui/MenuButton`; under 1400 px Save's icon
gives it its place, so the bar grows no wider; under 600 px Save is its icon
alone, which leaves the search field its room), and Ctrl/⌘+Shift+S. In
`useSaveAs.ts`, as Linux's `write/save.rs` where a browser can follow it.

- **With `showSaveFilePicker`** (Chromium, `platform/savePicker.ts`) the picker
  opens on the document's name, beside its file. The document then **is** the
  file chosen: its name, its tab, the Recent list, the recovery copy and the next
  Save are that file's; the one it came from is not touched, and the edit
  history stays (Linux reopens the document; here it goes on as it was).
- **Without one** (Firefox, Safari, a frame the browser shows no picker in) a
  dialog asks for the name and downloads a **copy**, and says so: the open
  document keeps its name, its file and its unsaved mark.
- **Names** typed there go through `fileName.ts`: `.pdf` once, `/ \ : * ? " < > |`
  as `-`, no dots or spaces at the ends, no device names, at most 200 bytes
  before the extension; an empty one is refused. The picker's own names are the
  browser's business.
- **Order: the bytes first.** Chromium empties the file it hands back, an
  existing one included. So before the picker opens, a field still being typed
  in is sent, the queued edits land, the engine makes the bytes, the signature
  question is answered (any file may be chosen next, the signed one included,
  and it says so) and the document must still be the one on screen. If any of
  that fails, no file has been touched. After the picker there is only the
  write; an edit that lands meanwhile is not in the file, and stays unsaved.
- **A click gone stale** (`navigator.userActivation`, or the picker refusing for
  lack of a gesture) opens "Ready: choose where to save", whose button is the
  fresh click; the bytes are not made again.
- **A write that fails** may leave the chosen file **empty**, and if it existed
  its content is lost. It is never deleted: the app cannot know whether it was
  there before. A dialog says so and keeps the bytes for **Try again** (the same
  file) and **Save a copy** (a download); the document stays as it was, marked
  unsaved whichever file it was. A crash (or a closed browser) between the pick
  and the end of the write can leave the chosen file empty too, with nobody left
  to say so.
- **From the pick until the write ends** the document counts as unsaved, edited
  or not, so closing the tab, a reload and an app update ask or wait.
- **A file open in another tab** is refused by Linux before anything is
  written. Here it is already empty by the time the app knows, so the save goes
  on. Whenever a tab writes a file, with Save, Overwrite or Save as
  (`onFileWritten`), every other tab on that file keeps its document, marked
  unsaved; its Save asks first, as for any change on disk, and once it writes
  the file it is the other tab that is unsaved. Opening the file again goes to
  the tab that wrote it last, or to the one that is left. **Known limit:** a tab
  whose file came without a handle (a plain file input) is not recognised as
  having the file written, so it is not marked.
- An encrypted document stays encrypted, as with Save.

`e2e/save-as.spec.ts` covers both ways with a fake picker over the
origin-private file system. **Not covered:** the real picker.

The save state (`useSave`) lives in `DocumentWorkspace`, one per open document.
It holds a `dirty` flag: editing screens (Organize, T-226) call `useMarkDirty()`
after each applied edit. Only a save that **wrote over the opened file** (or, with
Save as, the file it became) clears it, and only if no edit came in while it
ran; a download or a copy leaves the opened file without the edits, so the
status says it still has unsaved changes.
A field still being typed in when a save, a print or a copy is asked for with
its key is sent first and keeps the focus (`commitOpenField.ts`); a recovery
copy leaves it alone.
An edit after a save turns "Saved over…" into "Unsaved changes."; nothing sets
it yet. A hung engine worker is not handled (it would need a worker restart and
a reopen). The Save
button uses `aria-disabled` while it runs, so the keyboard focus stays on it.

The file-handle adapter (`fileHandle`, `fileWrite`, `saveTarget`) lives in
`src/platform/`, shared by `ui/`, `features/document/` and `features/save/`.

E2E (`e2e/save.spec.ts`): the download flow in all three browsers, reopening the
saved bytes, and the keyboard focus staying on Save. In Chromium the write-over flows use real handles from the
origin-private file system (`navigator.storage.getDirectory()`) fed in through
`showOpenFilePicker` and `getAsFileSystemHandle`, because Playwright cannot drive
the native picker (a refused permission, a mismatched drop handle and a failing
picker are covered the same way). **Not covered:** the browser's own permission
prompt and a handle onto the real disk. The signature question and Save a copy
are covered end to end by `e2e/organize.spec.ts` (a deletion on a signed PDF).

## Tools menu

The document tools — **Compress**, **Flatten annotations**, **Export images**, **Print**, **Protect**,
**Watermark** and **Document properties**, in that order — are one menu
button, **Tools** (`ui/MenuButton.tsx`, the WAI-ARIA "menu button" pattern),
in the workspace bar before Save, in both screens and at every width (T-256).
They have no buttons of their own. A button each no longer fit: in an
embedding host whose own button styles are larger the bar already took 1191
of its 1200 px, and Document properties had to move to the viewer's View
toolbar; one menu is also one code path for the desktop and the phone, where
these tools were already a "More tools" menu. On a phone (≤ 600 px) the
button shows three dots instead of the word (its name stays "Tools"), so the
bar keeps one row. Choosing an item gives the focus back to Tools before the
dialog opens, so every dialog hands it back there; each tool's status line
and dialog stay in the bar, so they survive a switch between View and
Organize. `e2e/phone-bar.spec.ts` checks the single row at 390 px, the DOM
and Tab order, and the menu's keys; `e2e/properties.spec.ts` checks the bar
is one row at 1280 px; `e2e/embed.spec.ts` keeps the host's page in frame.

## Compress

`features/compress/` (T-250), the native Compress tiles' order. **Compress**,
in the **Tools** menu in both screens, first asks the engine the two gates
(`compressionRefusal`, then — only when there is none —
`compressionInvalidatesSignatures`) and opens the dialog with the core's presets
(`compressPresets`, Balanced chosen). An encrypted document is refused there
(the core's sentence, presets and Compress disabled: the web keeps a document's
protection, so there is no "strip it" way past). A signed one says the copy's
signature will not verify, and the button reads **Compress anyway**: confirming
is the consent, there is no second prompt. A failed gate refuses rather than
guessing. The run waits for the queued edits (like Save), then
`saveCompressedToBytes`; only a copy that came out **smaller** is delivered —
always a new file, `<name>-compressed.pdf` (`Placement` `newFile`: a download,
or the host's `onSave`); otherwise the status says there was nothing to gain and
nothing is written. The status reports sizes as "uncompressed → compressed"
(the ordinary save of the session, not the file on disk) in powers of ten, the
percentage truncated, and appends any refusal the core reports. The open
document, its unsaved edits and its undo history are untouched. No predicted
saving is shown: the core cannot answer that without running. On a phone
(≤ 600 px) the bar's controls tighten, so the bar stays one row: a taller bar
takes its height from the pages and the Comments panel under them, whose
first row then hides under its sticky head.

E2E (`e2e/compress.spec.ts`, all three browsers): a scan from
`tests/fixtures/compress` comes out smaller, downloads under its name and
reopens; a deletion made in Organize is in the copy and stays unsaved and
undoable; an encrypted PDF is refused in the dialog with nothing downloaded;
a signed PDF asks, and "Compress anyway" downloads the copy. "Nothing to gain"
is covered by Vitest only: no fixture found reaches it through a real save (the
save itself writes loosely enough that the repack always wins something).

## Flatten annotations

`features/flatten/`, the Linux shell's "Flatten annotations into a copy" (#916),
in the Protect tools after **Compress**: a new PDF whose annotations are part of
its pages. The core does all of it (`pdf_save::flattened_copy`): it draws the
file's and the session's marks into the pages, pending edits included, and
takes them out of the annotations. **Show annotations** being off changes
nothing in the copy. The open document keeps its edits, its history and its
unsaved mark.

The button asks the engine two questions (`flattenRefusal`, then
`extractSourceIsSigned`) and opens a dialog, as Compress does. It says in a line
what is not flattened — links, form fields, attached files, redaction marks,
hidden annotations and those that cannot be drawn (no appearance, and none the
core can make) —, that the text and replies of flattened comments are not in the
copy (a hidden annotation keeps its own) and, for a signed file, that its signature will not verify in the copy. A document whose permissions
withhold changing its pages or annotations, or whose encryption cannot survive
the rewrite, is refused there in the core's words. **Save copy** waits for the
queued edits (like Save), then delivers `report-flattened.pdf`
(`-aplanado` in Spanish) as a new file, protected as the document is. The status
counts what was flattened and what was kept because it cannot be drawn. A
document with nothing to flatten is copied too, and the status says so, as on
Linux: only the core knows, once it has read every page.

Unlike Linux, which says it in the status line afterwards, the signature is
said beforehand: on a phone the status line is cut short.

E2E (`e2e/flatten.spec.ts`): the copy of a PDF with a highlight, a link and an
unsaved shape, made with the annotations hidden, has only the link left and
shows both marks as page content; the document stays unsaved with its one undo
step; a PDF that forbids changes is refused; the dialog and the status fit
360 px in Spanish.

## Export a comment summary

`features/comments/useCommentExport.ts`, the Linux shell's Export summary: a
file listing the document's comments, as Markdown (to read) or CSV (for a
spreadsheet). The button with the disk at the head of the comments panel opens
a menu with the two formats. When the panel's search or author filter hides
some comments it asks **Shown** or **All**; otherwise all go. Export waits for
the queued edits (like Save), asks the core for the comments as threads
(`engine.commentThreads`: replies under what they answer, colour, dates with
their offset, whether the thread is resolved) and delivers `report-comments.md`
or `.csv` (`-comentarios` in Spanish) as a new file: a download, or the host's
`onSave` with `text/markdown` / `text/csv`. The document and its unsaved mark
do not change. The menu is off, saying why, without comments or when the
document forbids extracting its text (a comment is text too).

`summary.ts`, `summaryMarkdown.ts` and `summaryCsv.ts` are pure and follow the
Linux shell's rules: words in the editor's language, dates as
`YYYY-MM-DD HH:MM` with the UTC offset, threads by page and then from the top
down, Markdown markup escaped, a CSV text that starts like a formula prefixed
with `'`. On ordinary comments the files equal Linux's (their tests hold
Linux's expected files). They differ on purpose where a comment, which is
untrusted text, could do more than be read:

- **CSV:** the `'` also goes before a formula inside a text, after a `;`, a tab
  or a line break (`note;=1+1`). A spreadsheet whose list separator is `;`
  (Excel in Spanish) splits there whatever the quotes, and would run it.
- **Markdown:** `&` is escaped (`&lt;` would show as `<`), a lone carriage
  return starts a line, and a line break in a name becomes a space.
- **File name:** `Report.Pdf` gives `Report-comments.md`, the rule Compress,
  Extract, Flatten and Protect follow (`fileStem`); Linux only drops `.pdf` and `.PDF`.

"Shown" exports, whole, each thread the panel lists: one rule (`keeper`), so
the two totals agree. The text a file gives a review state ("Completed set by
Ben") is in neither the panel nor the summary, as on Linux. A comment grouped
with another annotation (`/RT /Group`) is a thread of its own in both, unlike
on Linux, which leaves it out: what it is grouped with may have no text, and
its own would be nowhere. A reply whose comment is gone is a thread of its own
too. The summary's dates are the parsed ones: one that is not a valid PDF date
is left out there, though the panel shows it.

E2E (`e2e/comments-export.spec.ts`): the bytes of the shown comments as CSV and
of all as Markdown, a comment found by its reply, a document that forbids
extraction, and the menu and the question in Spanish at 360 px. The panel's
replies and status are in `e2e/comments-replies.spec.ts`.

## Export images

`features/exportImages/` (T-252), the native Export images' order: choices, a
plan, then one file per page. **Export images**, in **Tools** in both
screens, opens a dialog with the native shells' three questions: pages (All
pages, Current page — the page the viewer last showed — or a typed range such
as `1-3,7`; typing one picks it), PNG or JPEG, and a resolution from 72 to 400
DPI (150 by default; a cleared box reads as 150). The ceiling is the natives'
too: the core refuses any raster over 32 Mpx and US Letter at 600 DPI is over
it. There is no JPEG quality setting: the core's encoder has none, nor do the
other shells. A document that withholds extraction says so as the dialog opens
and offers only Cancel.

The formats offered are the core's (`imageExportFormats`, PNG chosen first).
Export checks the resolution and the permission, waits for the queued edits
(like Save), then `openImageExport` takes one snapshot of what a save would
write now — so unsaved page edits, annotations and fills are in the images, as
on Android and Windows, while the on-screen preview leaves annotations out —
and answers its page count. The rest is checked against that count while the
dialog is still open (`planExport.ts`): the range by the core's grammar
(`parsePageSelection`, its sentence shown as is), the raster ceiling
(`firstPageTooLargeToExport`) and the names (`pageImageFileNames`: `report.pdf`
page 3 of 12 is `report-03.jpg`). A refusal closes the snapshot and keeps the
dialog open on what was typed. Then each page is rendered, encoded
by the core (`exportPageImage`) and delivered at once as its own file
(`Placement` `newFile` with the image's media type: a download, or the host's
`onSave`). The export stops at the first page that fails, on **Cancel export**
(shown while it runs; the page in hand still goes out) or when the editor
unmounts, and says how many were written; the snapshot is closed however it
ends. Nothing about the open
document changes.

**Several pages are several downloads, not a zip.** No zip writer is in the
dependency tree (neither npm nor Cargo), and adding one would be the only
reason for it; the native shells write one file per page into a folder, and
one download per page is the browser's nearest equivalent. **Blocked
downloads:** a browser can ask once whether the site may download multiple
files, or block them by its settings. A page cannot tell whether a download
was allowed, so "Exported 3 pages" means the files were handed to the
browser; if fewer arrived, allow multiple downloads for the site and export
again, or export one page at a time. That prompt is not covered by the tests
(Playwright accepts every download).

E2E (`e2e/export-images.spec.ts`, all three browsers): the current page (after
scrolling to page 3) as PNG at 144 DPI is one download, `vector_only-3.png`,
1224 × 1584; pages `2-3` as JPEG at 72 DPI are `vector_only-2.jpg` and
`vector_only-3.jpg`, 612 × 792 each (read from the files' headers); a page
turned in Organize and not saved exports landscape and stays unsaved and
undoable; a range past the last page shows the core's sentence and 600 DPI the
range refusal, with nothing downloaded.

## Images to PDF

`features/imagesToPdf/`, the **Images to PDF** tile (`/images-to-pdf`, Convert).
It is the one tool with no document to open: its page shows, in place of the
drop zone's Open PDF, a drop box and **Choose images** that take JPEG and PNG
only (by type, or by extension when the browser gives none; the formats the
core decodes). Anything else is refused as it is picked, naming the file, and
never listed. Images dropped on the box are claimed there, so the page's PDF
drop target never sees them. The list is in page order, each image with its
thumbnail (a `blob:` URL, allowed by the CSP's `img-src`), **Move up**,
**Move down** and **Remove**. **Page size** is Fit to image (default: each page
is its image, one pixel a point, scaled down whole so its longer side is at
most A4's 842 pt, so a phone photo is not a metre-tall page), A4 or Letter (the image scaled to fit,
centred, the page turned to landscape for a wide image); **Margin** is None or
Small (20 pt), for A4 and Letter only. **Create PDF** is off until there is an
image and the engine has loaded.

Create reads the files then and hands their bytes to the core
(`imagesToPdf`, transferred; `pdf_edit::images_to_pdf`). An image the core
cannot read (a truncated or mislabelled file, one past its 32 Mpx limit)
comes back as its position: the page names the file and no PDF is made, and
the list stays, so it can be removed and Create tried again. The PDF opens in
a tab in **Organize**, where a merge lands, named after the first image
(`holiday.jpg` makes `holiday.pdf`), with its changes unsaved: it is in no
file yet, so Save downloads or asks where, and closing it or the page asks
first, as with a recovered copy (`DocumentTabs.create`). Most JPEGs
(baseline or progressive, gray or RGB) go into the PDF as they are
(`/DCTDecode`), their EXIF orientation drawn by the page, cut at their
end-of-image marker (no MPF secondary images or motion-photo video) and their
metadata (EXIF with GPS, XMP, MPF, comments) dropped; anything else, a CMYK
JPEG or a PNG, is re-encoded from its pixels, upright. When the images add up
to more than 384 MiB, or those to re-encode need more than 512 MiB of pixels
together, the core refuses before decoding and
the page asks for fewer images at a time; a file that can no longer be read
when Create is pressed is named. Drops are ignored while a PDF is being made. It is not in the **Tools** menu, which
holds the open document's tools: there is no document until Create. E2E:
`e2e/images-to-pdf.spec.ts`.

## Print

`features/print/` (T-257). **Print**, in **Tools** in both screens, or
Ctrl+P (⌘+P on Apple platforms) while the key is the editor's — the same
scope as the history keys: focus in the editor, or nothing focused after the
user's last click or drop there; on an embedding host's page a key aimed at
the host is left to the browser, which prints the host's page. The key is
also left alone while one of the editor's dialogs is open. Native printing is
the browser's: its dialog picks the printer, copies and paper.

What prints is what a save would write now, as on GTK and Windows (which
print an annotated session from its output snapshot): Print waits for the
queued edits, then `openPrintSnapshot` takes the same snapshot as Export
images, so pending page edits, annotations, fills and watermarks are on the
paper. Unlike the export it does not ask the extraction permission but the
**print** one (`/P` bit 3, `pdf_manip::printing_is_allowed`; an owner-password
open and an unencrypted document always may): `DocumentInfo.printAllowed`
says so at open, and a document that withholds printing keeps **Print** in
Tools off, described as "This document does not permit printing."
(`openPrintSnapshot` refuses it with `UnsupportedOperation` anyway). Ctrl+P
in the editor is still taken on such a document — it prints nothing and
shows that sentence — so the browser does not print the restricted pages on
screen instead; aimed at a host's page it stays the browser's, as always.
Bit 12 (high-quality print) asks nothing more: the 150 DPI cap below already
is the degraded print a document without it permits.
The pages are drawn at 150 DPI, lowered for a long document so that every
page together stays within 128 Mpx (`printDpi`: the frame keeps each page
decoded until the dialog closes, ~512 MB at that budget, about 60 Letter
pages at full resolution), never below 96 DPI: past ~148 Letter pages the
document still prints, at 96. The core caps a print snapshot at 150 DPI
(`exportPageImage` refuses finer), so it is no way around the export's
permission. A page over the raster ceiling at that resolution is refused up
front; otherwise each page is rendered and encoded as PNG by the core
(`exportPageImage`) one at a time, shown as "Preparing page 2 of 5 for
printing…" with **Cancel print** — heard before each page, after the last
one and while the frame decodes its pages one by one: until the dialog opens,
a cancel means no dialog and nothing kept. Only the encoded files are kept,
as blob URLs; the snapshot is closed before the dialog opens. The snapshot
lifecycle and page loop are shared with Export images
(`features/snapshot/`).

The pages go into a hidden `iframe` (`printFrame.ts`, `srcdoc`, laid out at
0 × 0 because a `display: none` frame does not print in Firefox) inside the
editor's root, never elsewhere on a host's page, and the frame's own window
prints: the page around it never does, and no stylesheet crosses either way
(the frame has one stylesheet of its own and nothing else: a constructed,
adopted one, and the frame's own size through the CSSOM, so a strict CSP's
`style-src 'self'` allows both; a `<style>` only where constructed
stylesheets are missing). Each page is one
sheet sized in points from its image at the DPI it was drawn at, a named `@page` per distinct
size, so a page turned a quarter prints landscape. The document title is the
file name without `.pdf` (what the dialog offers when it saves to a file). The
frame and its images go once the dialog reports `afterprint`, or with the
next print, a new document or the editor.

E2E (`e2e/print.spec.ts`, the dialog stubbed by an init script that records
what the frame held): three pages print as three images in order, 1275 × 1650
px and the turned one 1650 × 1275, on `612pt 792pt` and `792pt 612pt` sheets;
in Chromium the frame's document printed to PDF has those two page sizes; a
pending watermark adds ink to the printed page and the document stays
unsaved; Ctrl+P with focus in the app prints the frame and never the app; a
document whose `/P` withholds printing has **Print** off with its reason and
Ctrl+P prints nothing (no frame, no page); one that withholds only copying
still prints; embedded,
Ctrl+P on a host button prints nothing of the editor's, and in the editor
prints one image from a frame inside `#host-frame` with only its own
stylesheet.

## Protect

`features/protect/` (T-251), the native Protect commands' order: the gates,
two passwords, then the protected file. **Protect**, in **Tools** in both
screens, first asks the engine the two
gates (`protectionRefusal` — a document whose permissions withhold
modification, the Windows and Android gate — then, only when there is none,
`protectionInvalidatesSignatures`) and opens **Protect with a password**: the
PDF's two password roles, as on every shell — **Password to open the
document** and **Permissions password**, which lifts the permissions — with
no confirmation fields (none of the native shells has them). A refused
document says why and offers only Cancel; a signed one warns that its
signature will no longer verify and the button reads **Protect anyway**:
confirming is the consent. A failed gate refuses rather than guessing.

Every password rule is the core's (`pdf_save::protect`): the dialog sends what
was typed and, when the core refuses (one missing, or both the same:
`InvalidPasswords`), shows its sentence with the dialog still open and what
was typed still there. The passwords live only in the dialog's own fields
(`type="password"`, `autocomplete="new-password"`), never in React state; they
cross to the worker in the one protect request and are kept nowhere, and the
fields are emptied when the dialog goes. The run waits for the queued edits
(like Save), then `protectToBytes`: AES-128, every permission granted, the
unsaved edits in. The copy is always a new file, `<name>-protected.pdf`
(`Placement` `newFile`: a download, or the host's `onSave`).

**Not reopened in place.** The native shells reopen the protected file as the
session (under both passwords). The web cannot: the copy is a download, not
the file the session came from, so the open document — unprotected, with its
unsaved edits and undo history — stays as it was, and the status says so. To
work on the protected copy, open it: the app asks for its password, and either
one opens it.

E2E (`e2e/protect.spec.ts`, all three browsers): a page deleted in Organize and
protected downloads as `vector_only-protected.pdf` with an `/Encrypt`, the edit
still unsaved and undoable; the copy refuses a wrong password, opens with the
open password (2 pages, painted, Organize's Delete enabled: every permission
granted) and with the permissions password; a missing and a repeated password
show the core's sentences with nothing downloaded, and the dialog forgets what
was typed; a signed PDF asks and "Protect anyway" downloads a copy that opens;
`aes_128_user_and_owner.pdf` opened with its user password (its `/P` withholds
modification) is refused in the dialog. `e2e/phone-bar.spec.ts` checks Protect
is listed in Tools at 390 px, its dialog fits, and the focus comes back to
Tools.

**Remove password.** Protect's inverse, next to it in the Protect tools
(`useUnprotect`, `UnprotectDialog`), in the same order: the questions
(`unprotectionNeedsPermissionsPassword`, which refuses a document with no
password, then `unprotectionInvalidatesSignatures`), then one confirmation.
Only the owner may lift the protection (`pdf_save::unprotected_bytes`): a
document opened with its permissions password needs nothing typed; one opened
with its open password — or with none, the restricted PDFs whose open
password is empty — gets a **Permissions password** field in the dialog, and
the core verifies it against the document's own encryption
(`pdf_manip::authenticates_owner_password`) before writing anything. A
document whose permissions password is itself empty gets no field: the core
proves the empty password the same way. It is never stripped unverified. A wrong one is said under the field, which keeps
what was typed for another try; the password stays in the field and the one
call, never in state, a log or a URL. Refusals are whole localized sentences
chosen by the core's error kind (`UnsupportedOperation`: no password;
`EditNotPermitted`: none typed, an empty field included; `WrongPassword`: not this document's); any
other failure keeps the core's message as a parameter. A signed document
warns and the button reads **Remove anyway**. `unprotectToBytes` is a
strip-protection full rewrite of a clone with the unsaved edits in, delivered
as `<name>-unlocked.pdf`; the open document keeps its protection, edits and
history. The **Unlock PDF** tile (`/unlock`) opens documents in the Protect
mode, where the tool is; its description says the permissions password may
be asked for. E2E: `e2e/unlock.spec.ts`.

## Digital signatures (T-277)

`features/certificate/`, the order of pdf-ffi's `sign.rs`. **Sign with
certificate…**, last in **Tools** (the bar has no width left at 1280 px),
first asks the engine's gate (`signingRefusal`: a document whose permissions
withhold form-field changes, the native batch's rule) and opens **Sign with a
certificate**: the `.pfx`/`.p12` file, its password, and an optional reason
and location. A refused document says why and offers only Cancel.

**Unlock** reads the file and hands its bytes and the password to the
engine's worker in one request (`openSigningCertificate`); the private key
never reaches the page. A wrong password says so, with the dialog still open;
the password field is emptied after every attempt, so it is typed again. The
password lives only in its field (`type="password"`, `autocomplete="off"`),
never in React state, and is not logged; the certificate is never stored
(not in IndexedDB, not in the recovery copy). The first identity in the file
signs (no identity picker yet).

Unlocked, the viewer comes back with the placement armed (the
field-placement layer, the status line naming the signer): a click on a page
puts the visible box — 200 × 60 pt, its top-left corner at the click, kept
on the page — there; **Cancel** or Escape lets the certificate go. The click
is the Save click: the write-permission prompt is asked first, as Save asks
it, then the queued edits settle and `signToBytes` signs: the unsaved edits
saved in (the dialog says so), then the signature appended as an incremental
update. The box shows "Digitally signed by <common name>", the date, and the
reason and location when given, in Helvetica. No timestamp, OCSP or CRL.

The signed file goes out the way Save sends it: over the opened file when the
browser gave a handle and the permission, else a download under the same
name (a file changed on disk since it was opened is downloaded, not written
over). It is then reopened in place from the signed bytes, clean — so the
recovery copy is dropped (T-275) — keeping the file handle only when it was
written over. The status line warns that later changes are not covered by
the signature. The certificate is closed once the file is signed, the
placement cancelled, or another document opened.

Known limits: an encrypted document asks for its password again on the
reopen; the box on a rotated page follows the page's frame, as form fields
do; a file that needs a full rewrite after its first signature (pages added,
say) is refused with `SignaturesWouldBeInvalidated`.

**Size.** Signing brings the RustCrypto stack (RSA, P-256/P-384, PKCS#12,
CMS) into the engine: `pdf_wasm_bg.wasm` grows from 3,437,041 to 4,661,006
bytes (1,131,047 → 1,513,508 gzipped, +382 KB), measured before
`build-wasm.sh` gained its `wasm-opt -Oz` pass (T-278).

E2E (`e2e/sign-certificate.spec.ts`, all three browsers): a page clicked
with `rsa-pbes2-aes-256.p12` unlocked downloads `contract.pdf` with a
`/Type /Sig` whose `/ByteRange`, `/Contents`, `adbe.pkcs7.detached` and
`/Reason` are there, appended after the original `%%EOF`, and the tab is
clean; a wrong password keeps the dialog with its sentence and an empty
field; the item and dialog read Spanish under `es-ES`.

## Signatures panel (T-279)

`@vitela/viewer`'s `features/signatures/`. **Signatures**, beside Comments
and Forms in the viewer's toolbar, opens a read-only side panel listing every
digital signature the document carries (`readSignatures`, the core's
`pdf_sign::verify_signatures`): the signer (certificate common name), the
date the document says it was signed, the reason and location, and two
verdicts, each a symbol and words, never colour alone:

- **Integrity**: *valid* (covers the whole file), *valid, but changed after
  signing* (a later incremental update), *not valid* (with why: the
  document was altered, the signature does not match the certificate, the
  byte range or the signature data is malformed, the certificate is
  missing), or *cannot be checked* (another `/SubFilter`, SHA-1, RSA-PSS,
  curves other than P-256, BER-encoded CMS).
- **Identity**: *trusted* (a verified chain from the signer through the
  certificates the signature carries to one on the trust list, keeping the
  path rules below, valid at the claimed signing time), *not trusted* (no
  chain to the trust list, whatever the certificate's dates), *expired* (a
  chain to the trust list, but a certificate in it was outside its validity
  at the claimed signing time — or now, worded as such, when the signature
  claims none), *signing time in the future* (a chain to the trust list, but
  the claimed signing time is more than a day after now, so the signer's
  clock and its dates cannot be believed), *breaks a certificate rule* (a
  chain to the trust list that breaks a path rule, the rule named), or
  *could not be identified*. While the trust list loads the signatures are
  already listed, each signer shown as *checking* until judged against it;
  when the list cannot be read (or does not answer in time, see below),
  each signer says it could not be checked, beside the list's **Try again**.
- **Path rules** (`chain.rs`): each CA's `pathLenConstraint` is honoured
  (self-issued intermediates do not count toward it). A certificate below
  the trusted one the chain ends at that marks critical an extension the
  core does not understand makes the chain break a rule. The core
  understands `basicConstraints`, `keyUsage`, `extendedKeyUsage`,
  `subjectKeyIdentifier`, `authorityKeyIdentifier`, `subjectAltName`,
  `certificatePolicies` and `policyMappings`; it does no policy processing,
  which is RFC 5280 with any policy accepted and none required, so
  `certificatePolicies` cannot make the path fail. `policyMappings` can in
  one way, which the core checks: a certificate below the trusted one whose
  `policyMappings` (critical or not) maps a policy to or from `anyPolicy`
  (2.5.29.32.0), or does not decode, breaks a rule. RFC 5280 §6.1.4(a)
  requires this for certificate authorities; the signer is held to the
  same rule, which is stricter than the RFC.
  `nameConstraints`, `policyConstraints`
  and `inhibitAnyPolicy` are deliberately not understood: each can make a
  path fail and the core does not enforce them, so an intermediate or
  signer marking one critical is rejected rather than trusted. The trusted
  certificate's own extensions are not processed, as RFC 5280 allows for a
  trust anchor, so it is never rejected for them, and a trusted root's
  `nameConstraints` are not enforced. The signer's `keyUsage`, when present, must allow
  `digitalSignature` or `nonRepudiation`, and its `extendedKeyUsage`, when
  present, must name `anyExtendedKeyUsage` (2.5.29.37.0), `emailProtection`,
  `id-kp-documentSigning`, Adobe's Authentic Documents Trust or Microsoft's
  document signing.

Offline: no OCSP, CRL or timestamp service is asked, so the signing time is
only the signer's own claim (CMS `signingTime`, else `/M`), and every row
with a date says it comes from the signer's computer and was not
independently confirmed. The core is handed "now" (the engine reads
`Date.now()`): a claimed time more than a day after it is reported, and a
signature that claims no time has its certificates checked against now. Signatures are
checked against the file as opened, so they are checked again only for a
new document or a new trust list, never per edit: unsaved edits are not part
of the check, and the panel says so when there are some. A row with a page
jumps to it.

**Trusted certificates**, at the foot of the panel: import `.cer`, `.crt`,
`.pem` or `.der` files (DER, or PEM with any number of certificates), listed
by common name and expiry (read from each stored certificate's DER, never a
stored label), each removable; a file with some unreadable certificates is
named. A valid row whose signer is not trusted offers **Trust this signer's
certificate**. Every change checks the signatures again, in every tab's
panel: the tabs share one list, and other windows of the app hear of a
change over a `BroadcastChannel` and reload theirs. The list is kept in this
origin's IndexedDB (`vitela-trusted-certificates`, only the DER of each,
`features/signatures/indexedDbTrust.ts`), handed to the editor as a
`TrustedCertificateStorage` through `SignatureTrustProvider`; an embedder
that passes none keeps it in memory. Opening that database and listing it
each fail after 10 seconds (`STORAGE_TIMEOUT_MS` in
`features/storage/indexedDb.ts`, which the recovery store's open shares), so
a hung WebKit open shows a failure with **Try again** instead of loading
forever; a connection the browser closes on its own (storage cleared or
evicted) is dropped and opened again on the next try.

**Size.** Verification reuses the RSA/P-256/CMS crates signing already
brought, adding CMS decoding and signature verification: the shipped
`pdf_wasm_bg.wasm` (after `wasm-opt`) grows from 4,014,327 to 4,259,922
bytes (1,481,403 → 1,579,077 gzipped, +98 KB); the raw cargo output from
6,568,989 to 6,901,789. The time checks and path rules added after review
grew it a further 7,427 bytes, to 4,267,349 (+3,649 gzipped).

E2E (`e2e/signatures.spec.ts`): `signed/rsa2048_sha256.pdf` lists one valid,
untrusted signature; importing the signer's certificate (taken out of the
fixture's CMS value as PEM) makes it trusted, which survives a reload; removing
it makes it untrusted again; an unsigned PDF says it has no signatures.

## Document properties

`features/properties/` (T-255), Android's **Document properties** dialog (the
Windows and Linux shells show the same keys in a panel): **Title**,
**Author**, **Subject**, **Keywords**, **Creator** and **Producer**, as the
next save would write them (`documentProperties`: the last pending change,
else the file's `/Info`). The dates are neither shown nor edited (as on
Android); every change keeps them. **Document properties** is in **Tools**,
in both screens (T-255 first put a Properties button at the end of the
viewer's View toolbar, because the bar had no width left in an embedding
host; T-256 folded every tool into the menu, see "Tools menu").

**Apply** waits for the queued edits, reads the properties again (an undo may
have landed) and records only a real change: an emptied box is an absent key,
never `""`, and boxes that say what the document has close the dialog with
nothing recorded. The change is one step in the document's history (Undo and
Redo, from the toolbar or the keyboard, take it back and forth), marks the
document unsaved and is written by Save; the dialog hands its apply to the
save, so a save asked for meanwhile waits for it. A document whose permissions
withhold modification (`metadataRefusal`, the gate every native shell asks)
shows its properties read-only with the core's sentence and only **Close**. A
refused apply keeps the dialog and what was typed. No XMP stream is written
(no shell syncs one).

E2E (`e2e/properties.spec.ts`, all three browsers): title and author typed
into a new PDF, applied (unsaved, focus back on Tools), undone and redone
(the dialog shows each state), saved — the downloaded file's `/Info` has them
(`Ana Peña` included) and no `/Subject` — and reopened, where the dialog shows
them and an unchanged Apply records nothing; a PDF whose `/P` withholds
modification, opened with its user password, is read-only with only Close; on
a phone, Tools opens it, it fits 390 px and the focus comes back to Tools; at
1280 px the bar is one row, View still shares its row with Text and
Annotations with Draw. `e2e/phone-bar.spec.ts` lists it in Tools.

## Watermark

`features/watermark/` (T-256), the native **Add watermark** (Android's
dialog and labels; GTK's and Windows' ranges): the same text or picture
stamped on the pages the reader picks, as **one** undo step. **Watermark**,
in **Tools** in both screens, asks the engine the core's starting look
(`watermarkDefaults`: diagonal grey text at 60 pt, 30 %, 45°, over the
content; a picture upright at half the page, behind it) and the gate
(`watermarkRefusal`: the modify-contents permission, then whether the
rewrite a stamp forces can keep the document's encryption — the gate every
native shell asks). A refused document gets the core's sentence and only
**Close**.

The dialog asks **Text** or **Picture**; the text (DRAFT to start) or a PNG
or JPEG (**Choose picture…**, its name and size shown; decoding is the
core's); **Size** (8–200 pt, or 5–100 % of the page), **Opacity** (5–100 %)
and **Angle** (−180…180°) as sliders; **Placement** (over or behind the
page's content); and **Pages** (all, the page the viewer last showed, or a
typed range read by the core's grammar). Switching kind resets only the
angle and the placement to that kind's defaults, as the natives do. No
colour choice and no live preview: no native shell has either. **Add** waits
for the queued edits, resolves the pages against the page count the last
edit left and records one `addWatermark` edit; a character Helvetica cannot
show (`EncodingGap`, with a hint), a picture that does not decode
(`InvalidImage`) or a bad range keeps the dialog open on the draft. The
stamp is page content: it marks the document unsaved, Undo and Redo take it
off and back on every page at once, and Save paints it into each page's
content stream (one shared image object for a picture).

**Repaint in place.** A stamp changes what a page shows while its id and turn
stay the same, which the viewer's bitmaps and Organize's thumbnail cache are
keyed on. Every edit answer now carries the engine's `paintRevision` (the
newest page-content step still applied, from `pdf-wasm`'s preview marks), and
both keys include it: a stamp, its undo and its redo repaint the pages; a
move, a rotation or an annotation still repaint nothing.

E2E (`e2e/watermark.spec.ts`, all three browsers): text on every page of a
three-page PDF (focus back on Tools, unsaved, the page's ink changes and Undo
takes it back, Redo returns it), saved — each page's content has the
`Tj` and a `/Watermark` artifact — and found three times by the app's search
in the reopened file; a picture behind the content of pages `1,3` is one
`/Image` object painted twice (and Add without a picture is refused); text
Helvetica cannot show and a range past the end keep the dialog; a PDF whose
`/P` withholds modification is refused with only Close; in Organize the
thumbnails gain the stamp and lose it on Undo; on a phone the dialog fits
390 px.

## Edit content

`features/content/` (T-258b, T-259…T-263): the mode the page's own text,
images and shapes are edited in — text runs since T-259, images since T-260,
paragraphs and inserted text since T-261, shapes since T-263. **Edit content** is the last item of
**Tools**, a `menuitemcheckbox` (checked while the mode is on; chosen from
Organize it switches to the viewer). The viewer's toolbar rows have no room
for a button of its own: at 1280 px the first row (View, Text) and the second
(Draw, History, Annotations) are full, and at 390 px another row would push
the pages down. The workspace asks the engine once per document whether the
mode may be offered (`contentEditingRefusal`: the modify permission and the
rewrite a content edit forces, then the text permission the reads are
behind). A refused document keeps the item, `aria-disabled`, described by
the core's sentence ("Content editing is not permitted."). While the mode is
on a row under the toolbars holds its status and **Done** (which hands the
focus back to Tools); switching to Organize or opening another document turns
it off too.

While it is on, a layer over each page has the pointer (no text selection,
no annotation picking, the drawing tool back to Select): the text run, image
or shape under it is outlined — runs solid blue, images dashed amber, shapes
dotted green — and a press selects the smallest item under it (a run over a
picture, a rule within 3 pt) and the status line, a polite live region,
names it ("Text “…” selected on page 2.", "Image selected on
page 1.", "Shape selected on page 1."; a run whose font does not say what all
its characters are says it cannot be retyped). Escape on the pages lets the
selection go; an edit that repaints the page does too.

**Text runs (T-259).** With a run selected, Enter or a double-click opens a
camouflaged editor laid over it — in the run's own embedded font when the
browser takes the program (`FontFace`, TrueType / OpenType), else the family
its name suggests, at its size, colour, weight and slant. Enter commits,
Escape cancels, leaving it (a press beside it, a save, leaving the mode)
commits; it is closed a turn later, never inside its own blur. The arrow keys
nudge the run 1 pt (Shift: 10 pt) and a drag of its outline moves it; presses
that come while the step runs add up into one move. Delete or Backspace
removes it. A small toolbar over the run has **Edit text**, **B** / **I** /
**U** (pressed as the core reads the run's look), **Duplicate** and
**Delete**. Every edit is
one undo step, marks the document dirty, and is what Save writes; the run is
found again by place once its page is read anew. A run whose font does not
say what its characters are says it cannot be retyped. While any step runs no
page is read and a press selects nothing: the parse held may name what the
step is about to change.

**Images (T-260).** With an image selected, eight handles sit on its box: a
corner resizes it keeping its proportions (Shift frees them; the native
shells resize from four free corners), a side changes one dimension, and
an image that leans on its page (`transformOffer`'s `oblique`) has only the
corners, which always keep its proportions: any other box would slant it, as
on Linux. The box it would take is drawn while a handle is dragged. A drag of its body
moves it, the arrow keys nudge it 1 pt (Shift: 10 pt), Delete or Backspace
removes it. A toolbar over it has **Replace**, **Crop**, **Duplicate** and **Delete**: the
core is asked whether the image can be replaced (`checkImageReplacement`) as soon as
it is selected, and Replace opens the file picker only when it said yes
(else it says why); the file is checked like a stamp's (PNG or JPEG, at most
`MAX_STAMP_BYTES`). **Insert image**, in the mode's status row, picks a file
and then arms a click on a page (pressed while armed; Escape or a second
press disarms): the core sizes the image (`stampPlacement`, the longest side
two inches, its top-left corner at the click) and inserts it, and it is
selected where it lands. Each edit is one undo step, marks the document
dirty, and the image is found again by its box once its page is read anew.
A commit made because the editor's page scrolled out does not wait for that
page to be read again (it is not in the parse window): the keys stay the
pages'.

**Paragraphs and new text (T-261).** A run that is part of a paragraph —
stacked lines the core groups as one block (`readParagraphBlocks`, read once
per read of the selected run's page, never while a step runs) — adds **Edit
paragraph** to its toolbar (Shift+Enter on the pages too). It opens a
multi-line editor over the whole paragraph, in its first run's size, colour
and leading, wrapping at the paragraph's width; as in the GTK shell, Enter is
a line break, Ctrl/Cmd+Enter commits, Escape cancels, and leaving it (a press
beside it, a save, leaving the mode, its page scrolling out) commits. The
core retypes the block as one step (`retypeTextBlock`): each typed line is
wrapped to the width, lines it grows are painted like the paragraph's own,
an emptied paragraph is removed, and the first line is selected again.
**Insert text**, in the status row beside Insert image (one armed at a time),
arms a click on a page (Escape or a second press disarms): an empty,
outlined box opens there, hanging from the click in 14 pt Helvetica (the GTK
and Windows shells' default) and turned with the page; Enter or leaving it
records the line as one step (`insertText`; the core picks a fresh font
resource and measures it), Escape or an empty box records nothing, and the
new line is selected where it lands — retypable, movable and deletable like
any run before the document is saved (the core checkpoints). A character
Helvetica cannot show is refused by the core (`EncodingGap`). The draft of
both editors lives in their containers (`useDraftEditor`, shared), not in
the field, so a scroll that unmounts the page keeps it.

**Several at once, and the clipboard (T-262).** A drag from where nothing is
draws a marquee and selects every item it touches (runs, images and shapes,
as the Windows shell gathers them; with Shift or Ctrl/⌘ held it adds to
what is selected), and Shift or Ctrl/⌘ with a press on an item adds it or
takes it out. One item gathered is the ordinary selection, with its toolbar
or handles; several are a group: each outlined as selected inside one dashed
box, and the status line counts them ("3 items selected on page 2."). A drag
anywhere in the box or the arrow keys (1 pt, Shift 10 pt) move them all
together and Delete removes them all, each one step (`moveContentSelection`,
`removeContentSelection`); the group is found again by place once its page
is read anew. **Copy**, **Cut** and **Paste** sit in the status row (Ctrl/⌘
+ C, X and V too while the mode is on and the focus is in the editor, never
in a text field or one of its dialogs; a copy or cut with nothing selected,
and a paste with no clip, are left to the browser). They work on the group
or the one item selected. A copy (`copyContentSelection`) records nothing;
a cut is the copy for a cut (its own permission first) and then the removal
as one step, and keeps the clip only once the removal is in; a save asked
for meanwhile waits for both. The clip is the
session's (`clipStore`, held by the workspace above its viewers, as the
native shells keep it on the session), so it pastes onto any page — and into
any document opened after it. A paste is one step (`pasteContent`): with the
keys at the pointer while it is over a page, with the button (or no pointer
on a page) at the place it was copied from on the first page in view, kept
on that page (the Windows shell's rule). What it added is selected once the
page is read again (the items that read `pending` where it landed: a group,
or one image alone as a click selects it), so a drag moves the whole paste
and it stays one step. Every refusal is the core's sentence.

The text of a copy or a cut goes to the system clipboard too. That write begins
in the press itself, with its text to come (`beginSystemText`), also when the
press has to wait for a value still typed: Safari refuses one begun later. When
the browser refuses it, or has no clipboard to write to, the status line says
that the copy can be pasted only in Vitela.

**Pasting a picture** (`features/paste/`): Ctrl/⌘+V with a screenshot or a
copied image puts it on the page being read. It comes from the browser's
`paste` event, which asks for no permission, while the focus is in the editor
(embedded, only then), never in a text field or behind one of its dialogs;
text on the clipboard is left to the browser. So is text that brings a picture
of itself (cells from Excel, a paragraph from Word): that is not a screenshot. An
image copied from a web page is one, its HTML being only an `<img>`, and so is a
file copied in a file manager, which gives its name, its path or its `file://`
address as text. It is a stamp, as on Linux, and
in this mode a picture of the page, as Insert image makes: a stamp could not be
selected here. The file is checked as a picked one (PNG or JPEG, at most
`MAX_STAMP_BYTES`; anything else, a PDF too, is refused with the same notice; of
several the first PNG or JPEG is taken), the core gives its size and turns it with
the page, and it goes to the middle of what is seen of the page, kept on it, 10 pt
further for each one pasted there before that is still in its place (forgotten on leaving for Organize and coming
back: the next one goes to the middle again; Linux hangs
its corner from the middle of the page, always the same). It is a step of the
edit queue from the key on, its file read inside it: a save, a print or an export
waits for it, an undo pressed after it takes it back (refused, that undo does
nothing), also behind a cut still being read and in Organize; a file that does
not answer in 10 s is refused, as it would hold all of that up; with the viewer gone
(Organize) it still goes in, ahead of what is done there, or is refused there
(`save/outlivingSteps.ts`). It is said and selected, and moves no focus; a stamp
that lands late leaves a selection, a dialog, a drag or a tool taken up meanwhile
as they are. A key held down pastes once.
With a clip held in this mode the latest wins, as far as a browser tells
(`clipStore`): a picture is newer when the clip's own text had been put on the
system clipboard (it took the place of any older picture) or when the window
was left since the copy; otherwise the clip is pasted. So after copying an
image alone, leaving the window and coming back with an older picture still on
the clipboard pastes that picture, and a screenshot taken without the window
losing the focus is not noticed: the status row's Paste always pastes the clip.

**Duplicate** (`useContentDuplicate`, the Linux shell's Ctrl+D): Ctrl/⌘+D
while something is selected (`useDuplicateKey`, shared with the annotations:
in this mode the key is the content's), the icon in the toolbar over a run, an
image or a shape, or the status row's button, which is also a group's. It is
the clipboard's copy and paste over a clip of its own, one undo step: neither
the session's clip nor the system clipboard changes. The copy lands 10 pt
right and down as the page is drawn, kept on the page (`duplicateLanding`;
content already over an edge never jumps more than the step, and a scan that
fills its page is copied right on top), and is selected as a paste is, so
pressing again moves on from it; the status line says "Duplicated 1 item.".
Asked again before the copy is in (or by a click begun before it), with the
pointer down on the content (a drag, a handle, a marquee) or while something
is being typed, it does nothing. A save asked for meanwhile waits for the
copy, and nothing is said once the mode was left. A press on the
pages meanwhile keeps what it selected, and an original being dragged when the
copy lands stays the selection. The key stays the browser's with nothing
selected, in a text field and behind a dialog. The focus stays on a control
outside the pages it was asked from; from a toolbar over the item it goes to
the pages, as with that toolbar's other buttons. The copy asks for text
extraction, which Linux does not ask for a duplicate: the mode itself needs
that permission here, so nothing more is refused. A copied run or shape is
held as a paste (a group of one), so its toolbar shows only once it is
pressed: until then the key and the status row's button go on with it.

**Size, letter spacing and colour** (`useTextLook`, `TextLookControls`; the Linux shell's text
card): with text selected, the mode's block in the tools panel shows its size,
its letter spacing and its colour and changes them, each change one undo step (`setTextStyle`).
They are for the selected run; for every run of a group, whatever else is
among them (what differs reads "Mixed", and the value goes to all of them); or
for all of the paragraph the run is part of, with **Whole paragraph** checked
— Linux selects the whole block with a click, here a click selects one run, so
it is asked for, and nothing can be changed until the paragraph's own look is
read. A change goes on with the same runs until something else is
selected. A size is typed (1 to 1000 points, a comma or a dot) and goes in on
Enter or when the field is left, or goes up and down a point with − and + or
the arrows (steps pressed while a change runs add up and go as one); Escape
takes it back, a wrong one is put back with the reason, and the value the text
already has records nothing. The letter spacing is what is added after each
letter, in points with two decimals: none, or less than that to draw them
together, from -0.2 to 1 times the text size. It is typed and committed as the
size is (its field asks a phone for the whole keyboard, since the one for
numbers may have no minus), and − and + go a tenth of a point at a time, over
zero, and stop where the smallest of the texts does. Text that takes no other
size takes no letter spacing either. Another size leaves it as it is, and what
is typed goes in as size, letter spacing, line spacing. As on Linux, text
spaced out may go over its neighbour or off the page. A justified paragraph
spaced as a whole stays justified in that one step; one line of it spaced
alone is not justified any more, and the paragraph's buttons say so. A press
on − or +, on an alignment or on a palette colour made while another change of
the same text runs is not lost: it goes in behind it (steps add up), and
before a save, an undo or a move asked for next. For that the controls also
stay still, and those of the order under them: the status line is under both,
and the rows of **Whole paragraph** and of its lines are kept while the
paragraph is read again. While anything else runs (a move, a change of order, a
paste, an undo) they are off, and a press does nothing. A press on the page, a
save and leaving the mode
take what is typed first, for the text it was typed for; so do a drag of the
selection and an arrow key, whose move follows it. A colour is one of
the annotations' palette or any other from the browser's own picker, whose
whole drag is one step: it goes in once the picker rests for 300 ms, is left,
or the document is saved, and a palette colour chosen before that takes its
place; an undo asked for before that takes back that very
colour (Ctrl/⌘+Z works with the focus in the picker). A Ctrl/Shift+click or a
marquee with a size still typed gives it to its text and selects what was
there when it was made, found again after the change. Text that grew may be anywhere, over other text too,
so what was selected is selected again by the ids the step answers
(`styledMembers`), never by its place; when they cannot be told, nothing is
selected. The focus stays on the control used. While a run, a paragraph or a
new line is being typed the controls wait and say so, and leaving the editor
commits it as ever; while a copy, a cut or a duplicate is read nothing is
asked. Text the core cannot change (invisible, outlined, drawn by its own
font…) says why under the controls.

**Alignment and line spacing** (`LinesControls`, in the same card): a whole
paragraph of two lines or more — checked as such, or selected line by line —
goes to the left, the centre, the right or both edges, and its lines nearer
or further apart, each change one undo step after which the paragraph is
still the one selected. A line of a paragraph alone shows the controls held,
with a hint to check **Whole paragraph**; text of one line has none. The
pressed buttons are every alignment the core says the lines are at (lines as
wide as each other may be at several), and pressing one of them records
nothing. The spacing is from one baseline to the next, in points with two
decimals, from 0.9 to 2.4 times the text size, typed and stepped as the size
is. Uneven lines show their average, which Enter evens out and leaving the
field does not. Another size scales the spacing and may part lines that were
at the same edge, so while a change is on its way, or in and not read again,
nothing is taken to be there already: an alignment or a spacing asked for
then waits its turn as a step of its own, asks the core how the lines are by
then, and records nothing when they are so. Enter on a spacing left alone
evens the lines by the average they have at that turn; when that cannot be
read, nothing is changed and it says so.
An alignment goes in after what is still typed or picked, each its own step,
and one refused stops nothing: it is put back, and its reason still shown.
Reasons known beforehand stand under the controls (text on a turned page, in
columns, too short to justify…); those known only by trying (other text in
the way, off the page, a spacing out of range) are said in the reader's
language too, by the code the core gives (`textStyleRefusal`,
`textRefusals`), not in its English.

**Copy format** (`useFormatPainter`, `FormatControls`; the Linux shell's
`content_edit/format_painter`): with text selected, the button under its look
copies its format and waits: the next text pressed, on any page, is given it
as one undo step, stays selected, and the button lets go. The format is the
size, the letter spacing, the colour, bold, italic and underline, each only
where it is the same all along the source (`copyTextFormat`,
`giveTextFormat`); the font itself, the alignment and the line spacing are no
part of it, as on Linux. It is copied from what the look's controls are for
(the selected run, all of a selection, or the paragraph with **Whole
paragraph** checked), with what is still typed for it taken first; a wrong
value there copies nothing. It is given to the whole block under the press, a
line or a paragraph, whatever is painted over it. A press where no text is
says so, and one on a text that cannot take it selects that and says why: both
leave it waiting. A text that has the format already records nothing. While it
waits a press drags, gathers, adds and opens nothing, a slip of the mouse
counts where it began, a finger that scrolls does nothing and a double click
is one press. The button again, Escape, an insert, a crop begun, an editor
opened, leaving the mode or another tab let go of it, and it lets go of an
insert and ends a crop; a save, an undo, a change of order, a turn and another
page do not.
Ctrl+Alt+C copies without waiting and Ctrl+Alt+V gives it to all that is
selected, as often as wanted (Control and Option on a Mac; with AltGr the key
is the letter it types). The format is the session's (`formatStore`), so it
goes from one document to another. By keyboard, while it waits, the arrows
select the text before or after, over the pages, and Enter gives it; on Linux
the arrows go on moving the selected text then. The button's tip names both
keys. What is asked for waits its turn behind whatever runs, and a save made
after the press waits for it (`heldFormat`): it is for that text, or that place
of that page as it was read, and is dropped, never given to another, once that
is gone (an undo, a page moved or scrolled out of reach, anything else
selected). Enter after an arrow waits for the text the arrow goes to. An
open editor whose text was not changed is copied from and closed; one that was
says to finish first.

**Order** (`useContentOrder`, `OrderControls`; the Linux shell's
`content_edit/restack`): with anything selected, the mode's block in the tools
panel has Bring to front, Bring forward, Send backward and Send to back, each
one undo step (`restackContent`). Forward is over the next item that overlaps
the selection and backward under the next one, by the core's rule; several
items go together and keep their order among themselves. A way that would
change nothing, or an item that cannot be painted elsewhere (drawn inside a
form object, tagged, clipped by text…), is off (`restackOffer`): its tooltip
and, once pressed, the status line say why, and a reason that holds for all
four is written under them. Where the page cannot say beforehand all four are
offered and the core's answer is said. What was selected is selected again by
the ids the step answers (`restackedMembers`), never by its place: things that
overlap may be in the very same one. Pressed again before the page is read
anew it is another step on the same items, by those ids; after an undo or a
page change in between it is refused and nothing changes. What is
still typed or picked in the panel's fields goes in first; if it is refused the
order changes all the same and the reason is said after it. The look's
controls then wait for the order's step too: it gives the text other ids; and
while a change of the look runs, and those held behind it, the order's buttons
are off. Nothing is asked while text is being
typed, while a copy, a cut or a duplicate is read, while another edit runs or
with the pointer down on the content. The focus stays on the button used, or
goes to the pages when the buttons go with the selection. An item with an
unsaved edit that only the saved file can tell from another says to save and
open the saved file.

The keys are Linux's: Ctrl+] and Ctrl+[, with Shift to the front and to the
back, on every platform; taken only while something is selected, never where
text is typed. ⌘ is left to the browser, whose ⌘[ and ⌘] are Back and Forward
and, with Shift, change tab. They are read by the character typed, so a
keyboard that types brackets with AltGr or Option (Spanish, German) has the
buttons only: the key in their place there is often the plus of the browser's
zoom. Three limits: text moved after it was sent back is on top again, as the
core paints any text it moves; a click still picks the smallest item under it,
whatever the order; and the page's list of items keeps the order it had until
the change is written into the session's file or saved.

**Position and size** (`useItemFrame`, `FrameControls`, `itemFrame`; the Linux
shell's `inspector/frame` and `inspector/center`): between the order and
mirroring, so that what changes where a thing is on the page is together, for
anything selected. X and Y are the top left corner as the page is drawn, from
its top left, turned page or not; several items go by the box around them, and
a leaning image by the box that holds it. All are in points, shown with one
decimal at most and read with a comma or a point. Only one image or one shape
has a width and a height to type; for text and for several items they are
read-only. The top left corner stays, and an image keeps its proportions
unless Keep proportions is off (always, if it leans); a shape does not unless
it is on. Two buttons centre what is selected on the page, several items as
one; centred already, that is said and it is no step.

- A value goes in on Enter and when its field is left; Escape puts it back.
  Typed as it already reads, it is no step. A save, an undo, another control,
  a press on the pages, a drag and the end of the mode take it first, always
  for what was selected as it was typed. The arrows step nothing, as in the
  crop's fields.
- A handle, or a button over the selection or in the panel (Delete, Duplicate,
  Replace, Crop, Copy, Cut, Paste, a colour, an alignment…), pressed with a
  value still typed is not lost: it is held until that has gone in and the
  selection is back, and then done (`useFieldsFirst`, `contentButtons`). A
  handle then does to the box as it is what it did to the one it was taken on.
  A save waits for it; an undo, or another press on the pages, lets it go. One
  is held at a time: the others are off meanwhile, but for a second one of the
  text's look, done right after it (+ pressed twice). “Whole paragraph” stays
  ticked over the move of its line if that is still in the same paragraph; if
  not, what was held for the whole of it is not done to the line alone, and
  that is said. The same goes for a size typed for the text. The browser's own colour picker
  cannot be held: with a place still typed the first press on it only takes that.
- What is no number, would leave nothing on the page, or is no size from 4 (a
  shape: 1) to 14400 pt is put back and said. A side already smaller than that
  may stay as it is, or grow, but not shrink.
- The edits are those of a drag and of a handle, so nothing is new in the core.
  They answer no ids: those stay unless the page had to be written anew, and
  then the items are found where the step put them; if another just like one is
  in the very same place, nothing is selected. The rest is as for the order
  (`useItemSteps`).
- Two limits, both the core's and the same when dragged: a line of text, or the
  same several items, moved again before anything else is done is one undo step
  with the move before it; and text moved is painted on top.
- Unlike Linux, points are the only unit, and a shape may be as small as 1 pt
  (4 there), as with its handles here.

**Mirror and rotate** (`useContentTransform`, `TransformControls`; the Linux
shell's `content_edit/transform` and `turning`): under the position and size, for images
and shapes, one or several, about the middle of the box they cover together.
Mirror horizontally and vertically, Rotate 90° left and right, and a field for
any angle, applied by Enter or its button, each one undo step
(`transformContent`), never folded into another. All are as the page is drawn,
on a turned page too. One image has an angle (`transformOffer`): the field
shows it, and what is typed is where it goes. Mirroring an upright image
vertically makes its angle 180; horizontally it stays 0. A shape, or several items, have
none of their own: there the field is how far to turn, and goes back to 0. It
takes any number of degrees clockwise, with a comma or a point, and shows it
from over -180 to 180 with two decimals at most; what is no number is put back
and said. With text in the selection, or something the page draws more than
once, the controls are off and the reason is under them; that only quarters
can be made of a shape whose outline cannot be measured is said when tried.
The status line is under all these controls, so no sentence in it moves one from
under a finger; while a turn runs the order's buttons are off, and the reverse.
What is selected afterwards, quick presses, when nothing is asked and what an
unsaved edit may need are as for the order: both are `useItemSteps`. Unlike
Linux, leaving the field turns nothing, and there is no handle to turn with
over the page: the field does it for a finger and for the keyboard.

**Crop** (`useContentCrop`, `CropControls`, `CropOverlay`, `cropBox`; the
Linux shell's `content_edit/crop` and `inspector/crop`): under mirroring and
turning, and in the toolbar over the image, for one image alone. The image
shows only the part inside its crop; the rest stays in the file, and the panel
says so, as this is no way to take something out. Crop begins one: the whole
image is seen, what would be hidden shaded, with a handle on each side and
corner and a field for each side in points. Apply (or Enter) writes it as one
undo step (`cropImage`), Cancel (or Escape) leaves everything as it was, and
Remove crop shows the whole image again, a step too. A crop that changes
nothing the fields would show is no step.

- The sides are the image's own as it is seen (`cropOffer`'s `corners`): on a
  turned page, of a turned image and of one that leans, a handle goes along
  the image's edge and Left is what is seen on the left.
- The pixels of a part hidden already come from the core
  (`renderUncropped`), over the page and only inside the image; where the core
  cannot draw them without saving first, only the shade shows how much is
  hidden. An annotation over the image is under that picture meanwhile.
- A handle's target is 44 px. On a small image they move outwards so that none
  is over another, and a side with no room between its corners has none: its
  corners and its field do it. They are for the pointer only.
- What is typed shows at once. What is no length, or would leave less than a
  hundredth of the image in sight, is put back and said when the field is left
  or the crop applied, and then nothing is applied.
- A crop belongs to the image it was begun on. Another selection, another step
  (an undo too), a copy being read, text being typed, an insert or a copied
  format being armed or the end of the mode ends it with nothing written, and a
  drag ends with it; beginning one disarms both. Applied while a pointer is
  down on the page, it stays as it is. While it lasts a press on the image does nothing, and the pages take the arrows and Delete. A
  save takes the page as it is, without a crop that was not applied.
- An image written in the page's own operators, or inside a form object, says
  why it cannot be cropped.

Unlike Linux, whose four fields are always there and write as each is left, a
crop is begun and applied, as it is also dragged.

The toolbar over an item (`ItemToolbar`) always ends on the page: it moves
left when the item is near the right edge, and wraps to a second row on a
phone.

**Shapes (T-263).** A filled shape is hit anywhere inside it, an outline (a
stroked path, a table frame) only within 3 pt of its edges — further in is
its cell, as the native shells decide it. With a shape selected, eight
handles sit on its box and resize it freely (Shift keeps the proportions;
the line width is kept, the core rewrites the coordinates); a rule gets only
the two handles at its ends and stays flat. A drag of its body moves it, the
arrow keys nudge it 1 pt (Shift: 10 pt), Delete or Backspace removes it, and
its toolbar has **Duplicate** and **Delete**. Each edit is one undo step (`movePath`,
`resizePath`, `removePath`; a second move or resize of the same shape folds
into its queued edit, which the save replays once, but is still undone on its
own) and the shape is found again by its box once its page is read anew. While a copy, a cut or a duplicate is running nothing is asked of the selected item (its
toolbar and handles are busy, a double-click opens nothing) and only Delete,
Backspace and the arrows are taken by the pages, doing nothing.

**Snapping and the straight drag** (`snapping.ts`, pure; `dragTravel.ts`). What
is dragged — a run, an image, a shape or a group — goes to the nearest line
within 8 px of the screen at any zoom (12 for a finger), each axis by itself:
any of its edges to any edge of another item or of the page, its centre to
another's or to the page's. The rule is Linux's "Snap to content edges", with
the page and the centres added; as near, an edge goes before a centre. A side
or a corner dragged by a handle goes to edges only, and where the proportions
are kept one side does, if the other then stays within the same reach of the
pointer. Each line is drawn right across the page (`SnapGuides`, hidden from
screen readers) until the pointer is let go. The step has the line's own
place, not the pixel's. **Alt** held lets go of the lines, pressed before or
during the drag (some Linux desktops take an Alt+press to move the window:
there it is pressed after). Linux has no such key but a setting, off until it
is turned on; here it is always on. Ctrl is left alone: on Linux it makes the
drag a copy. **Shift** held keeps a move straight, across or down as the
pointer is further from where it was pressed, decided at each move; the free
way still snaps. A Shift press on what is selected takes it out of the
selection only once it is let go without a drag (Linux takes it out at the
press, so Shift is pressed later there). The arrows and the typed fields never
snap, nor does a drag back where it began. The lines are gathered once, at the
first move, from the read the mode already holds, and looked up in order: with
5,000 items under 10 ms, then 2 µs a move. Only the
pointer begins a drag, never a page that scrolls or is zoomed under it; once
begun, what is dragged stays under the pointer through both. A drag does not
scroll the page by itself. A value still typed for what is dragged goes in
first, a step of its own, and the drop then ends where it was shown (`Place`):
the part of the box on the line is on it, whatever the size typed; a side
dragged by its handle leaves the very box shown, over a place typed. Annotations and form fields do not snap to edges, as on
Linux.

What was moved is selected again by its id where the page was not written anew
(`foundAgain`), as two items of one size can now land in the very same place;
where it was, by place, and nothing is selected if it could be either.

**Only the pages in view and one on each side are parsed** (the Linux shell
froze parsing every page of a 1619-page file), each parse kept by page id,
`paintRevision` and `contentBaseGeneration` and dropped once its page is out
of reach, so memory follows the view, not the document. A parse is also
keyed by the page's rotation (an undone turn keeps the id and the revision)
and its position (an undone reorder, insert or delete moves it), an answer whose position holds another page by the time it lands is dropped
and read again, and at most two reads are in flight: a page a fast scroll
already passed is never asked for.

E2E (`e2e/edit-content.spec.ts`, all three browsers): a run under the
pointer is outlined around the pointer, a press selects it and the status
names its text, nothing is selected as text, Escape lets it go, the menu
item reads checked and Done turns the mode off with the focus on Tools; zoomed out on a 30-page PDF only the pages in view and the next
are parsed and every farther mounted page waits; the scan of the compress
corpus outlines and selects an image; a PDF whose `/P` withholds
modification keeps the item off with the core's sentence as its
description.

E2E (`e2e/edit-text-runs.spec.ts`, all three browsers): retype in place, undo,
redo, save and reopen reads the new text; a double-click opens the editor,
Escape cancels and a press beside it commits; three Shift+Right presses move
30 pt as one step and a drag moves it further, saved where it was left;
Delete removes it and the reopened file has no run there; Bold toggles and
reads back bold after a save; each undone and redone; a PDF that forbids
modification offers no edit at all.

E2E (`e2e/edit-images.spec.ts`, all three browsers): an image moves by the
arrows and by a drag of its body, each nudge and the drag a step of its own
(undone one at a time back to where it was, then redone), saved and reopened
where it was left; a corner handle resizes it in proportion, with Shift
freely, each resize undone alone, saved and reopened in its new box; Delete and the toolbar's
Delete remove it, undone and redone, and the reopened file paints nothing
there; Replace asks the core, then the picker, and the saved file holds the
new picture (its XObject's `/Width`) in the same box; Insert image arms a
click, Escape disarms it, the inserted image is placed at the core's size,
moved before any save, undone and redone, and saved; a PDF that forbids
modification offers no image edit.

E2E (`e2e/edit-text-blocks.spec.ts`, all three browsers): Insert text arms a
click, Escape at the pages disarms and Escape in the box records nothing; the
box hangs from the click at 14 pt, Enter records the line, it is selected
where it landed, undone, redone, saved and read back on reopening; a line not
saved yet is retyped by the run editor and saved as retyped; a two-line
paragraph opens in the paragraph editor from its second line's toolbar,
Enter adds a line and Ctrl+Enter commits, one step that grows a third line a
leading under the second, undone and redone, and the reopened file reads the
three lines back as one paragraph; Shift+Enter opens the editor, Escape
cancels it and a press beside it commits; a run on one line offers no
paragraph editor and a PDF that forbids modification offers no insert.

E2E (`e2e/edit-clipboard.spec.ts`, all three browsers): a marquee from the
margin gathers a line and an image as a group, Ctrl/⌘+C copies it (nothing
to undo), Ctrl/⌘+V with the pointer over page 2 pastes it there and selects
what it added, a drag moves the paste and it is still one step (undone,
redone), and the reopened file has the line and the image on both pages, the
paste where it was dragged; Cut takes an image off page 1 as one step and
Paste puts it at the same place on page 2, in view (two steps, undone and
redone), saved and read back; Shift/Ctrl+click adds and takes out an item,
two Shift+Down move the group 20 pt as one step, Delete removes a marqueed
group as one step, saved and read back; a clip copied in one PDF pastes into
the next one opened, and Ctrl/⌘+V in the search box pastes nothing on the
page.

E2E (`e2e/paste-picture.spec.ts`, all three browsers; the `paste` event is
built in the page): a picture is a stamp in the middle of what is seen, and in
"Edit content" a picture of the page, each selected, one step undone and
redone, and painted by the reopened file; on a page turned 90°; nothing in a
text field or behind the password dialog; a WebP, a damaged PNG and a document
that forbids annotations say why; only the tab on screen gets it; an image
copied in Vitela wins over a picture until the window is left. In Chromium the
order is also checked through the real system clipboard. Pasted and at once
undone, saved or left for Organize, it is taken back, in the file and on the page. `embed.spec.ts` leaves
one pasted in the host page alone.

E2E (`e2e/duplicate-content.spec.ts`, all three browsers): Ctrl/⌘+D copies a
line and the image's button an image, each one step 10 pt right and down
(undone and redone), again on from the copy, and the reopened file has both
copies; the run's, the shape's and the status row's buttons; Ctrl/⌘+V still
pastes what was copied before; on a page turned 90° whose box starts at 9,9
the copy goes right and down as drawn and stays on the page; at 360 px, in
English and Spanish, the toolbar over a paragraph's line fits the screen and
a finger duplicates from it.

E2E (`e2e/content-order.spec.ts`, all three browsers): of two overlapping
images the one in front is sent to the back and the other is seen over it, it
stays selected and the focus on the button, one undo takes it back, redone it
is in the saved file, read back; at an end a button is off and says why; an
image and a line go to the back and forward with the keys, a step each, still
selected; at 360 px, in English and Spanish, a finger reaches the four.

E2E (`e2e/content-frame.spec.ts`, all three browsers): each field moves or
resizes an image with a colour in each corner, the pixels, the outline and the
fields read after each, undone one by one; a value still typed when Save is
pressed is in the saved file, read back; an image is centred both ways, then
with a shape as one; a line of text is moved and centred, not resized; what is
no number or off the page is said and put back; on a turned page, of a turned
image and of one that leans it is as seen; at 360 px, in English and Spanish, a
finger does it. Delete, Duplicate, Cut, Replace, Crop, a handle and a colour
pressed with a value still typed come after it.

E2E (`e2e/content-snap.spec.ts`, all three browsers; the finger in Chromium
only): an image let go near a shape is flush with it on both axes, to a
hundredth of a point in the saved file and as one step; the middle of the page
takes it, and Alt or going on lets it go; Shift goes straight across and down,
and pressed without a drag takes the image out of the selection; a side
dragged by its handle, a page turned 90°, a page scrolled during the drag, and
a finger; with a place or a size typed it lands on the line shown; dropped right
on another image of its size, Delete takes the one that was dropped.

E2E (`e2e/content-transform.spec.ts`, all three browsers): an image with a
colour in each corner is mirrored both ways and turned, the pixels read after
each, still selected, undone one by one and read back from the saved file; it
goes to a typed angle, leaning it is resized only in proportion, and goes back
to 0; a shape is turned by a quarter and by a typed angle; text says why it
cannot be; on pages turned 90° and 270° left, right and clockwise are as
drawn; at 360 px, in English and Spanish, a finger reaches the controls.

E2E (`e2e/content-crop.spec.ts`, all three browsers): an image with a colour in
each corner is cropped by a side, then by a corner with the hidden part seen
again, then shown whole, the pixels read after each and each undone once; the
keyboard alone does it, and the saved file keeps the hidden part for Remove
crop; a crop left unfinished goes with its image; on a page turned 90°, of a
turned image and of one that leans the sides are as seen; a cropped image is
moved, resized, mirrored, turned, duplicated and replaced, its crop kept; at 360 px, in
English and Spanish, a finger does it all (it drags a handle in Chromium only,
the one browser Playwright can send a moving finger to).

E2E (`e2e/copy-format.spec.ts`, all three browsers): a line's size, colour and
letter spacing go to another line, to a whole paragraph and, after a save made
while it waits, to a line of the next page, the panel and the pixels read
after each, still selected, each undone once, and read back from the saved
file; a press where no text is leaves it waiting; Ctrl+Alt+V gives it again;
the button, the arrows and Enter do it without a pointer and Escape lets go;
at 360 px, in English and Spanish, a finger copies and gives it, and the
button never moves.

E2E (`e2e/text-look.spec.ts`, all three browsers): a line takes another size
and two colours, one from the palette and one from the picker, each undone
once, the text still selected and the focus kept, and the reopened file has
them while the line under it is as it was; a whole paragraph as one text;
Ctrl/⌘+Z in the picker takes back the colour just picked; a Ctrl/⌘+click with
a size still typed keeps both lines selected; invisible text says why, and a
wrong size is put back; at 360 px, in English
and Spanish, every control is on the screen and works with a finger. And
`e2e/text-lines.spec.ts`: a paragraph is centred, justified and spaced, each
undone once, and is so in the reopened file; a size typed right before the
alignment is a step of its own; a spacing out of range or off the page and a
turned page say why; the same at 360 px with a finger. And
`e2e/text-letters.spec.ts`: the letters of a line go apart and closer than the
font has them, and those of a justified paragraph apart, each undone once and
in the reopened file; a line of it spaced alone leaves it not justified; the
steps cross zero; one out of range says why; the same at 360 px with a finger.

E2E (`e2e/edit-paths.spec.ts`, all three browsers): a filled box moves by
two Shift+Down and a drag of its body, three steps (undone one at a time
back to where it was, then redone), saved and read back where it was left; a corner resizes it freely, a rule (two handles
only) lengthens from its end and stays flat, both saved and read back;
Delete removes the box and the toolbar the rule, two steps undone and
redone, and the saved file paints neither; on a page turned 90° a box moves
and resizes as drawn and is saved there.

## Organize

`features/organize/`, reached with the **View / Organize** switch in the bar
(every document opens in View; each screen mounts afresh on a switch).

- **Engine:** `applyEdit(handle, edit)` (`move` / `rotate` / `remove` of a run
  of pages, `insertBlank` of one page), `duplicatePages`, `undo`, `redo`. Each answers with the edited `DocumentInfo` plus
  `canUndo`/`canRedo`, and the worker has already run the core's
  `refreshPreview` inside the same request, so no render can land between an
  edit and its refresh. If the refresh fails the step is taken back.
  `useDocument.revise` takes the answer (only for the document still on
  screen, which also gates `markDirty`).
- **Selection** is one contiguous run (`selection.ts`), so every operation is
  one core command and one undo step. Click selects, Shift+click extends.
- **Keyboard:** the grid is a listbox with `aria-activedescendant`. Arrows /
  Home / End move the focus (Shift extends), **Ctrl+Shift+arrow** (Cmd+Shift on
  a Mac) moves the selected pages, Delete/Backspace removes them, Ctrl+Z /
  Ctrl+Shift+Z / Ctrl+Y undo and redo. The toolbar has the same actions.
- **Drag:** pointer events, not HTML5 drag-and-drop; the drop slot comes from
  the grid layout (`dropSlotAt`, in front of the first card whose middle is
  right of the pointer).
- **Virtualized:** only the rows within a viewport of the visible area are
  mounted, so only they render.
- **Thumbnails** (`thumbnailCache.ts`) are kept by the core's `PageId` + turn
  + DPI, never by position: a move or a deletion renders nothing again, a
  rotation changes the key, an undo finds the old bitmap. No new render starts
  while an edit is in flight (the UI's page order is stale until it answers).
- **Permission:** `documentAssemblyAllowed` (the core's rule) is known at open;
  without it the screen shows why and every edit is off. The core refuses
  anyway (`EditNotPermitted`), and that refusal blocks the screen too.
- **Pages / Documents** (switch in the toolbar): the Documents view shows one
  card per block — a contiguous run of pages from one PDF, as the core derives
  it (`DocumentInfo.blocks`, `derive_blocks`) — named after its file ("Part n"
  when a PDF is split). The grid, drag, keyboard and selection are the same
  code over *units* (`units.ts`): a run of blocks is a run of pages, so moving,
  rotating or deleting a block is the same single page command and undo step.
  Switching views keeps the same pages selected.
- **Add PDFs** (picker, several files, or files dropped on the screen):
  `useImport` prepares each file in turn (`prepareImport`), asks a locked one
  for its own password with the same dialog as opening ("…to add its pages"),
  then adds the whole pick after the last page with one `importPrepared` —
  one undo step. A cancelled password, a refused file or leaving the screen
  abandons the pick and discards what was prepared. A drop on Organize is
  claimed (`preventDefault`), so the workspace's window-wide drop opens
  nothing. The file names live on the open document (`sourceNames`, by the
  block source id the import reported); the engine never sees them.
- **Import permission:** `DocumentInfo.importRefusal` (the core's
  `import_refusal`: modify-contents and assembly permissions, and whether the
  encryption survives the rewrite) turns Add PDFs off with the reason as its
  tooltip; the core asks again on `importPrepared`.
- **Add blank page** (menu button in the toolbar: **Portrait A4** / **Landscape
  A4**, the two pages every native shell offers): one `insertBlank` edit — the
  core's `Command::insert_blank_page`, so the document mints the new page's
  id — placed after the selected pages (after the last page of the selected
  blocks in the Documents view, where it shows as a "Blank pages" block), or
  at the end when nothing is selected; then the new card is selected. One undo
  step. It is an assembly edit that changes the page structure, so the core's
  gate is the one Move and Delete ask (`check_edit`: the assembly permission,
  then whether the encryption survives the full rewrite); without the
  permission the button is off and never opens.
- **Duplicate** (toolbar button, beside Rotate and Delete): a copy of the
  selected pages right after them, in their order, as one undo step; the
  copies are then selected. In the Documents view it copies the selected
  blocks, and each new block carries the name of the file its pages are from
  (`BlockSource.copyOf`).
  `engine.duplicatePages` → `pdf-wasm`'s `model/duplicate.rs`, by the route
  of the Linux shell's Duplicate page: the pages are *imported* from a copy
  of this same document (`ImportPages`), so each has an id, and a thumbnail,
  of its own. While nothing on any page is unsaved, a page of an added PDF is
  imported again from that PDF instead, and a blank page is another blank
  page. Copies of this document that no page, undo or redo needs any more are
  let go at the next duplicate.
  - **Unsaved edits go too.** Linux copies the page as last saved and asks to
    save first while an edit on a page is waiting. The web copies from what
    Save would write (made in memory, and reused until something on a page
    changes), so annotations, form values and content edits are on the copy.
    A **protected** document refuses (`UnsavedPageEdits`) until it is saved
    **and the saved file is opened**: reading its encrypted save back needs
    passwords the model does not keep, and a save by itself leaves the edits
    waiting, so it would refuse again.
  - **Refused**, with the reason and nothing changed: a page with a digital
    signature, an XFA form or layers. The permission is the one Move and
    Delete ask, and a signed document warns at Save as after any page edit.
  - **Said in the status line** when the copy cannot be identical: its links
    to other pages do nothing (also to pages duplicated with it: a save
    copies pages in one by one, as for Add PDFs), its accessibility tags stay behind, its form
    fields are fields of their own with new names (`name-imported`: two
    fields of one name would share one value).
  - **Until it is saved and reopened** a copy is like a page of Add PDFs: its
    annotations are drawn and its comments listed, but they and its form
    fields cannot be edited, and an item of page content already edited once
    asks for a save before some further edits, as after any import.
- E2E (`e2e/duplicate-page.spec.ts`): a page the file highlights (order,
  thumbnail, saved file, one undo), an unsaved watermark on the copy, the
  refusal of a signed page, and the button at 360 px in Spanish.
- **Extract** and **Split** (toolbar buttons; `features/extract/`): page
  tools that write **new files** and change nothing about the open document,
  so the assembly permission does not hold them back; like Undo, they are off
  while an Organize edit is in flight. Organize's edit queue is now one Save
  waits for (so do Compress, Protect, Export, Extract and Split), and both
  read the page count as of the last landed edit, not the click's.
  Their gates are the native shells', asked as the dialog opens
  (`extractionRefusal`: the copy/extract bit `/P` 5, then whether the
  encryption survives the full rewrite — a PDF opened with only its user
  password cannot); a refused document says why and offers only Cancel.
  **Extract** opens on the selection (`"2-3"`) in a "Pages to extract" field
  read by the core's grammar (`parsePageSelection`), and downloads
  `<name>-extract.pdf` (Android's and Windows' name). **Split** asks "Split
  after page" (`3,7`, the one mode every native shell has), plans with the
  core (`planSplit`: the parts and their names, `<name>-part1.pdf`…, the same
  on every shell; a one-page document is refused up front) and delivers one
  download per part, in order, as Export images does (**Cancel split** while
  it runs; the part in hand still goes out). The engine is asked for at
  most one part ahead of the one being written, so a cancel stops the work as
  well as the downloads and no more than two parts are held in memory (an
  edit made while a split runs reaches the parts asked for after it). Both wait for the queued edits, so unsaved edits are in the
  files; a protected source gives protected files, and a signed one files
  whose signature no longer verifies (the status line says so). The natives
  write into a folder with one overwrite prompt; a download overwrites
  nothing, so there is none. **Blocked downloads:** as for Export images
  (below), a browser may ask once, or refuse, to download several files; if
  fewer parts arrived than "Split into n PDFs." says, allow multiple
  downloads for the site and split again. The buttons sit in Organize, with
  the other page tools, not in the workspace bar: two more bar buttons
  wrapped the bar onto another row in narrow embeds (the embed host's
  oversized buttons), taking height from the pages; their status lines and
  Cancel split do sit in the bar, so they survive a switch to View.
  E2E (`e2e/extract-split.spec.ts`, all three browsers): pages 2-3 of a
  five-page PDF → `five-extract.pdf` with exactly those two pages (by their
  `/MediaBox` widths), which opens with 2 pages; the selection fills the
  dialog and a pending deletion is in the file, still unsaved; a split after
  2 and 4 → `five-part1..3.pdf` with 2, 2 and 1 pages; a cut after the last
  page refused in the dialog with nothing downloaded; a PDF that withholds
  extraction refused in both dialogs; the Split dialog fits a 390 px phone.

## Languages (T-271)

The app and the editor speak English and Spanish, as the Linux and Android
shells do (their wording is reused: `apps/linux-gtk/locales/es.ftl`).

**Detection.** `main.tsx` reads `navigator.languages` once at load
(`detectLocale` from `@vitela/viewer`): the first preferred language Vitela
has wins, `es` and every `es-*` being Spanish; with none, English. It sets
`<html lang>` and hands the locale to `App`, which provides it to its own
messages and to the editor (`LocaleProvider`). There is no in-app switch; the
browser's language setting is the switch. An embedding page can force one
with the editor's `locale` option (`packages/vitela-viewer/README.md`). The
PWA manifest stays English.

**Catalogs.** Messages are TypeScript, bundled with the code: nothing is
fetched at run time, so the CSP and the service worker's precache need no
change. One file per feature, English source and Spanish translation side
by side:

- the editor's: `packages/vitela-viewer/src/i18n/messages/<feature>.ts`,
  merged by `src/i18n/catalog.ts`;
- the app's (landing, tool pages, header, footer, update banner):
  `apps/web/src/i18n/messages/<part>.ts`, merged by `src/i18n/catalog.ts`.

Keys are flat and carry the file's prefix (`save.failed`). A message is a
string with `{param}` holes, or a plural `{ one, other }` chosen by the
`count` param:

```ts
export const en = {
  'save.failed': 'Could not save {name}: {reason}',
  'save.pages': { one: '{count} page', other: '{count} pages' },
} as const;
export const es: Translation<typeof en> = {
  'save.failed': 'No se pudo guardar {name}: {reason}',
  'save.pages': { one: '{count} página', other: '{count} páginas' },
};
```

**Adding a string.** Add it to `en` and `es` of the feature's file, then read
it with `const t = useT()` (editor) or `useAppT()` (app): `t('save.failed',
{ name, reason })`. The key and the params are type-checked against the
English text, and `es` must have exactly `en`'s keys or it does not compile;
`catalog.test.ts` also checks every Spanish message uses the same params.
Helpers outside React take the translator as a `t: ViewerT` argument. A
message from the core goes in as a param, untranslated. Prefer one whole
sentence per variant over gluing translated fragments.

**Adding a language.** Add its code to `Locale` and `LOCALES`
(`packages/vitela-viewer/src/i18n/locale.ts`) and an export next to `es` in
every message file; the `Catalogs` type then asks for it everywhere.

**Width.** Spanish runs about 15% longer. The viewer's toolbar rows at 1280 px
had no spare width, so Undo and Redo there are icons with a tooltip and the
annotation place status reserves 14ch; `e2e/i18n-es.spec.ts` checks the
Spanish rows hold. Playwright pins `locale: 'en-US'` for every other spec,
which find elements by their English names.

## Zero-network

`e2e/zero-network.spec.ts` is the web counterpart of `tools/zero-network-guard`.
After the app reports the engine ready, any request fails the test, including
requests from the worker (it opens, renders and saves — a Blob download is not a request). The test also checks that it can see the worker's own
`pdfium.wasm` fetch during load, so in every browser it is shown to be able to
see what it guards.

## Installable and offline (PWA)

A production build (`npm run build`) is an installable app that works offline
after its first load. `npm run dev` and Vitest never register the service
worker, so they always run the code on disk.

- **Manifest:** `scripts/pwaPlugin.ts` writes `dist/manifest.webmanifest`
  (`src/features/pwa/manifest.ts`: name Vitela, `start_url` and `scope` `/`,
  `display: standalone`, theme `#1b2a57` = `--accent`, background `#ffffff`)
  and copies its icons into `dist/icons/` from the repo: the brand mark
  (`assets/brand/vitela-app-mark.svg`), the macOS 512 px app icon and the
  Play Store icon as the maskable one. `index.html` gets the manifest link,
  `theme-color`, the icon and `apple-touch-icon` at build time.
- **Service worker:** after the build has written every file, the plugin
  lists `dist/` (`src/features/pwa/precache.ts`: `index.html` as `/`, the
  hashed JS/CSS, the engine worker, both WASM modules, icons and manifest;
  never `sw.js`, `_headers`, `_redirects`, `404.html`, the other static
  pages, `robots.txt`, `sitemap.xml`, source maps or a `.pdf`), names the cache after a SHA-256 of those files' names and bytes,
  and bundles `src/features/pwa/sw.ts` into `dist/sw.js` with both baked in.
  Install precaches everything (~9 MB); activate deletes older builds'
  caches. A navigation to one of the app's routes (home and every tool route,
  unprefixed or under `/es/` or `/en/`, as `resolveRoute` resolves them)
  gets the cached app shell, a precached asset its cached copy, and on a miss
  the network refills the cache (`src/features/pwa/swRules.ts`). Any other
  path goes to the network, so the host still answers it with `404.html`;
  other origins, non-GETs and anything the build did not write are never
  touched either. Hand-written, no Workbox: one precache list, no runtime
  routes, no new dependency. The page registers it after the window's `load`.
- **Updates:** a new deploy is a new `sw.js` (served `Cache-Control:
  no-cache`, `public/_headers`) with a new cache. It installs in the
  background and waits; the page shows "A new version of Vitela is ready."
  with **Reload** (`src/features/pwa/updates.ts`, `UpdateBanner.tsx`).
  Nothing reloads on its own, and while the open document has unsaved changes
  (`DocumentWorkspace`'s `onDirtyChange`) Reload is disabled and the switch
  is refused. The hold counts across tabs: on Reload the waiting worker asks
  every open tab of the app (a `MessageChannel` question each tab answers)
  and refuses to take over while any of them has unsaved changes — or does
  not answer within 2 s — since taking over switches every tab and deletes
  the old build's cache. The refused tab says "Another Vitela tab has unsaved
  changes" and Reload asks again. The banner never strands: once a new build
  controls the page (its own take-over or another tab's) Reload just
  reloads, a waiting build that is replaced takes the banner with it, and a
  take-over dropped because this tab had unsaved changes reloads once they
  are saved. Closing every tab also lets the new build take over.
- **Privacy:** the cache holds only the app's own files. A PDF is opened from
  the disk and never fetched over HTTP, so it never passes through the
  service worker and is never cached. The only document bytes the app ever
  stores are crash-recovery copies of unsaved work, in IndexedDB, never in
  the cache (see "Recover unsaved work").
  The precache download right after the first load fetches the app's own
  files from its own origin — no user data.
- **Tests:** Vitest for the precache list, the version, the request rules,
  the manifest, the update gating and the banner. `e2e/pwa.spec.ts` (the
  only spec that allows service workers, see `playwright.config.ts`) loads
  the app, waits for the precache, goes offline, proves the worker's own
  requests fail (a precached file it no longer holds; not in Firefox, whose
  offline mode answers them from the HTTP cache), reloads, opens a fixture
  and paints it, opens `/organize`, checks no PDF was cached, and that an
  unrouted path is not the shell; it also checks the manifest, its icons and
  `sw.js` are served.

## Opening PDFs from the OS (T-266)

The installed app is offered for PDFs by the OS ("Open with", or the default
once chosen). Chromium only; Firefox and WebKit install no file handlers.

- **Manifest:** `file_handlers: [{ action: '/', accept: { 'application/pdf':
  ['.pdf'] } }]` and `launch_handler: { client_mode: ['focus-existing',
  'auto'] }` (`src/features/pwa/manifest.ts`): a launch goes to the window
  already open, as a new tab there (T-276, below).
- **Launch queue:** `main.tsx` sets the one `launchQueue` consumer at startup,
  where the browser has one (`src/features/launch/launchQueue.ts`,
  feature-detected). It reads the launched `FileSystemFileHandle`s and keeps
  every launch's files, in the order the launches came, until the engine is
  ready; `App` then opens it through
  the workspace handle (`WorkspaceHandle.open(file, fileHandle)`, exported by
  `@vitela/viewer`), the same open a picked file goes through — with its
  handle, so Save writes back over the launched file. Several files launched
  together open one document tab each (T-274): every PDF, in the order the
  OS listed them; with no PDF among them, the first file (the engine then
  says why it is not a PDF). A handle that cannot be
  read is skipped; one without `createWritable` opens with Save downloading.
  A launch with nothing readable (every file unreadable, or a folder) is not
  dropped: it opens as a source whose read fails with that error, so the
  page shows the usual "Could not open <name>: <why>".
- **Changed on disk:** each launched file is read once, when the launch
  arrives, and its stamp (modified time and size) is taken from that same
  `File` snapshot. `App` passes it on as `WorkspaceHandle.open(file,
  fileHandle, stamp)`, and `@vitela/viewer` uses it as the baseline instead
  of re-reading the disk at open, so a change made while the engine loaded
  is caught by Save's changed-on-disk check rather than written over. A
  picked file has no such gap and is still stamped when it opens.
- **Unsaved edits:** the app has no "discard changes?" step when another file
  is picked or dropped over an edited one. A launch never replaces a
  document: only the empty home tab takes it in place, any other opens a
  new tab (T-274's rule).
- **CSP:** nothing new — the consumer is the app's own bundled script.
- **Tests:** `launchQueue.test.ts` (fake queue and handles: detection, one
  consumer, the handle kept or dropped, the stamp of the snapshot read, the
  first PDF of several, unreadable files skipped, a launch with nothing
  readable or a folder offered as a failing open, later launches queued in
  arrival order, handed over once). `App.test.tsx`: a launched file opens only once the
  engine is ready; an unreadable launch shows the open error; the launch's
  stamp reaches Save (a later change asks first).
  `@vitela/viewer`: `useDocument.test.tsx` and `DocumentWorkspace.test.tsx`
  pin the host-given stamp as the baseline.
  `e2e/launch.spec.ts`: the served manifest has both entries (3 browsers);
  in Chromium a fake `window.launchQueue` (an init script, `e2e/launch.ts`)
  is handed real origin-private-file-system handles for a text file and a
  PDF together — the PDF opens and Save says "Saved over" it, with no
  download; a launched folder says "Could not open". Skipped in Firefox and
  WebKit, which have no launch queue.

### Launches into the open window (T-276)

With the app installed in Chromium, opening a PDF from the OS while Vitela is
already open no longer opens a second window: `client_mode: 'focus-existing'`
focuses the open window and hands the launch to its `launchQueue` consumer,
which Chromium calls again for every launch for as long as the window lives
(not only at startup). Each launch's files join the queue behind any not yet
opened, in arrival order (a launch read quickly still waits for the one
before it), and each opens through `DocumentTabs.open` as any other open
does: a file already open focuses its tab (T-274's `isSameEntry` check), the
empty home tab takes the first one, every other opens a new tab with its own
history entry (T-273) and its own autosave copy (T-275); passwords are asked
in that tab as for a picked file. While a modal dialog is open (a password
prompt, the discard question, any editor dialog: `dialog[open]` or
`[aria-modal="true"]`, watched by a `MutationObserver` in
`src/features/launch/dialogs.ts`), `App` leaves the launch queued and opens
it once the dialog closes, so no tab appears behind a question that belongs
to the tab on screen. The browser's print dialog needs nothing: it blocks the
page's script, launches included, until it closes. Browsers that know
`launch_handler` but not `focus-existing` fall back to `auto`; those without
`launch_handler` (and Chromium before it) keep opening a new window per
launch, which then opens its file in its own first tab as before.
Tests: `launchQueue.test.ts` (repeated launches, arrival order, a file
launched again is offered again), `dialogs.test.ts`, `App.test.tsx` (a later
launch opens a new tab, a launched file already open focuses its tab, a
launch during the discard dialog opens once it is answered), and
`e2e/launch.spec.ts` in Chromium (two successive launches into one page make
two tabs; a launch during the discard dialog waits for it; the manifest's
`launch_handler`).

## Recent documents (T-272)

The home page lists the PDFs recently opened in this browser, newest first,
between the hero and the tools; a click opens one again. Hidden while the
list is empty, and never on a tool page.

- **Storage:** the origin's IndexedDB (database `vitela`, store `recent`, the
  whole list under one key; `src/features/recent/indexedDbStorage.ts`). Each
  entry keeps the file's `FileSystemFileHandle` (IndexedDB structured-clones
  it), its name, size and modified time, the page count, and when it was
  opened. **No file bytes, no thumbnail, no path**: a handle is an opaque
  reference the browser resolves. Nothing is sent anywhere; the list is
  this browser profile's, on this device.
- **What is listed:** a document that opened with a file handle — Chromium's
  file picker, a drop (`getAsFileSystemHandle`), or an OS launch (T-266).
  `@vitela/viewer` reports each open through `DocumentWorkspace`'s
  `onOpened({ name, pageCount, fileHandle })` (the one hook the feature
  needs there); `App` keeps it when the handle is a real file handle. Up to
  12 entries (`RECENT_CAP`); the same file again (`isSameEntry`, else name +
  size) moves to the top with its new details. Changes run one at a time,
  each from what is stored then, so two windows do not drop each other's.
  If IndexedDB fails, the list works in memory for that page.
- **Opening again:** in the click (the permission prompt needs the user's
  gesture), `queryPermission({ mode: 'readwrite' })`, then
  `requestPermission` if it is not granted; then the file opens through the
  same `WorkspaceHandle.open(file, handle, stamp)` a launch uses: passwords,
  Save writing back over the file, and the stamp of the snapshot read as
  the changed-on-disk baseline. A file changed since it was listed simply
  opens as it is now. A file that is gone (`NotFoundError`), refused, or
  unreadable says so on its row, where × removes it.
- **Remove and clear:** × ("Remove from Recent") and "Clear Recent" take
  entries off Vitela's list only; the files are never touched (the native
  shells' rule).
- **Per browser:** Chromium only (`recentsSupported`: `showOpenFilePicker`
  and IndexedDB). Firefox and WebKit hand out no file handles, so nothing
  could be opened again without the user picking it: they keep no list and
  show no section, rather than entries that would only open a picker.
- **Privacy:** private windows keep IndexedDB for that session only. The
  embeddable viewer (`@vitela/viewer`) has no Recent list; a host decides
  for itself with `onOpened`.
- **Tests:** `recents.test.ts` (newest first, dedupe by handle or name+size,
  cap, remove, clear, subscribers, serialized changes, another window's
  changes, failing storage), `reopen.test.ts` (granted, prompt then
  granted, refused, gone, unreadable; the browser support check),
  `RecentDocuments.test.tsx` (rows, reopen with handle and stamp, problem
  messages, remove, clear, disabled while the engine loads, Spanish),
  `App.test.tsx` (a launched handle is remembered with size, time and page
  count; a handle-less open is not; a row opens the document; no list on a
  tool page), `@vitela/viewer`'s `DocumentWorkspace.test.tsx` (`onOpened`
  once per document). `e2e/recent.spec.ts`: in Chromium, launched files
  (real origin-private-file-system handles) are listed after a reload,
  newest first; one reopens and Save writes over it with no download; a
  deleted file says so and is removed; Clear empties the list for good and
  the files remain; a picked file (a stand-in `showOpenFilePicker`) is
  listed; Spanish title and row. Firefox and WebKit: no list after opening.

## Recover unsaved work (T-275)

The web twin of Linux's autosave and crash recovery
(`apps/linux-gtk/src/app/recovery/`). While a document tab has unsaved
edits, a copy of what Save would write is kept on this device; a crash, a
closed browser, or a page closed past the "Leave site?" warning leaves it,
and the next start offers it back on the home page.

- **When a copy is written** (`src/features/recovery/scheduler.ts`): 2 s
  after the tab's last edit (`DocumentWorkspace`'s `onEdit`: every edit,
  undo or redo), never more than 15 s after the first edit not yet copied
  while edits keep coming, and at once when the page is hidden
  (`visibilitychange` to hidden) or goes away (`pagehide`). One write per
  tab at a time: an edit made while one runs is not lost, the tab writes
  once more after it.
- **What is written** (`autosave.ts`): `WorkspaceHandle.snapshot()` settles
  the queued edits, then asks the core `holdsEncryptedContent` and only
  then `saveToBytes`; the bytes come over from the engine's worker by
  transfer, not copied. With them: the name, page count, time, the file
  handle Save writes over (Chromium; IndexedDB structured-clones it) and
  the file's stamp as opened, so the recovered document still saves over
  the original and still notices a change made on disk since. A signed
  document whose copy had to break a signature is kept with that said, and
  the recovered document asks before Save writes over the signed file. The
  undo history is not kept (the core has no serialization of it): a
  recovered document starts a fresh one, as on Linux.
- **Never an encrypted document:** a copy is stored decrypted, somewhere
  the user never chose, so a tab that holds anything from an encrypted PDF
  — the document itself (opened with a password, or restricting without
  one), pages imported from one, or content pasted from one (an undone
  paste counts while a redo can bring it back) — is never copied, and any
  copy it had is deleted. The rule is the core's
  (`pdf_save::checkpoint::holds_encrypted_content`, exposed by `pdf-wasm`
  and `@vitela/core` as `holdsEncryptedContent`), the one Linux and
  `pdf-ffi` use.
- **When a copy goes:** the tab is saved over its file (the "Unsaved
  changes." flag clears), closed (Discard included), or its document has
  nothing unsaved left. A save that downloads leaves the document unsaved,
  as it always has, so its copy stays until the tab is closed. A copy
  written while its tab was being closed is deleted when it lands.
- **Storage** (`indexedDbRecovery.ts`): the origin's IndexedDB, database
  `vitela-recovery`, one store for the details and one for the bytes,
  written in one transaction; an open that does not answer within 10
  seconds fails like any other storage failure and is tried again on the
  next use. Not the origin private file system: writing
  there from the page needs `createWritable`, which WebKit shipped only
  recently, and the details and handle would still need IndexedDB, in a
  second store a crash could leave out of step. At most 8 copies and
  200 MB together (`RECOVERY_LIMITS`): the oldest give way, never the one
  just written. A write the browser refuses for want of space
  (`QuotaExceededError`) is said under the tab strip, and editing carries
  on; so is any other storage failure. `navigator.storage.persist()` is
  not asked for: a copy matters for minutes, and Firefox would prompt for
  it.
- **Which copies are offered** (`liveness.ts`): each window is a session
  holding a Web Lock (`navigator.locks`, `vitela-recovery-session:<id>`)
  for as long as it lives; every copy carries its window's session. The
  home page lists only copies whose session holds no lock (`locks.query()`):
  the browser releases a lock when its page goes, crashed or closed, so a
  copy another open window is still keeping is never offered. Chosen over
  a BroadcastChannel ping, which needs a timeout and can call a throttled
  background window dead. Without Web Locks or IndexedDB autosave stays off
  (`startRecovery.ts`); every supported engine has both.
- **Recover and Discard** (`RecoverySection.tsx`): above Recent on the home
  page, one row per copy (name, pages, when it was saved), newest first,
  read once per visit. Nothing opens without the user's click. Recover
  first claims the copy for this window (another window starting now no
  longer offers it), then opens it in a tab of its own — never folded into
  a tab that has its file open — with "Unsaved changes." already set; the
  tab carries on in that copy, so a later crash keeps the new edits. A copy
  that did not open stays, offered at the next start. Discard deletes it.
- **Per browser:** all three engines, and private windows (their IndexedDB
  lasts for the window's session only, so nothing outlives the private
  session). Save over the original after a recovery needs a file handle,
  so Chromium only; elsewhere Save downloads, as it does for any document.
- **Zero-network:** the copies never leave the device; nothing is sent.
- **Tests:** Vitest — `scheduler.test.ts` (debounce, max wait, per-tab
  timers, skip while writing then once more, failure, flush on hide,
  cancel), `recoveryStore.test.ts` (write, replace, list, delete, owner,
  quota, caps, the orphans filter), `liveness.test.ts`,
  `autosave.test.ts` (meta, one copy per tab, the encrypted refusal,
  clean/busy, forget, forget during a write, caps, quota and failure
  status, adopt, the offers: list, claim, discard; flush on
  `visibilitychange`/`pagehide`), `startRecovery.test.ts`,
  `RecoverySection.test.tsx` (rows, Recover only on click, claimed by
  another window, unreadable, Discard, Spanish), `App.test.tsx` (copy kept
  and deleted on Discard; none for encrypted content; offered and
  recovered dirty), `@vitela/viewer`'s `DocumentWorkspace.test.tsx`
  (`snapshot`, recovered open) and `useSave.test.tsx`, and `pdf-wasm`'s
  `holds_encrypted_content` tests. `e2e/recovery.spec.ts`, all three
  browsers: edit, wait for the copy, close the page without saving, open
  the app again, Recover, the edit is there and unsaved, Discard deletes
  the copy; an encrypted document's edit leaves no copy, even on
  `pagehide`; a live window's copy is not offered until it closes; Spanish
  section. Chromium: a launched file's recovered copy saves over the file,
  with no download, and its copy goes.

## Unsaved-changes warning on close (T-267)

While the open document has unsaved edits, closing or reloading the tab
shows the browser's own "Leave site?" warning
(`src/features/unload/unloadWarning.ts`). The `beforeunload` listener
(`preventDefault` plus `returnValue`) is added when `DocumentWorkspace`'s
`onDirtyChange` reports edits and removed when it reports none, so a clean
page keeps its back/forward cache. `App` gives the same `onDirtyChange` to
the warning and to the update hold, in that order: releasing the hold can
reload into a new build at once, and by then the warning is already gone.
The update's Reload refuses while the document is dirty, so the reload it
does never asks. Saving to a download
leaves the document dirty (the edits are not where it lives), so the warning
stays; saving over the opened file, or closing its tab (Discard), ends it.
With document tabs (T-274) the page is dirty while ANY tab is, the ones in
the background included: the warning and the update hold read every tab.

- **Tests:** `unloadWarning.test.ts` (no listener while clean, the warning
  while dirty, removed once clean, added once) and `App.test.tsx` (an edit
  turns the warning on; going clean drops it before the hold is released).
  `e2e/unload.spec.ts` (3 browsers): no warning on a clean reload or close;
  after an edit a reload asks (`beforeunload`) and leaving drops the edits; a
  close asks and staying keeps them; a fresh document stops asking; in
  Chromium, saving over a launched file's handle stops it. Playwright's
  WebKit never closes a page on `close({ runBeforeUnload: true })` when
  nothing asks, so there the clean case is checked by reloading.

## Back button and history (T-273)

Opening a document (picked, dropped, launched by the OS, reopened from Recent) swaps the
page's intro for the editor in place, so it used to leave no history entry
and the browser's Back left Vitela. `src/features/history/documentHistory.ts`
now gives each opened document one entry; `DocumentTabs` (T-274) wires it
to the document tabs (the active tab's key is the entry's id; closing that
tab is what Back does).

- **URL:** the same page plus `#document` (`/#document`, `/edit#document`).
  A path was ruled out: every app path is already a page (`/edit` is a
  tool), and Cloudflare Pages (a static page per route), `vite preview` and the
  service worker's navigation fallback all route on the path alone, so a
  hash needs no new route and works offline.
- **State:** `{ vitela: 'document', id, load }`: `id` is the workspace's
  generation for the document, `load` tells this page load's entries from an
  earlier one's (ids restart at every load). With document tabs (T-274) the
  id is the active tab's and all tabs share the one entry: see "Document
  tabs" below.
- **Back** closes the document and shows the page it was opened from (home
  or the tool page). With unsaved edits (the same `onDirtyChange` the unload
  warning and the update hold use; `beforeunload` never fires on a history
  traversal) the entry is pushed again, so the page stays on it, and
  `DiscardDialog` asks "Discard changes?": Keep editing (focused; Escape)
  keeps the document; Discard closes it and goes back off the entry. The
  dialog is the editor's `WarningDialog` (modal `<dialog>`, focus kept in).
- **Forward** onto a closed document's entry has nothing to show (the bytes
  are not kept): the page steps back off it, so Forward does nothing.
- **Reload** of a document URL loads the page it was opened from: at startup
  (`main.tsx`, before the first render) a document entry or `#document`
  hash is replaced by the plain page URL.
- **The header's Vitela link**, with a document open, takes the same path:
  asks first when dirty, closes, goes back off the entry, then goes to `/`
  once the document is clean (so the unload warning never asks as well).
  Modified clicks (new tab or window) stay the browser's.
- **Embedded viewer:** `@vitela/viewer` never touches its host page's
  history; it only reports `onDocumentChange` and offers `close()`.

- **Tests:** `documentHistory.test.ts` (a fake session history: open pushes,
  another document replaces, Back closes, dirty re-pushes and asks, Keep,
  Discard, Forward, reload fallback, entries from an earlier load, the
  header's way home), `App.test.tsx` (jsdom's history: Back home, the
  question with Keep/Discard/Escape, Spanish, the header link), and the
  viewer's `DocumentWorkspace.test.tsx` (`onDocumentChange`, `close()`, no
  history calls). `e2e/history.spec.ts` (3 browsers): Back from a picked and
  a dropped document lands on the home page of the app's origin, Back from
  `/organize` lands there, an edit makes Back ask (Keep editing keeps the
  edit, then Discard goes home; Escape keeps editing), Forward does not
  reopen, a reload of `#document` shows home, the Vitela link asks too, and
  the question in Spanish.

## Document tabs (T-274)

Several PDFs open at once in one Vitela window, one tab each, as in the
native apps (`apps/linux-gtk/src/app/tabs/`). `src/features/tabs/`:
`tabs.ts` (the model: order, active tab, each tab's file, document and
unsaved flag; no React), `fileIdentity.ts` (which file a tab holds),
`tabKeys.ts`, `TabStrip.tsx` (presentational) and `DocumentTabs.tsx` (the
container `App` renders in place of the one `DocumentWorkspace` it had).

- **Rules** (the native apps'): the first PDF opens in the home page's own
  tab; every later one (picked, dropped, "+", a Recent entry, an OS launch)
  opens in a new tab, last in the strip, made active. Closing the active tab
  hands over to its right-hand neighbour (the left one when it was last);
  closing the last one shows the home page again. Keys are never reused.
- **Same file:** opening a file that is already open focuses its tab. With
  handles (Chromium's picker, drop, launch, Recent),
  `FileSystemHandle.isSameEntry` decides: a file saved over since is still
  the one open, a copy elsewhere with the same name is not. Without handles
  (Firefox, WebKit) it is the same name, size and modified time.
- **A tab:** the name (ellipsized, full name in its tooltip), "•" when it
  has unsaved edits (its accessible name says so), a close button (out of
  the tab order; Delete closes the focused tab), middle click closes. Closing
  a tab with unsaved edits activates it and asks "Discard changes?" (the
  T-273 dialog, body "Closing it will discard them."). "+" ("Open another
  PDF") shows the active workspace's picker (`WorkspaceHandle.pick()`). An
  open that fails or whose password prompt is cancelled closes the tab made
  for it and goes back to the tab it came from; a failure is said beside the
  strip ("Could not open <name>: <why>").
- **Keys:** the native apps' Ctrl+Tab / Ctrl+Shift+Tab and Ctrl+Page Down /
  Ctrl+Page Up are taken where the browser hands them over: the installed
  app's window. In a browser tab Chromium, Firefox and Safari keep them for
  their own tabs and never pass them to the page, so **Alt+Page Down / Alt+Page
  Up** do the same and work everywhere. ← → Home End move along the focused
  strip. Ctrl+W stays the browser's (it closes the browser tab; Back closes
  the document tab). No switch while a dialog is open.
- **Layout:** the strip is a row of its own between the site header and the
  editor's bar (at 1280 px the editor's toolbars have no width to spare). It
  shows only with **two documents or more**: one document has nothing to
  switch to, and keeps every row of height it had (the editor and its specs
  are laid out exactly as before tabs). On a phone the strip is the same
  row, scrolling sideways (the active tab kept in view); no menu.
- **Engine and memory:** one engine for every tab. The core already keeps
  any number of documents by handle in its one worker (`core/pdf-wasm`'s
  document table), so no core or facade change: a tab costs its document in
  the core and pdfium (its model, edit history, pdfium's parse), not another
  worker with its own ~9 MB of WASM, pdfium heap and startup. One engine per
  tab was ruled out for exactly that.
- **State per tab:** each tab is its own `DocumentWorkspace`, all mounted,
  so a switch keeps everything: the document and its edit history (undo per
  tab), queued edits, scroll, zoom, screen (View or Organize), panels and
  modes, the file Save writes over and its changed-on-disk stamp, the
  unsaved flag. Hidden tabs (`active={false}`, a viewer prop) are
  `visibility: hidden` in one grid cell (so their scroll and zoom stay laid
  out), `inert`, take no key or drop, offer no picker, and keep **no page
  or thumbnail bitmaps**: their pages draw again when shown. The content
  clipboard, the last drawn signature and whether annotations are shown are
  shared by all tabs (`EditorSession`): copy in one document, paste in another.
- **History** (T-273): ONE `#document` entry for all tabs, its id the
  active tab; a switch replaces it. **Back closes the active tab** (asking
  first when it has unsaved edits) and, while another tab is open, stays on
  the entry, so each Back closes one tab and the last one goes home. Back
  never leaves Vitela while a document is open. The header's Vitela link
  closes the active tab the same way and goes on to `/` only once no tab is
  left. Chosen over one entry per tab: Forward could then reach entries of
  tabs since closed, and Back would only switch tabs rather than close one.
- **Unsaved edits anywhere:** the `beforeunload` warning (T-267) and the PWA
  update's hold (never reload with unsaved edits) follow every tab, the
  background ones included; Back's question follows the active tab.
- **Recent** (T-272): every document that opens with a handle, in any tab,
  is remembered. Print, export and every tool act on the active tab (each
  tab's own workspace and Tools menu).
- **Embedded viewer:** `VitelaViewer` / `mountViewer` stay one document;
  tabs are the app's. The viewer only gained opt-in `DocumentWorkspace`
  props (`active`, `onOpenRequest`, `onOpenAbandoned`), `WorkspaceHandle.pick()`
  and `EditorSession` (see its README).
- **Tests:** `tabs.test.ts`, `fileIdentity.test.ts`, `tabKeys.test.ts`,
  `documentHistory.test.ts` (tabs), `launchQueue.test.ts` (several PDFs),
  `App.test.tsx` (document tabs), the viewer's `DocumentWorkspace.test.tsx`
  (hosted beside others), `DocumentViewer.test.tsx` (no page while
  inactive) and `EditorSession.test.tsx`. `e2e/tabs.spec.ts` (3 browsers):
  two PDFs, two tabs; an edit and its undo stay with their tab across
  switches; a hidden tab keeps no page slot; Save saves the tab on screen
  only; closing a dirty tab asks; middle click; the same file focuses its
  tab (by name, size and time, and in Chromium by `isSameEntry` through
  "+"); the keys; Back closes one tab at a time and asks on a dirty one;
  several launched PDFs open one tab each; Spanish. `e2e/unload.spec.ts`: a
  dirty background tab still makes closing the page ask.

## Search engines: language URLs and static pages

Every route also exists under a language prefix: `/es/` and `/en/` are the
home page, `/es/<tool>` and `/en/<tool>` each tool (`src/features/locale`).
A prefixed page is in that language whatever the browser prefers, and every
in-app link keeps the prefix; `/` and the unprefixed tool routes still follow
`navigator.languages`.

The build (`scripts/seoPlugin.ts`, `src/features/seo`) writes a static page
for every route of a tool the web build runs, unprefixed and prefixed, from
the built `index.html`: its
own `<html lang>`, title and description (`src/i18n/messages/seo.ts`, at most
60 and 155 characters), a canonical URL on `https://vitelapdf.es`, `hreflang`
alternates (es, en, and the unprefixed page as x-default), Open Graph and
Twitter tags with the app icon, JSON-LD (`WebApplication`, plus `WebSite` on
the homes). A prefixed page also carries, inside `#root`, the words the app
shows on that route (the tool's name and description, how the tool works
and its three questions, the privacy line), which React replaces on mount; an unprefixed page keeps `#root` empty, since
the app may speak another language there (and the service worker serves the
unprefixed home for every route), so no English text flashes first. The app
sets the tab title from the same `seo.*` title keys, in its own language, on
every route change. It also writes `sitemap.xml` (every prefixed page with its
alternates); `public/robots.txt` points at it. All of it comes from the tool
registry, so a new tool gets its pages and sitemap entries once it has its
`seo.*` messages.

What a tool's page says about the tool lives in
`src/i18n/messages/toolContent.ts` (English and Spanish): an intro (what it
does, in plain steps) and three questions with their answers, per tool.
`src/features/tools/toolContent.ts` maps each tool to its keys and is typed
so a new tool does not compile until it has them. The app shows the text
below the open action on the tool's landing (`src/ui/ToolAbout.tsx`), and
the build writes the same words into the tool's prefixed static pages, so
people and crawlers read one text. Every claim in it must be true of this
build: the file's header lists the code behind the non-obvious ones.

## Content-Security-Policy

`public/_headers` is the one source of truth for the response headers, the
policies included, and `vite preview` serves it too (`scripts/hostHeaders.ts`
reads the built copy with `src/features/hosting/headers.ts`, Cloudflare
Pages' rules: every matching rule in file order, `! Name` detaches), so every
e2e spec runs under the policy that ships. Preview also routes like Pages
(`scripts/hostRoutes.ts`, `src/features/hosting/routes.ts`): each page is
its static file at its clean URL (`/es/edit` is `es/edit.html`, `/es/` is
`es/index.html`; `/es`, `/es/edit/` and the `.html` spellings redirect
there), a file is itself, and any other path gets `404.html` with a 404 —
Vite's own preview would answer it with the shell, as a single-page app.
`public/_redirects` has no rules: Pages follows a redirect even when a file
matches, so a rule would shadow a page. The dev server has none (its hot
reload is inline script). The static pages' structured data is a
`<script type="application/ld+json">` data block, which browsers never
execute, so `script-src 'self'` still holds.

- **The page:** `default-src 'none'; script-src 'self'; style-src 'self';
  img-src 'self' blob: data:; connect-src 'self'; worker-src 'self';
  manifest-src 'self'; frame-ancestors 'none'; base-uri 'none'; form-action
  'none'; object-src 'none'`. The build emits no inline script; the print
  frame styles itself through the CSSOM; `blob:` is the print sheets,
  `data:` the stamp images. No font is fetched (a run's own font is a
  `FontFace` from bytes) and no frame loads a URL (print is a `srcdoc`).
- **The engine worker** (`/assets/worker-*`, under its own response's
  policy): `default-src 'none'; script-src 'self' 'unsafe-eval'
  'wasm-unsafe-eval'; connect-src 'self'`. It compiles both WASM modules and
  runs pdfium's Emscripten glue as a function body
  (`packages/vitela-core/src/worker/pdfium.ts`); nothing else gets eval.
- **Tests:** `src/features/hosting/headers.test.ts` (the `_headers` reading),
  `csp.test.ts` (both policies, exactly, against the real file) and
  `scripts/hostHeaders.test.ts` (the preview plugin is in the Vite config and
  serves each path what the file gives it). `e2e/csp.spec.ts` checks both
  headers arrive, then opens, renders, highlights, retypes a run in Edit
  content, saves and prints, failing on any `securitypolicyviolation` (page
  or print frame) or console report.

## Post-deploy smoke test (T-268)

`scripts/smoke.mjs` asks a deployed copy of the app for the files that make
it work and checks how the host serves them. `web-deploy.yml` runs it right
after the Cloudflare Pages upload; `e2e/smoke.spec.ts` runs the same checks
against `vite preview` on every pull request (Chromium project only: plain
HTTP from Node).

```sh
npm run build && npx vite preview --port 4173 &
node scripts/smoke.mjs http://127.0.0.1:4173     # exits 1 listing each problem
```

- **What it checks**, starting from `/` and following the build's own
  references (no hashed name is hard-coded): status 200 and the right
  `Content-Type` for `/`, a tool route (`/edit`), `/manifest.webmanifest`,
  `/sw.js`, the page's hashed entry script and stylesheet, the engine worker,
  pdfium's glue and both WASM files (`application/wasm`); every header
  `public/_headers` gives each of those paths, computed with the same parser
  preview uses (`src/features/hosting/headers.ts`), so the page's
  `Content-Security-Policy` must equal the file's, the worker must get its
  own policy (the `! Content-Security-Policy` detach, which only a real
  Cloudflare deploy proves) and `/assets/*` must be `immutable`. Whatever
  `_headers` says, `sw.js` and the manifest must be `no-cache` and the
  worker's policy must not include the page's. An unknown path and a stale
  `/assets/*.js` must get a 404, not the shell.
- **The URL:** the deploy step sets `WRANGLER_OUTPUT_FILE_PATH`, where
  wrangler writes what it deployed as ND-JSON; `node scripts/smoke.mjs
  --deployment-url <file>` reads the `pages-deploy-detailed` entry's `url`,
  the deployment's own `https://<hash>.<project>.pages.dev`, so the check
  hits exactly the build just uploaded. Without one, the step falls back to
  the project's production URL, `https://<project>.pages.dev`, with a
  warning. The first request is retried for a while (a new deployment can
  take seconds to answer); every other one is asked once.
- **On failure** the run fails with one annotation per problem; the deploy
  itself stays (Direct Upload has no rollback step here).
- **Tests:** `scripts/smoke.test.ts` runs it against a local server that
  serves a fake site under the real or an edited `_headers`: a right site
  passes; another page policy, an undetached worker policy, a cached `sw.js`
  or manifest, a WASM file of another type, a single-page-app fallback, a
  missing file, a page without an entry script and a dead host each fail,
  naming the path. `scripts/hostRoutes.test.ts` and `routes.test.ts` pin the
  preview's routing.
