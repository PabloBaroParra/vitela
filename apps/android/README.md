# Android shell

This Jetpack Compose baseline opens a PDF with the Storage Access Framework,
retries password-protected opens, reads the document as one continuously
scrolling page list, searches text, and prints through Android's print
framework (see [Printing](#printing)). It uses the byte-oriented `pdf-ffi`
UniFFI API exclusively.

## Printing

`PdfPrintDocumentAdapter` rasterizes the pages the print dialog asks for, at a
fixed 300 DPI (as GTK and Windows do), onto a `PrintedPdfDocument` and hands
that to the spooler; it honours the requested page range and reports the real
page count. Each page is scaled to the sheet's content area, aspect preserved
and centred. A page the core cannot render (over its raster ceiling) is left
blank rather than failing the job.

The pages are not rendered from the document on screen: its render preview
leaves the session's annotations out (the shell overlays them), so a print
would lose unsaved ones. `ViewerViewModel.printDocument()` instead asks the
core for its output snapshot (`output_snapshot`: every applied edit and
annotation, saved and reopened as a throwaway document), which the adapter owns
and closes in `onFinish`. The core reopens it under the password it already
holds, so a password-protected document prints too, without the shell keeping
a password; only rasterized pages reach the spooler, never encrypted bytes.
The range and fit-and-centre maths live in
[`print/PrintPages.kt`](app/src/main/kotlin/dev/vitela/pdf/print/PrintPages.kt),
free of `android.*` so the JVM tests cover them.

## Continuous reader

Every page of the document is a slot in a single `LazyColumn`
([`viewer/PageList.kt`](app/src/main/kotlin/dev/vitela/pdf/viewer/PageList.kt)),
but only a window around the viewport is ever rasterized. Two properties make
that safe on a phone:

- **Slots are laid out before they are rendered.** `PdfDocument.pageSizes`
  reports every page's media box up front, so an unrendered slot already
  occupies its correct height. Without it the list would resize under the
  user's thumb each time a render landed, and scrolling would fight itself.
- **The resident bitmap set is bounded.** A full-width page is several MB as
  ARGB_8888, so decoding a whole document is an OOM, not a slow path.
  `PREFETCH_PAGES` decides what is rasterized ahead of the scroll and
  `CACHE_PAGES` decides what survives once it scrolls off — at most
  `visible + 2 * CACHE_PAGES` pages are held at once
  ([`viewer/PageWindow.kt`](app/src/main/kotlin/dev/vitela/pdf/viewer/PageWindow.kt)).
  Raising either constant multiplies peak heap by the page size.

`ViewerViewModel.onVisibleRangeChanged` is the only thing that triggers a
render, which is what keeps that bound honest; a render that finishes after
its page scrolled out of the cache window is dropped rather than cached. This
mirrors the GTK4 shell's viewport tick (`apps/linux-gtk/src/app/render.rs`).

Previous/Next, search navigation and the page list do not swap a page — they
set a scroll target the list animates to, so the reader keeps one scroll
position. The page list opens from the page counter ("Page 2 of 5"): picking a
numbered row jumps there, like the Linux and Windows page lists. Above the list,
a page number can be typed (parity with Windows Go to page): the field opens
with the current page selected, and Go stays disabled unless the text is a
whole number in 1..N — a number past the end is a typo, not a request for the
last page, so it is refused rather than clamped. First page and Last page
(parity with Windows) jump to either end; each is disabled when the counter is
already on that end, so both are disabled for a single page. Previous page and
Next page sit on either side of the page counter (parity with Windows) and step
one page from it; they stop at the ends rather than wrap. All of it is disabled
while the Organize grid stands in for the reader or a document is loading, since
a target set then would fire later over the page Organize returns to. The page
counter reports the page covering most of the viewport, not the first one
visible: at the bottom of a document the previous page keeps a sliver on
screen, so "first visible" could never say "3 of 3".

### Full-screen reading

**Full screen** — the pill beside the zoom controls, or a single tap on the
page that hits nothing — hides the top bar, the mode tabs, the spread chips,
the search row, the form panel, the status line, the tool tray and the system
bars (`WindowInsetsControllerCompat`, transient bars on a swipe from the edge).
The pages, the page stepper, the zoom pill, the context chips and the armed-tool
banner stay. The same tap, the pill or Back (after an armed tool and a
selection) brings everything back. The tap toggles only with the plain pointer,
nothing armed, outside Edit content and with the Form fields panel closed, and
only when it selected no annotation (a tap within 8 dp of one selects it) and
let go of no text selection (`chromeToggleOnTap` in
[`viewer/ReaderModes.kt`](app/src/main/kotlin/dev/vitela/pdf/viewer/ReaderModes.kt)).
It is not offered over the Organize grid; opening Organize, closing the
document or opening another one ends it. The chips and the armed banner stay
under the status bar and cutout insets (measured ignoring visibility, so they
do not move as the bar slides away), and the page list gets a top content
padding equal to the hidden chrome's height less that inset
(`immersiveTopCompensation`), in the same frame the chrome goes, so no page
moves on entering or leaving — at the top of the document as anywhere else.

## Fit-to-width and button zoom

Pages rasterize at the density that makes them exactly fill their slot —
`renderDpi(pageSize, viewportWidthPx, zoomFactor)` — instead of a fixed DPI, so
a page is sharp on a phone without being wastefully oversized on a small screen.

Two consequences the code has to handle, and both are easy to get wrong:

- **Density must not scale peak heap with the display.** A Letter page across
  a phone's 1080 px is ~1.5 Mpx (6 MB); unfolded across 2560 px it is ~8.5 Mpx
  (34 MB), and `CACHE_PAGES` of those at once is an OOM on a device that is
  not otherwise short of memory. `MAX_PAGE_PIXELS` caps the raster at ~16 MB
  per page, trading a little sharpness on very wide viewports for a bound that
  holds on every device. A degenerate MediaBox is separately clamped by
  `MAX_RENDER_DPI`, mirroring the GTK shell.
- **A layout change keeps a bounded visual bridge.** Each bitmap is tied to the
  width and zoom it was fit to, so a layout change starts a new generation and
  invalidates every render already in flight. Cached pages in the existing
  cache window remain underneath the sharp replacement, avoiding a blank or
  spinner frame; they are removed when replaced or evicted with the same
  window. `ViewerViewModel.layoutGeneration` is how a finished render knows it
  is answering a question nobody is asking any more.

The reader starts at 100% fit-to-width. Its accessible **Zoom out** and
**Zoom in** controls move through this bounded custom scale: 10%, 25%, 50%,
75%, 100%, 125%, 150%, 200%, 300%, 400%, 600%, and 800%. The visible percentage
reports the active level. Zoom changes page-slot geometry and starts sharp
 replacements at the scaled DPI, retaining the previous full-page bitmap only
 as that temporary bridge. It does not use `graphicsLayer` bitmap scaling or
 region tiles. Pages wider than the viewport use one horizontal scroll position
 for the continuous reader.

Pinch gestures and fit-page remain out of scope — see T-084.

## Text selection

In the Select tool, **long-press and drag** selects text; a tap clears it. A
plain drag is still the page list's scroll: it passes touch slop before the
long-press fires, which cancels the selection gesture. **Copy** puts the
selected text on the clipboard. With text selected, choosing Highlight,
Underline, or Strikeout marks the selected lines.

The shell does no text geometry of its own. `PdfDocument.pageCharacters`
wraps `pdf-ffi`'s `FfiPageCharacters`, so the caret under the finger, the
line rects to paint, and the copied text all come from
`pdf_render::selection`, the code the GTK and Windows shells also use.
An earlier build intersected character boxes with the drag rectangle in Kotlin.
That selected a box instead of following reading order, and it could not
produce text to copy.

The characters load off the main thread, so the finger is usually moving
before they arrive. `TextSelectionDrag` stores the anchor and focus as points
and turns them into carets only once the characters are attached. That way a
move made during the load is not lost. The drag owns the native handle. It
releases it when the finger lifts, when another drag starts, or when the
document is replaced. If characters arrive after the drag has closed, they are
released straight away.

A selection covers one page. Long-press without dragging selects nothing,
because the core has no word-boundary query yet. If the document's
permissions forbid text extraction, the reader says so in the status line.

## Annotation editing and save copies

When a document permits annotation editing, the reader exposes highlight,
underline, strikeout, ink, shape, text-note, and image-stamp tools. Selecting
an existing annotation enables move, resize, delete, and supported color
restyling actions. A tap selects or places; an editing drag moves, resizes, or
draws, while an unselected pointer drag remains available to scroll the page
list. A selected annotation that resizes shows a round knob just outside each
corner (`knobCentres`, 22 dp), so a thin one is never covered: a drag from a
knob — within 24 dp outside the corner, or a quarter of the side inside it —
is one resize with the opposite corner anchored that never flips past it; a
drag from the body, or within 8 dp of it, is one move, and the item follows
the finger from where it went down. Image stamps are picked through SAF and use the core's placement policy,
so Android does not invent its own aspect-ratio or anchor rules.

Highlight, Underline, Strikeout, Draw and Shape **stay armed** after a mark, since
marks come in runs, and a tap or a drag under 4 pt with one of them marks
nothing; Note, Text box and Stamp are spent by their tap
(`staysArmed` in [`viewer/ArmedTool.kt`](app/src/main/kotlin/dev/vitela/pdf/viewer/ArmedTool.kt)).
While anything is armed — an annotation tool, a signature, a content insert or
move, a form field — a banner above the pages names it, says what the next
gesture does and offers **Cancel**, because the armed tile may be scrolled out of
the tray. Tapping the armed tool's tile again (Stamp and Draw signature included), or
picking another, also puts it down. **Back** cancels before it leaves (`backAction` in `viewer/ReaderModes.kt`):
it puts down an armed tool, then clears a selection, then closes search, Edit
content or the form panel, and only then leaves the document. **Undo** and
**Redo** are in the title bar in every tab and over the Organize grid, and each
says so in the status line, since the edit taken back may not be on screen.
They take turns with the grid, whose cards are page positions: a step waits
while a grid edit or an import is with the core, and the cards wait for a step.
Below 360 dp the one-tap Save gives way to them and stays in the menu; from there up to 480 dp, Save takes the Search button's place while there are unsaved changes and the menu carries **Find text**. The **Sign**
shortcuts, on Home and in the Read tray, open the Sign tab — Fill forms, Draw
signature, Sign with certificate — rather than the certificate dialog.

**Note** asks for text after the tap or drag chooses its rectangle, like the
Windows shell. Notes accept multiple lines and the text is kept exactly as
typed; **Add** stays disabled while it is blank. Cancel closes the prompt
without creating an annotation or an undo step. Adding records one undoable
edit through the core; save to keep the note. The prompt carries the document
it was opened for, so an answer can never land in a document that replaced it.

Select a note with a tap or with **Previous annotation** / **Next annotation**,
then choose **Read note** to see its text in a read-only, multi-line dialog,
like the Windows shell. Reading is not an edit: it works when annotation
editing is forbidden and changes neither the PDF, its undo history, nor the
dirty state. The text is shown exactly as the core holds it, including a blank
note. **Quick tools → Comments** lists saved PDF comments and pending notes by
page. Tap an entry to reveal it and read its full text, author and PDF date,
including comments saved by other shells. Saved comments remain read-only and
are separate from the editable session annotations, preventing duplicates on save.

**Text box** is the visible counterpart of a note: text printed on the page
itself, with no border or background. A tap places a 200 by 50 pt box with its
top-left corner on the tap, slid back onto the page if it would hang off, and
asks for the text before anything reaches the core. The dialog has the Note's
rules (multi-line, **Add** disabled while blank, Cancel records nothing, an
answer for a replaced document is dropped) and one more: text Helvetica cannot
show (anything outside WinAnsi, such as CJK) is refused by the core, and the
dialog stays open with the reader's text and a message naming the character.
The overlay draws the lines the core wrapped, carried in the annotation
snapshot, so what is on screen breaks where the saved file will; it never
wraps on its own. Roboto stands in for Helvetica, which can move a line's end
a few points but never where it breaks. The text is placed through the same
turn as every other overlay, so it lies on its side on a rotated page, and it
is clipped to the box. Select a box and choose **Edit text** to retype it in
the same dialog, prefilled: each change is one undo step, unchanged text
records nothing. A box moves, resizes (re-wrapped by the core once the drag
ends, never below one line) and deletes like any other annotation, and cannot
be recoloured. The tool needs annotation-edit permission, like the others.

**Resize** sets the selected annotation's width and height in PDF points, like
the Windows shell, beyond corner dragging and the fixed **Grow** step. The
bottom-left PDF-space origin stays put; dimensions must be finite and positive,
and stamps stretch to the new rectangle. Ink has no rectangle and cannot be
resized. The edit needs annotation-edit permission and records one undo step
through the core's resize command. Cancel or unchanged dimensions leave history
alone, redo included. The dialog keeps a snapshot of the rectangle it opened
on and of its document: if an undo changed the annotation meanwhile, or the
document was replaced, nothing is resized.

**Move to** sets the selected annotation's bottom-left X/Y in unrotated PDF
points (X increases rightward, Y upward), keeping its size, like the Windows
shell. Ink uses the bottom-left of its points' bounds and moves every point by
the same offset. Coordinates must be finite; zero and negative values are
allowed. The edit needs annotation-edit permission and records one undo step
through the core's move command. Cancel or an unchanged position leave history
alone, redo included. As with **Resize**, the dialog keeps a snapshot of the
annotation and its document, so nothing moves if either changed meanwhile.

All annotation mutations, undo/redo, byte snapshots, and document replacement
are serialized by `ViewerViewModel`. **Save** writes a complete annotated
snapshot back over the file that was opened; **Save copy** writes one through
SAF's create-document flow instead. The dirty state is cleared only if the
write reports success for the same document revision; an older save cannot
clear edits made while it was being written. Opening another document while the
current one is dirty requires confirmation before replacement.

**Save** is offered only when the provider advertises
`FLAG_SUPPORTS_WRITE` and the persistable write grant was taken. The packaged
sample has no writable origin, so it only offers Save copy. The target is
captured together with the snapshot under the document lane, so a replacement
cannot redirect one document's bytes into another's file. If a provider still
refuses the write, Save is disabled for that document and Save copy remains.
Writes use mode `"wt"`: some providers do not truncate on `"w"`, which would
leave the old file's tail behind a shorter save. SAF offers no atomic rename,
so an interrupted write-back can leave the original incomplete — the same
trade-off as any in-place save through a content provider.

### Autosave and crash recovery

Every 60 seconds, and whenever the app leaves the screen, unsaved work is
written to `noBackupFilesDir/recovery`: the bytes a save would write plus a
small sidecar, each moved into place atomically, one entry per `ViewerViewModel`.
A revision already on disk is not written again, and a failing write backs off
(up to 15 minutes; leaving the screen always tries). Saving, discarding or
replacing the document deletes its entry; the activity merely going away keeps
it. A document that is itself protected (encrypted), or that had pages added
from one that is, is never written. Undo history is not recovered.

Home offers what is left, newest first, as **Restore**, **Discard** or **Later**
(ask again next launch). It never asks over a document, or before the file the
launch was handed has opened, and never offers an entry another instance of the
activity is using. A restored document opens unsaved under its own name, with no
save target (its file may have changed, and Save overwrites without asking), and
keeps protecting itself in the same entry. This shell refuses a save that breaks
a signature; the sidecar records that the edits did, so a restored document is
still refused, while Compress and Protect still warn. An entry is discarded when
it is incomplete, its sidecar does not parse, it is not a PDF, or wants a password. Any other failure keeps it,
because the core reports a parser refusal and a passing fault alike. The code is
in `recovery/`.

SAF code (reading, permission grants, writes) lives in
`document/SafDocuments.kt`; the ViewModel only sees bytes and an opaque
save-target string.

**Open sample** loads the shared sample document instead of going through the
picker. The file is not stored in this module: `app/build.gradle.kts` adds the
repository's `assets/sample/` directory as an asset source, so the APK ships
the byte-identical file the Windows and Linux shells package (see
[`assets/README.md`](../../assets/README.md)). It still needs PDFium to render,
exactly like a picked file.

## Document properties

**Properties** opens the six text keys of the PDF's `/Info` dictionary (title,
author, subject, keywords, creator, producer). **Apply** queues one undoable
change in the same edit log as the annotations, so Undo reverts it and Save
persists it. An emptied field removes its key rather than writing an empty
string, and an apply that changes nothing queues nothing. The creation and
modification dates are not editable; the adapter carries the file's own values
through every write.

The core does not gate `SetDocumentInfo` itself, so the adapter asks
`content_editing_allowed` — the same permission the Windows shell asks. A
document that withholds it opens the dialog read-only with the reason.

## Export images

**Export images** writes pages as PNG or JPEG files into a folder. The dialog
asks for the pages (all, the current one, or a typed range such as `1-3,7`),
the format, and a resolution of 72-400 DPI (150 by default). Every choice is
checked while the dialog is still open, so a bad range or an oversized page is
corrected where it was typed; only then does the shell ask for a folder
(`OpenDocumentTree`).

Every rule is the core's, not Kotlin's: the range grammar
(`parse_page_selection`), the file names (`page_image_file_name`), the raster
ceiling (`first_page_too_large_to_export`) and the encoding
(`export_page_image`). The ceiling is why the dialog stops at 400 DPI: US
Letter at 600 DPI is over the core's 32 Mpx limit, so a higher notch would
be a control that lies. The same permission as text extraction (`/P` bit 5,
`text_extraction_allowed`) gates the feature: a document that withholds it
opens the dialog refused with the reason.

The export stops at the first failure and reports how many files were written.
A file whose write failed is deleted rather than left truncated. Name
collisions are the provider's to resolve — it renames the new document instead
of overwriting an earlier export. Each page takes the document lane on its own,
so editing is not frozen for the length of a long export.

## Organize pages

**Organize** swaps the reader for a grid of page thumbnails
([`viewer/OrganizeGrid.kt`](app/src/main/kotlin/dev/vitela/pdf/viewer/OrganizeGrid.kt)).
Each card moves its page one step earlier or later, turns it a quarter, or
deletes it, and a "+" inserts a blank A4 page (portrait or landscape) before
it; a trailing "Add page" card appends one. Every change is one undoable entry
in the shared edit log, so the
reader's Undo and Redo keep working, and the document becomes dirty like any
other edit. Pages move by buttons rather than by dragging: a drag inside a
scrolling grid competes with the scroll, and each button is a labelled target.

The core owns whether the document allows it (the assembly permission bit, and
whether the file survives the full rewrite a reorder forces); a refusal comes
back as the sentence to show, as on Windows. The one refusal the shell makes
itself is deleting the last page.

**Add PDFs** appends every page of each picked file
([`viewer/PageImporting.kt`](app/src/main/kotlin/dev/vitela/pdf/viewer/PageImporting.kt))
in the core's two phases, as on Linux and Windows: each file is first prepared
on its own (`prepare_import`) without touching the document — a locked file
asks for its own password, a refused one names itself — and then the whole
pick goes in after the last page as one undo step (`import_prepared`). What
the pages would not bring across exactly (a renamed form field, a link out of
the imported pages) is asked before anything is added, with Cancel as the
prominent answer. It is all or nothing: a cancel or a refusal adds no page,
and every source prepared so far is closed, which frees its decrypted copy in
the core; so is leaving Organize or replacing the document mid-pick.

A **Pages | Documents** selector above the grid switches to one card per
document instead
([`viewer/OrganizeDocumentList.kt`](app/src/main/kotlin/dev/vitela/pdf/viewer/OrganizeDocumentList.kt)):
each contiguous run of pages from the same PDF — the opened file, a PDF added
with **Add PDFs**, or inserted blank pages — named after its file, with
"Part N" when that file is split across runs. A card moves its whole block past
the previous or next one, turns every page of it a quarter, or deletes it; each
is one undoable step (`MovePages`, `RotatePages`, `RemovePages`). The blocks are
the core's (`document_blocks`, the same `derive_blocks` the Linux Documents
view reads) and are asked again after every change, since a move can merge two
runs or split one. Only the names are the shell's: the core reports an added
PDF by the `source_id` its import returned.

After an edit everything the shell keeps by page position is re-read
(`viewer/PageLayout.kt`): page count and sizes, rendered bitmaps, search hits,
text selection, annotations and, while it shows, the document blocks. Undo and redo re-read the layout too, but only
once the session has edited its pages. A thumbnail is a small render taken on
demand as its card scrolls into view; a moved page keeps its picture and only a
turned one is rendered again.

## Rotated pages

A page carrying `/Rotate` — from the file, or a quarter turn in Organize — is
drawn turned, but nothing on it moved: text runs, images, form fields,
annotations, search hits and selection rects all stay in the page's unrotated
space. `PageSize` therefore carries the turn with the drawn size, and every
tap and every overlay on a page goes through
[`viewer/PagePlacement.kt`](app/src/main/kotlin/dev/vitela/pdf/viewer/PagePlacement.kt).
A bare y-flip, which the reader used until then, put every outline and every
tap on a turned page in the wrong place.

`PagePlacement` is a port of `pdf_render::selection`'s `place_rect`,
`place_point` and `point_to_pdf`, which `pdf-ffi` also exports so that shells
need no copy of them, and which Windows calls. Android keeps a copy anyway.
These functions run for every outline on every Compose frame, where a JNA
crossing per rect is a cost the phone pays, and a JVM unit test cannot load the
native library at all. `PagePlacementTest` pins the copy to the Rust tests'
values, case for case. If a Rust case changes, the Kotlin case has to change
with it.

## Form fields

**Form fields** opens a panel below the reader
([`viewer/FormFieldsPanel.kt`](app/src/main/kotlin/dev/vitela/pdf/viewer/FormFieldsPanel.kt))
with one row per AcroForm field. A row fills its field in, and each fill is one
undoable entry in the shared edit log. Filling needs the annotation permission
(`/P` bit 6).

When the document also lets fields be created (`form_field_editing_allowed`),
the panel adds a row of chips (Text field, Checkbox, Radio group, Dropdown)
and a **Move** button on every field. Picking a chip or Move arms the next page
tap, and that tap is the edit. A chip places a new field at the Windows shell's
click size, hanging below and to the right of the tap. Move puts the field's
top-left corner at the tap and keeps its size. A move stays on the field's own
page, because the core's move takes a rectangle and no page. Both keep the
field whole on the page. Placing is a tap, because on a phone a drag off a
field is the reader's scroll. A field armed for a move is outlined with a
round knob on each corner: dragging its body moves it (the same edit as a tap
at the new top-left corner), and dragging a knob resizes it with the opposite
corner anchored (`FormAuthoring.resizeTo`, clamped whole onto the page). Each
drag is one undo step and spends the arm. The core names each new field and
picks its style and first options. While a tap is armed it claims every page tap: Edit content, an
armed annotation tool and a text selection are dropped.

Under the same permission each field also shows its width and height in PDF
points. Both commit together when focus leaves the pair (Done lets it go), so
typing a width and then a height is one edit. A resize keeps the field's top-left
corner, the corner a move lands on, so the field grows down and to the right.
It is clamped whole onto the page, and a size that is not a finite, positive
number is refused before it reaches the core. Windows keeps the bottom-left
origin instead; both send the core the same resize command.

Each field can also be renamed, restyled and deleted from its row, each one
undo step. Its name commits when focus leaves the box, and Done only lets
focus go. A rename is not applied to the row until the core answers, so a Done
that also committed would queue the same rename twice. The name is trimmed. An
empty name, or one another field already uses, is refused with the reason
before it reaches the core, which checks both again. The style row picks the
font (one of the three Standard-14 families the core writes into `/DA`), the
size in points and the text color (Black, Blue, Red, Green; a color another
tool wrote shows as Custom). A size outside 1–72 pt is refused, matching the
Windows shell; the core itself takes any size. **Delete** removes the field and
its widgets at once, with no confirmation, because Undo brings it back whole.

While the panel is open and nothing is armed, a tap on a field on the page
fills it from there (`FormFilling.tapPage`): a checkbox toggles, and a radio
button is chosen, located by the per-button rects the core reports
(`FfiRadioOption.rect`, mapped into `FormFieldKind.RadioGroup.optionRects`). A
text field or a dropdown scrolls the panel to its row and focuses it (a closed
dropdown opens); so does a radio group without button rects, or any field in
a document that forbids filling. Such a tap is the field's before an annotation
under it is selected, and it leaves full screen, since the panel must show. A
field's row taking focus, or a box ticked in the panel, highlights that row and
strongly outlines its field on the page, scrolling the reader there when the
field's page is not in view (page granularity, `ViewerReader.isOnScreen`).
With the panel closed a tap on a field does what it did before.

The shell draws only outlines over the page: a faint one around every field a
tap reaches while the panel fills, a strong one for the highlighted field, and
the handles of a field armed for a move. Only the renderer paints a field's
value, so every edit rebuilds the preview and the page redraws. The permission is asked as the
core's own question, not composed from the annotation and content answers:
that composition would also refuse a file whose encryption cannot survive a
full rewrite, and a field edit never needs one. A field is kept whole on its page in the unrotated
space its rect lives in, not at the turned size the page is drawn at. On a
turned page "top-left" and "down and to the right" are the field's own
corners and directions, which the turn has carried elsewhere on screen.

## Edit content

**Edit content** arms a mode in which a tap on a line of text the page itself
paints — a block, see below — opens it in a dialog for retyping, moving or deleting, and a tap on an image it
paints or on a vector path — a table border, a rule, a shaded box — **picks**
it: it is outlined with a round knob on each corner. Dragging its body moves it
and dragging a knob resizes it with the opposite corner anchored and the finger
kept on the page (`ImageEditing.resizeTo`, `PathEditing.resizeTo`; a rule stays
flat), each one undo step, its pixels lifted under the finger while it moves.
A second move or resize of the same image or shape before a save folds into
its queued edit — one command per item is what a save replays — so the core
undoes the two together as one step.
A pick that covers at least 80% of both the page's width and height — a scan,
one image the size of the page — has no body drag (`bodyDragAllowed`): a drag
on it scrolls the page, its knobs — drawn inside a corner wherever outside
would leave the page — still resize it, and **Edit…** → Move moves it.
**Edit…** in the context bar opens the dialog a tap used to — exact size,
move, replace, delete — and a tap on nothing, Clear or Back lets go of the pick
([`viewer/ContentEditing.kt`](app/src/main/kotlin/dev/vitela/pdf/viewer/ContentEditing.kt)).
The line keeps its position and its font; **Retype** queues one undoable entry
in the shared edit log. While armed, the mode claims every page tap — an armed
annotation tool and a text selection are dropped, and choosing a tool leaves
the mode. It is not offered over the Organize grid.

Each page's text comes from the core's `read_page_content` as the page is
shown, and is outlined by **block** (B25 T-207): a report generator paints one
phrase with several show-text operators, so the adapter also reads
`read_page_paragraph_blocks`, which groups the runs on one line, in one font and a
word gap apart, and joins lines stacked a steady leading apart into one
paragraph (PR #568), as Linux and Windows do. The outline is one box per block, and a tap on any run of it, or
on the gap between them — a paragraph's line gaps included — opens the whole
block — a run alone is just a block of one. A one-line block opens in a
one-line field; a paragraph opens in a multi-line field holding its lines,
where Enter types a line break, and the core wraps the retyped text back to the
paragraph's width. A retype can change a paragraph's runs (a grown line is a
new run), so the next edit — retype, move, delete, selection — is built from the
page as it is read again after it, never from the runs the file held. A
paragraph in a composite (CID) font is still read one block per line by the
core, so its lines keep the inserted-font retype below. The box is solid where the font is kept, dashed where the block's first
run is a composite (CID) font the core cannot re-encode, whose retype uses a
standard font instead (`with_inserted_font`) — the dialog says so before anything
is typed. The core reports pending edits in that read, so a retyped block keeps
its first run's id and shows its new text. The reads are one call: a refusal of
either fails the page.

Every text edit goes through the block API (`retype_text_block`,
`move_text_block`, `remove_text_block`), a one-run block included, as on Linux:
once a block is retyped its first run's edit lives inside a batch, and a per-run
edit would no longer see it. Each is one undo step however many runs it covers;
the same edit again before a save — a retype of the same block, a move of the
same block — folds into the queued one, so it stays one step. A mix (moving a
block already retyped, retyping one already moved) is no longer refused where the
core can **checkpoint**: it writes the queued edits into a new in-memory base,
retries the edit there and the reader notices nothing (see *Checkpoints* below).
Where it cannot — a session with imported pages, signatures, encryption or
reordered pages — the refusal "There is already an unsaved edit here — save the
document before changing it again." stands, and the dialog warns of it only then (it asks
`content_edits_can_checkpoint` each time it opens). Retyping puts all the new text in the first run and removes
the others, so a line painted in pieces becomes one run. Verified by the JVM unit tests only, not yet on a device or emulator.

Only the renderer can paint the new words, so a retype rebuilds the preview
and the page redraws, like a form fill; undo and redo redraw and re-read the
runs. The gate is `content_editing_allowed`, as on Windows. A character the
run's font cannot show is refused by name and the dialog stays open with what
was typed. Unlike the Windows shell, which writes as the reader types, a
retype is committed once, from the dialog.

**Delete** in that dialog takes the block off its page (`remove_text_block`) at once,
with no second question, like an image's Delete: it is one undoable entry, and
Undo puts it back. No font is touched, so a composite-font block is deleted as
it stands. The dialog closes before the core answers, so a double tap queues
one delete; a refusal — "This text cannot be deleted." — is reported in the
status line. The delete redraws the page and re-reads it, so the outline goes
with the block. A block with a pending edit of another kind is refused until a
save, like any mix. This is content editing, not a secure redaction: the dialog
says so.

**Move** in that dialog closes it and arms the next page tap, like an image's
Move: the block's top-left corner lands on the tap and its text, font and size
are kept (`move_text_block`, by the offset from the old corner to the tap) — the
core re-places the original show operands rather than re-encoding them, so a
composite-font block keeps its font too, and every run of the line goes by the
same offset. The armed block's outline is
drawn heavier and the banner's **Cancel** disarms it. Instead of tapping, the armed
outline can be dragged: the run's pixels, lifted off the rendered page, follow
the finger, and lifting it sends the same edit a tap on the new corner would — a
drag that starts off the outline still scrolls. The same goes for an armed
image. One move, of a block, an image or a shape,
is armed at a time, and arming an insert drops it. A tap on another page moves
nothing and leaves the move armed; a tap on the corner the block already has
queues nothing ("Text position unchanged."). The move is spent before the core
answers, so a double tap queues one, and an undo or redo disarms a pending
move, since the block may no longer be where it was. Moving a block again before a
save folds into the queued move; the core also refuses a run painted by the `"`
operator ("This text cannot be moved."), whose spacing a plain move would drop.

The same read reports the page's images — resource and inline alike — with
pending resizes and moves applied, and each is outlined in green; a pending
delete drops it from the read. A tap lands on text
first where the finger is on it (a caption over a photo), then on an image it
is inside, and only then on the nearest text or image within reach. The
**Edit image** dialog takes a width and a height in points; the image keeps
its top-left corner, as a resized form field does, and is stretched to the new
box (`ResizeImage`). Unlike a field it is not kept on the page, since an image
may already hang off it. A size that is not a finite, positive number, or a
refusal from the core, keeps the dialog open with what was typed. A resize is
one undoable entry, redraws the page and re-reads the outline; the gate is the
same `content_editing_allowed`. Resizing it again before a save folds into the
queued edit (B25 T-207), so an image can be edited as often as the reader likes
and the save replays one edit for it; each resize is still an undo step of its
own. The shell never guarded this, only the core did.

**Move** in that dialog closes it and arms the next page tap, the way a form
field is moved: the image's outline thickens, and the tap puts its top-left
corner there at the same size (`MoveImage`). The image stays on its own page —
a tap on another page moves nothing and keeps the move armed — and, like a
resize, it is not kept on the page. The tap spends the move before the core
answers, so a double tap queues one edit; a refusal is reported in the status
line. The banner's **Cancel** disarms it, and an undo or redo
disarms it too, since the image it held may have moved back. A move is one
undoable entry and redraws the page like a resize. Moving it again before a
save folds into the queued move, and so does a resize after a pending move or a
move after a pending resize; each is still an undo step of its own, so Undo
takes them back one at a time.

**Delete** in that dialog takes the image off its page (`RemoveImage`, resource
and inline alike) at once, with no second question: it is one undoable entry,
and Undo puts it back. The dialog closes before the core answers, so a double
tap queues one delete; a refusal is reported in the status line. The delete
redraws the page and re-reads it, so the outline goes with the image; the gate
is the same `content_editing_allowed`. An image with a pending move or resize can
be deleted: the core folds the delete into the queued edit (B25 T-207), and the
delete is still an undo step of its own. Only **Replace** below still needs a save first:
`check_image_replacement` refuses an image with a pending edit and has no
checkpoint of its own.

**Replace** in that dialog swaps the image's picture for a PNG or JPEG, keeping
its box: a different aspect ratio stretches to it (`ReplaceImageSource`). The
core first checks the image through `check_image_replacement`, before any
picker opens, as the Windows shell does: an image with a pending edit is
refused there and reported in the status line, so the reader never picks a file
for nothing. Every encoding is replaceable, because Undo drops the queued
replacement and the original comes back exactly as the file stored it. The
check runs again when the file lands. A dismissed picker or an unreadable file replaces nothing; a
file that is not PNG or JPEG is refused by the core. The pick is spent before
the core answers, so a second one queues nothing, and an undo or redo while the
picker is open drops the replacement, since the image it held may have
changed. A replacement is one undoable entry, redraws the page and keeps the
outline; the gate is the same `content_editing_allowed`.

A **shape** is a vector path the page paints. The adapter reads them with
`read_page_paths` beside `read_page_content` — a separate read, behind the same
text-extraction gate, so one refusal covers both — and outlines them in orange
under the images and the text
([`viewer/ContentPaths.kt`](app/src/main/kotlin/dev/vitela/pdf/viewer/ContentPaths.kt),
[`viewer/PathEditing.kt`](app/src/main/kotlin/dev/vitela/pdf/viewer/PathEditing.kt)).
The core's box covers the geometry only, so a hairline rule is a box of height
zero: both the outline and the hit test pad it by 4 pt. A tap goes to text
under the finger, then an image, then a shape, and only then to the nearest of
the three within reach, so a frame never steals a tap from the text inside it;
an outline (`Stroke`) is hit only near its edges, not in its cell, as on
Windows, and among overlapping shapes the smallest wins. The **Edit shape**
dialog takes a width and a height in points; the shape keeps its top-left
corner and its line width (`ResizePath`), and a flat axis — a rule's height —
is shown, disabled and never read back, since the core moves such an axis and
never scales it. **Move** arms a tap or a drag like an image's (`MovePath`,
top-left corner on the tap, size kept, same page only), and **Delete** takes it
off the page at once (`RemovePath`). Each is one undoable entry that redraws
the page and re-reads it; the gate is the same `content_editing_allowed`, and
an undo or redo drops an open shape dialog and an armed move. Verified by the
JVM unit tests only, not yet on a device or emulator.

**Several at once** (B25 T-208,
[`viewer/SelectionEditing.kt`](app/src/main/kotlin/dev/vitela/pdf/viewer/SelectionEditing.kt),
[`viewer/ContentSelections.kt`](app/src/main/kotlin/dev/vitela/pdf/viewer/ContentSelections.kt),
[`viewer/SelectionGestures.kt`](app/src/main/kotlin/dev/vitela/pdf/viewer/SelectionGestures.kt)).
The Windows marquee and SHIFT+click become touch gestures. **Long-press, then
drag** rubber-bands a box and, on lifting, selects every text block, image and
shape on that page whose box touches it — touches, not contained, so a hairline
rule a marquee only crosses is gathered, the Windows rule. A long-press that does
not move selects the item under it. Either replaces any selection there was, and
an empty one says "Nothing there to select." While a selection exists a **tap on
an item of the same page adds it or takes it out**, which is the SHIFT+click; a
tap on empty page, or on another page, ends the selection and does nothing else
(no dialog opens over a selection). The members are outlined in blue under one
dashed box. **A drag that starts inside the dashed box** — or within the usual
grab reach of it — carries all of it, each member's pixels lifted off the page
following the finger, and lifting sends one `move_content_selection` by the
finger's travel; a drag that starts elsewhere still scrolls, and one begun after
holding as long as a long-press is a new marquee. Chips over the page read
**N selected**, **Copy**, **Cut** (see below), **Delete**
(`remove_content_selection`) and **Clear**. A move or delete is one undo step however many items it
covers, and a selection dragged again before a save folds into the queued one.
After a move the members are looked up again by id in the fresh read, so the
selection stays on what moved, as on Windows; after a delete it ends, and a
refusal ("This text cannot be moved.", "This document does not permit content
changes.") is reported in the status line with the selection kept. A selection
never coexists with a dialog, an armed move or an armed insert — each of them
drops it and none can start while one is open — and an undo or redo drops it
too, since its members may not be what the page now paints. Moving to another
page is the clipboard's, below. The pure decisions — the touch test, toggling, the union box,
the re-lookup — are unit tested; the gesture detectors themselves are Compose
pointer input, which the JVM tests cannot drive. Verified by the JVM unit tests
only, not yet on a device or emulator.

**Copy, Cut and Paste content** (B25 T-209,
[`viewer/ClipboardEditing.kt`](app/src/main/kotlin/dev/vitela/pdf/viewer/ClipboardEditing.kt)).
The selection's **Copy** chip calls `copy_content_selection` and **Cut**
`cut_content_selection` (a copy plus the T-208 delete, one undo step); the
clip they hand back — a self-contained one-page PDF and the box the items
covered — is held by the viewer session, not by the document, so it survives
opening another PDF and pastes into it. The core keeps no clipboard. Copy changes
nothing and keeps the selection; Cut ends it, redraws the page and lights Undo; a
refusal ("Save the document before copying content you have edited.", "This
document does not permit copying content.") is shown in the status line and the
selection kept. **Paste content**, a tile beside Add text and Add image (named
apart from Paste, which stamps the system clipboard's picture), is enabled only
while a clip is held and arms the next page tap: that tap is where the clip box's
top-left corner goes (`paste_content`), on any page, and the banner's Cancel disarms it.
A paste is one undo step. Afterwards the items it added are selected — found as
the items the fresh read has that the page's previous read did not, since the
core does not say which are the paste's — so a drag moves all of them and the
core folds that into the paste instead of queuing a second step. A block that
grouped with a run already on the page is selected whole, and the core then
refuses to move it without the rest. The core also refuses to edit part of a
fresh paste, to delete it before a save ("Undo the paste to take it back, or save
the document before deleting it.") and to copy it before a save; those sentences
are shown as the core words them. The pure decision (which items a paste added) and the ViewModel flow
are unit tested against a fake core; the real clip round trip is the core's and
FFI's tests, and the Kotlin adapter is only type-checked locally. Verified by the
JVM unit tests only, not yet on a device or emulator.

**Add text** and **Add image** next to Done editing arm the next page tap for
something new, painted as page content rather than as an annotation
([`viewer/ContentInserting.kt`](app/src/main/kotlin/dev/vitela/pdf/viewer/ContentInserting.kt)).
The tap names the new item's top-left corner, as a moved image's — the Windows
shell types coordinates instead, but a finger already points at the page. It
claims the tap even over existing text, is spent by it, and the banner's **Cancel**
disarms it; arming one drops an armed move or an open dialog. For text the tap
opens a dialog for one line and its size, 1–72 pt, 14 by default; blank text,
a size out of range, or a character Helvetica cannot show keeps the dialog open
with what was typed. **Insert** queues `InsertTextRun` in a Helvetica resource
of its own — a random name the page does not declare, since the core reuses a
font already registered under the name it is given — and the core measures the
line's width itself. For an image, **Add image** first picks a file through
SAF; the tap then places it at the size the core's stamp placement policy
gives it (`stamp_placement`, aspect ratio kept) and queues `InsertImage` under
a random XObject name. A file that is not PNG or JPEG is refused by the
placement, before anything is queued.

Each insert is one undoable entry: it redraws the page and re-reads it, so the
new line or image is outlined like any other. The gate is the same
`content_editing_allowed`. The core checks every content edit against the file
as last saved, where an inserted item does not exist yet; so retyping, moving,
resizing or deleting one before a save goes through a checkpoint where the core
can take one (below), and is refused — save first, or Undo it — where it cannot.

**Checkpoints** (B25 T-207 follow-up, core #506, Windows #506, macOS #515, Linux
#523). When a content edit is refused because its item already has an unsaved
edit, the core writes the pending queue into a new in-memory base, empties the
log, rebinds the edit's items and retries, inside the one FFI call. It does that
only for a log of content edits alone on an unencrypted, unsigned file with no
imports and its own page order. The new base numbers every item afresh, so
everything this shell read before is stale. The adapter exposes
`content_base_generation` (changes on a checkpoint, and when an undo or redo
steps across one) and `content_edits_can_checkpoint`. After each accepted edit
the mode asks for the generation — one cheap call under the document lane — and
if it moved it reads **every** page it had read again, not only the edited one,
and drops what it held as read: an open dialog, an armed move, a replacement
picker and the **selection**. The selection is dropped rather than re-matched to
the new items by geometry, since a wrong match would move the wrong thing. Undo
and redo already re-read every page and drop the same things, and Undo/Redo
availability comes from the handle's own `can_undo`/`can_redo`, which count the
checkpoint. A paste that checkpoints still lands, but its items are not
selected: the ids it would be told apart by are gone. Verified by JVM unit tests
against a fake core that renumbers its ids and refuses an old one; not run
against the real core, and not on a device or emulator.

## Native prerequisite

PDFium is never vendored into this repository. A **distributable** build, the
one Google Play gets, uses the same pinned third-party release as the Windows
and Linux packages. `scripts/fetch-android-pdfium.sh` downloads
`bblanchon/pdfium-binaries` `chromium/7763` for arm64 and x64 and refuses any
archive whose SHA-256 is not the pin. It then checks that each library is build
`7763`, built for Android and the right CPU, and has neither V8 nor XFA. It
also stages the PDFium license notices, plus this project's, as app assets
under `licenses/`.

```sh
eval "$(bash scripts/fetch-android-pdfium.sh | sed 's/^/export /')"
```

That prints the two variables below. You can still supply your own compatible
non-V8 `libpdfium.so` files instead; the release must match the `pdfium_7763`
feature selected by `core/pdf-render/Cargo.toml`.

The packaging script needs the Android NDK (`ANDROID_NDK_HOME`), `cargo-ndk`,
the `aarch64-linux-android` / `x86_64-linux-android` Rust targets, and both
PDFium paths:

```sh
export ANDROID_NDK_HOME=/absolute/path/to/Android/Sdk/ndk/<version>
export PDFIUM_ANDROID_ARM64_V8A=/absolute/path/to/arm64-v8a/libpdfium.so
export PDFIUM_ANDROID_X86_64=/absolute/path/to/x86_64/libpdfium.so
bash scripts/package-android.sh
```

Verify the PDFium build before packaging: its `VERSION` file must report
`BUILD=7763` (matching the `pdfium_7763` feature) and its `args.gn` must have
`pdf_enable_v8 = false`. A mismatched build fails at runtime, not at build
time.

Android distribution APKs must support 16-KB memory pages. Every packaged
`arm64-v8a` and `x86_64` native library needs a `PT_LOAD` alignment of at least
`0x4000`. `package-android.sh` finds `llvm-readelf` from `ANDROID_NDK_HOME` and
fails before Gradle if either generated `libpdf_ffi.so` or supplied
`libpdfium.so` does not meet that requirement. This check also applies to the
actual external PDFium binary, not only its build configuration.

It builds `pdf-ffi` with `cargo-ndk` into `app/build/cargo-ndk/`, copies only
`libpdf_ffi.so` from there and each externally supplied PDFium library into
`app/src/main/jniLibs/<abi>/`, and generates matching Kotlin
bindings from that exact `libpdf_ffi.so`. The copied libraries and generated
bindings are local build artifacts, ignored by Git.

The staging step exists because cargo-ndk's `-o` copies every `cdylib` cargo
reports, dependencies included, and `pdfium-render` declares itself a `cdylib`.
Pointing `-o` straight at `jniLibs` shipped an unused
`libpdfium_render-<hash>.so` in every ABI of the bundle.

The script writes two separate generated trees, and the split matters:
`build/generated/uniffi/kotlin` (registered as a `java.srcDir`) holds the
bindings and the `GeneratedPdfCore.kt` adapter, while
`build/generated/uniffi/resources` (registered as a `resources.srcDir`) holds
only the `META-INF/services/dev.vitela.pdf.core.PdfCoreFactory` descriptor.
A Gradle source directory is compiled but never packaged, so a descriptor
placed under the sources tree never reaches the APK — the app then reports
native support as missing even with every `.so` correctly packaged. Do not run the app without
this step: it will show an explicit native-support packaging error instead of
pretending PDF rendering is available.

Without the native core the app also **disables both open actions** ("Open PDF"
and "Open sample"). `ViewerViewModel.open` returns immediately when no
`PdfCoreFactory` is registered, so leaving the buttons enabled would accept
taps it silently drops — `ViewerState.canOpen` keeps the UI honest about what
it can actually do. This applies to the packaged sample too: it is a real PDF
that still needs PDFium to render.

After packaging, use an installed Android Gradle distribution:

```sh
gradle -p apps/android :app:assembleDebug
```

Before distributing an APK, verify both ELF and APK alignment. The packaging
script performs the ELF verification; its output names every checked library.
Then use the Android SDK Build Tools `zipalign` on the release APK:

```sh
zipalign -c -P 16 -v 4 apps/android/app/build/outputs/apk/release/app-release.apk
```

The command must succeed. Do not use compressed JNI libraries or legacy
packaging modes as a workaround for a library that fails the ELF check.

The focused JVM tests intentionally do not need native libraries:

```sh
gradle -p apps/android :app:testDebugUnitTest
```

## Google Play release

`android.yml`'s `release-bundle` job builds the distributable bundle on every
Android change. It uses the pinned PDFium and the cargo-ndk core, checks the
16-KB alignment, and produces an unsigned `bundleRelease`. It then checks that
the `.aab` declares exactly `arm64-v8a` and `x86_64` and carries `libpdf_ffi.so`,
`libpdfium.so` and the license notices for both.

`abiFilters` limits the app to those two ABIs. JNA and androidx bring 32-bit
libraries of their own. Without the filter, Play would install the app on
32-bit devices that have no native core, where it can open nothing.

A release tag sets the version. `release.yml` translates the tag with
`scripts/release-version.sh`: `semver` gives `versionName` and `android-code`
gives `versionCode`. The `versionCode` folds alpha < beta < rc < final into one
growing integer, for example `v0.2.0-beta.1` → `200101` and `v0.2.0` →
`200300`. `release.yml` passes both values into this build:

```sh
./gradlew :app:bundleRelease -Pvitela.versionCode=200101 -Pvitela.versionName=0.2.0-beta.1
```

Every other build keeps `1` / `0.1.0`.

`android-release.yml` signs that exact bundle with the Play upload key
(`jarsigner`) and uploads it to the track the tag maps to:

| Tag | Play track |
| --- | --- |
| alpha | internal |
| beta, rc | beta |
| final | production |

The one-time Play Console and GitHub setup is listed in that workflow's header.
