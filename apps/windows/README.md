# Windows shell

`Pdf.Windows` is the WinUI 3 shell. Its views use only the handwritten C# facade;
generated UniFFI types are isolated in `Facade/GeneratedPdfCore.cs`.

The view is split by responsibility rather than kept in one file: `MainWindow.xaml.cs`
holds bootstrap and the open path, and one partial per feature carries the rest —
`MainWindow.Viewer.cs`, `MainWindow.Search.cs`, `MainWindow.Print.cs`. Presentation
maths that does not need a UI runtime lives beside them in `Viewer/` — `PageZoom.cs`,
`PageWindow.cs`, `PageRenderPlan.cs`, `ViewportTilePlan.cs` — which is why the facade
suite can cover it.

Ctrl+wheel over the document uses the same 10%–800% zoom steps as the toolbar.
It keeps the page point under the cursor stationary on both axes, within the
document's scroll limits; toolbar zoom keeps its existing reading-position anchor.
Wheel input over side panels stays local; the unmodified wheel still scrolls.
`Tests/WheelZoomSmoke.targets` is an opt-in native-input harness covering both
zoom directions, fit mode, limits, normal scrolling, side-panel isolation and
busy/modal/empty guards without changing document history. It injects mouse and
keyboard input, so run it in an interactive desktop without using the mouse
until it exits. Set `VITELA_SMOKE_OUTPUT` to an existing directory for its log.

Hold Space over the document and drag with the left button, or drag with the
middle button, to pan both axes: the content follows the pointer, clamped to the
scroll extents. `MainWindow.Pan.cs` ports the GTK shell's `app/pan.rs`; its rules
(which press is claimed, Space autorepeat, Space released mid-drag, the clamp)
live in `Viewer/HandTool.cs` and are covered by the facade suite. WinUI 3 has no
tunneling pointer events, so the page overlay asks the pan before any page tool,
and the scroller listens with `handledEventsToo` for presses between pages. A
claimed press is marked handled and captured by the scroller, so neither it nor
its moves and release reach annotation placement, selection, content edit or
forms; a Space+left press whose Space comes up early stays captured, without
panning, until the button is released. Space arms the hand only while the system
cursor is over the scroller, never while a text field has focus, and is
swallowed (down and up) so a focused button does not activate. Window
deactivation and capture loss reset it; with no pages there is nothing to pan.
WinUI has no grab/grabbing cursor: the scroller shows `Hand` while Space is held
and `SizeAll` while dragging, set through the protected `ProtectedCursor` by
reflection because `ScrollViewer` is sealed. `Tests/PanSmoke.targets` is an
opt-in native-input harness for the same cases; like the wheel harness it needs
an interactive desktop left alone until it exits.

## Localization

The shell speaks English or Spanish, chosen once at start-up from the Windows
display language (`CultureInfo.CurrentUICulture`): any `es-*` culture is Spanish,
everything else English. `VITELA_LANGUAGE=es` (or `en`) overrides it, which is
how to try the Spanish UI on an English Windows. Like Linux's `LANGUAGE` it may
be a colon-separated list (`fr:es`); the first supported entry wins.

The UI-automation harnesses match English text. `test-home.ps1` starts the x64
Debug build with `VITELA_LANGUAGE=en` when no instance is running; the other
`test-*.ps1` scripts attach to a running app and warn when it is not speaking
English (`Tests/UiTestLanguage.ps1`). The in-process `Tests/*Smoke.targets`
builds start in English unless `VITELA_LANGUAGE` says otherwise. A translation
that fails to build is logged and the shell falls back to English; a message
that fails to format renders as its key.

Strings live in Fluent files, `apps/windows/locales/en.ftl` and `es.ftl`,
embedded in the assembly and read with Linguini.Bundle. Keys are shared with
the GTK shell: where Windows shows the same English text as Linux it uses
Linux's key and Linux's Spanish verbatim; strings Linux does not have go under
a "Windows only" section with a new key in the same namespace (`home-`,
`editor-`, `search-`, `metadata-`, …). `en.ftl` is the reference; `es.ftl` must
define exactly the same ids.

- **Code:** `I18n.T("home-recent-title")`, or with Fluent arguments
  `I18n.T("home-recent-page-count", ("count", pages))`. Pass numbers as numbers
  so plurals select, and pass the key literally at the call site (not through a
  variable) so the facade suite can find it.
- **XAML:** `xmlns:i18n="using:Pdf.Windows.Localization"`, then
  `Text="{i18n:T Key=home-welcome-title}"` on any string property (`Content`,
  `Header`, `PlaceholderText`, `ToolTipService.ToolTip`,
  `AutomationProperties.Name`). Evaluated once when the XAML loads.
- **Identifiers stay English.** A `Tag`, a rail destination or a tools-page key
  is an id the code switches on, never display text; translate only what is shown.
- **Kept as-is in every language**, as on Linux: technical detail from the core
  or the OS (passed into a localized sentence as an argument), the product
  name, keyboard shortcuts, and number formats such as `3 / 12` or `100%`.
- **The facade speaks too.** Every refusal or failure sentence the C# facade
  writes itself (`UserSafeError.Message`: permission refusals, stale-document
  failures, the core error categories it names, date validation, the new
  document's name) goes through `I18n.T`. A sentence the Rust core wrote and
  the facade passes through stays English, as on Linux: a page range or cut
  list the core could not read, why a document cannot be imported, signed or
  compressed, and Add PDFs warnings. So does an exception message no one is
  shown (the Organize resolvers', the signing key callback's), and the sample's
  file name, `Vitela sample.pdf`.

A missing message falls back to English, and one missing from English renders
as its key and is logged (`Trace`). The facade suite always starts in English,
checks that both files parse and define the same ids, and scans the shell's
`.cs` and `.xaml` files for every `T("…")` / `{i18n:T Key=…}` to prove the key
exists in `en.ftl`; a test that needs Spanish takes `using (I18n.Speak(Language.Spanish))`.

The Store MSIX keeps `<Resource Language="x-generate" />`; the app carries no
`.resw`, so the package declares only its default language, and the Store will list English
only until Spanish is declared. The shell picks its language from .NET's UI
culture rather than from the package's resource languages; that a packaged
build still follows a Spanish display language is not yet verified.

## Document tabs

Several PDFs can be open at once, one tab each — a port of the GTK shell's
`tabs/`. Each tab owns its own `PdfDocumentFacade`; only the active tab's is the
window's `_facade`, and its session `_session`, so per-document features are
unchanged. Parked tabs keep their open document, history, unsaved state, file
and reading position; their page widgets are rebuilt when they come back.

- **Opening.** The picker is multi-select; a drop with several PDFs and several
  command-line files (Explorer's "Open with") open several tabs. The first file
  of one action lands in front when the active tab can give way (its inline
  edit settles); the rest land in background tabs. Samples and New always get
  a tab of their own. With no document open the first file simply becomes the
  first tab. Rules: `Viewer/TabOpenRouting.cs`, `Viewer/DocumentTabList.cs`.
- **Reopening** a file a background tab holds switches to that tab. Reopening
  the file on screen reads it again from disk: at once when clean, after
  Save/Discard/Cancel when dirty.
- **Strip** (`MainWindow.TabStrip.cs`): name, unsaved marker and close button;
  hidden on Home and with no document. Ctrl+W or Ctrl+F4 closes the active tab,
  Ctrl+Tab and Ctrl+Shift+Tab cycle.
- **Switching rule.** A tab cannot be switched away from or closed while an
  operation or dialog acts on it; the click is refused with a status message.
  Late results of work started on another tab are dropped by the existing
  session-id checks (session ids are unique across tabs).
- **Writes.** Save As, Protect, Sign, Compress and Extract refuse a destination
  another tab holds, so two tabs never claim one file.
- **Recovery** is per tab: every dirty tab, active or parked, has its own entry.

`Tests/TabsSmoke.targets` drives these flows on the real core.

## Document lifecycle dialogs

Home, the editor toolbar and Ctrl+O share one native PDF picker and its
duplicate-picker guard. Opening and creating land in a tab of their own
(above), so they never replace a document; **Unsaved changes**, with Save,
Discard and Cancel, guards closing a tab, reloading a dirty file and closing the
window. The wording covers all edits, including forms, metadata and page
organization, not only annotations.

The system Close button and Alt+F4 ask about every dirty tab in turn, each
brought forward, with a close-specific explanation. Cancel, a cancelled Save
picker, a refused save or a failed write keeps the window and every document
open. Close requests during an operation are refused with a status message;
retry after it finishes. Pending inline text and submitted form
fills settle before querying unsaved work. Undoing every edit since the file was
opened makes the document clean again, as on Linux (GTK #900), and Redo makes it
unsaved once more. A save ends that shortcut, because the history survives it:
undoing past the save, or a later edit and its undo, stays unsaved. A compressed
copy, extracted pages or a split part written over a file open in any tab makes that
tab unsaved, edited or not, until it is saved. A document
restored after a crash stays unsaved until it is saved. Other facade clients
retain the tested clean-after-full-Undo default; no core or FFI contract changes.

Document-wide zoom, navigation, Save, Print and export controls are disabled when
there are no pages. A pageless session shows **The PDF contains no pages.** History
remains available to recover deleted pages. Busy gates disable history and editing
without dropping the current permission snapshot, and restore the same controls
when the operation ends. Failed replacement opens keep the prior document and its
tools; an initial failure uses the error view. `MainWindow.DocumentStates.cs` owns
this presentation independently of the bootstrap.

**Password required** keeps the same native modal during an incorrect-password
retry, clears the password and displays **The password is incorrect. Try again.**
Enter submits Open; cancelling preserves the previous document. Password values
are cleared on every attempt and when the modal ends.

Save chooses a native PDF destination (initial name **document.pdf**) before
querying signature loss. Native overwrite confirmation owns filename collisions;
the shell does not rename the chosen path after confirmation. A signed source
gets **Save anyway / Cancel** only when the core reports a rewrite would invalidate
its signature; Cancel is the default. Picker and write failures are reported in
the persistent status region. Writes replace through a temporary sibling, so a
failed replacement keeps the existing destination and pending work.

`Tests/LifecycleDialogsSmoke.targets` exercises real encrypted-sample retry and
cancellation, replacement Cancel/Discard, fresh A4 creation, actual native close
Cancel/Discard, a real signed-source warning and locked-destination write failure.
`test-lifecycle-dialogs.ps1` checks native Save-picker cancellation and
Close → Save → picker cancellation against the unchanged built-in sample, then
restores its fixture edit through Undo. Facade tests cover failed/successful writes
and stale sessions. Neither harness touches a user document.

**Protect with a password** asks for Password to open the document and Permissions
password. Its **Protect** action validates both nonempty, distinct roles inline
without reopening the modal, explaining why identical passwords are unsafe.
Enter in the first field moves to the permissions field; the second submits.
Both secret controls are cleared on exit. A signed source uses the shared
signature-invalidation warning before the destination picker; cancellation keeps
the original session. The operation captures its session and prevents system
close during its picker/write/reopen chain. The native lifecycle harness covers
the two roles, validation, secret clearing and signed-warning cancellation.

## Certificate signing dialogs

Certificate signing uses a native **Certificate password required** dialog.
An incorrect password keeps the same modal, clears the secret and explains that
PKCS#12 cannot distinguish a wrong password from an invalid file. Unlock retries
in place; Cancel clears the secret without opening a destination. **Choose a
signing identity** lists mutually exclusive identities with the first selected;
Sign requires a selection and Cancel is the default. Pending inline/form edits
settle before certificate selection. Card/token selection asks for a PKCS#11
driver DLL and a PIN (empty for the token's own authentication prompt). Computer
certificates come from the current user's Windows personal store; keys stay in
their providers and any provider authentication is handled by Windows.
`Tests/SigningDialogsSmoke.targets` checks these dialogs with an ephemeral key,
independently of the encrypted-signing and native-source regressions. It also
checks token PIN cancellation (Cancel is the default), secret clearing, and
missing-module refusal with empty and nonempty PINs. `test-editor-chrome.ps1`
cancels the actual PFX and token-module pickers and verifies unchanged sample
history and restored source controls. Physical token authentication and Windows
provider prompts still require hardware/runtime verification. The optional
`-TestComputerSigning` switch checks real personal-store identity discovery and
cancellation without signing with a user's key; it requires a usable installed
certificate. See [the Windows verification checkpoint](VERIFICATION.md) for
current runtime evidence and deferred checks.

## Share

**Share** opens the Windows share sheet (Nearby Sharing, Phone Link, mail and
any installed share target) for documents with pages. The copy is the session
as a save would write it, pending edits included, but sharing is not saving:
the session keeps its unsaved state and closing still asks. A signed source
gets the save warning reworded for sharing. Each copy goes to its own folder
under `%TEMP%\Vitela\Share`, named after the document; folders older than an
hour are swept on the next share, because a target may still be reading the
file after the sheet closes. The window has no CoreWindow, so the sheet is
reached through `DataTransferManagerInterop` by window handle.

## Autosave and crash recovery

While a document has unsaved changes, the window writes the bytes a Save would
write (pending edits and annotations included) to a private entry under
`%LOCALAPPDATA%\Vitela\recovery` every 60 seconds, only when the session or
edit revision moved. The facade serializes off the UI thread and the disk write
runs on the thread pool. The directory's access list is narrowed to the current
user. Each entry's `.lock` is held with `FileShare.None` from its first
autosave write until the entry is deleted, so the next launch offers (Restore / Discard / Not now) only entries
whose lock can be opened, never another running instance's. Encrypted or
restricted documents are never autosaved. A Save, Sign, Protect, any open that
replaces the document, a clean close, or a tick that finds nothing unsaved
deletes the entry. A restored document reopens unsaved, under its original name,
with a fresh undo history; Save pre-selects the file it came from.
Logic and tests live in `Recovery/` and `Pdf.Windows.Facade.Tests`. The opt-in
`Tests/RecoverySmoke.targets` runs edit → forced snapshot → simulated crash →
relaunch offer → Restore on the real core, entirely under `VITELA_SMOKE_OUTPUT`.

## Native printing flow

Print and Ctrl+P open the Windows print UI for documents with pages. Pending
inline text and form writes settle before preparing the output snapshot. The
shell holds its operation guard until the native task completes, preventing a
second print, document replacement or system close from retiring that snapshot.
Cancellation/unavailable UI releases the guard; failed jobs report **Printing
failed.** Preview uses 144 DPI and confirmed output uses 300 DPI independently
of viewer zoom. A raster failure keeps that page's position blank and reports it
in the status region rather than silently truncating the remaining document.

`Tests/PrintSmoke.targets` checks native shell guards, real-core preparation and
bitmap materialization, failed-raster status and retry. Printer selection,
physical output still require manual checks. `test-print.ps1` opens the actual
Windows Print UI twice for the unchanged sample, checks its full page count and
preview host, and cancels both tasks without submitting a job. It verifies that
native completion releases guards and preserves the session/history.
The FFI does not expose a print-permission query; permission-state parity remains
blocked rather than inferred from the unrelated content-edit permission.

## Find in document

Find and Ctrl+F focus the native popup's **Search document** entry. The hint is
**Case-sensitive. Press Enter to search.** Spaces in a query, leading and
trailing ones included, match any spacing or line break on the page. Enter can supersede a pending query; only the latest
session/query may publish results. Previous/Next wrap through matches and remain
disabled without results or while an operation is busy. Search reports preparation,
empty input, no matches, permission refusal, errors and the current match in the
persistent lower status region. It does not open the Tools column automatically;
the existing Windows result list remains supplementary there. The facade asks
the exported core text-extraction permission before scheduling any matching work,
independently of annotation/content-edit permission.

## Organize page cards

The **Pages** view keeps each page's thumbnail, number and actions together.
Source labels are hidden for a single origin; mixed base/blank/imported origins
show an ellipsized name with a full tooltip. Imported identities are preserved:
a block this session imported shows the picked file's name, and any other
falls back to **Imported PDF**, not an invented filename.

The primary footer is Rotate page left, Rotate page right, Delete page.
**Page actions** offers keyboard-accessible Move page earlier/later (disabled at
the boundaries) and the supplementary Windows A4 blank-page insert commands.
Native GridView drag reordering retains native insertion feedback and edge
scrolling. The Documents scroller has its own bounded, ramped edge-scroll driver;
it stops on drop, departure, busy state, view change, close or a scroll boundary.
Page commands validate their session and revision at the facade boundary. Each
move, turn or deletion is one Undo step; deleting the final page leaves an empty
grid with Undo and blank-page insertion still available.

The opt-in `Tests/OrganizePagesSmoke.targets` harness checks real-core card/source
updates, history, stale drags, busy controls, zero-page recovery and clean close.
Physical mouse drag/insertion feedback and native edge scrolling still need a
human eye check; the harness does not simulate those gestures.
`Tests/OrganizePageKeysSmoke.targets` injects real keys (SendInput): Alt+Right on
a focused card, one Undo, Alt+Left on the first card, and the card menu's
**Move page later** reached by Enter/Down/Enter, checking the core order and that
the focus follows the moved card. Leave the desktop alone while it runs.

Right-click menus open the same way everywhere (`MainWindow.ContextMenus.cs`):
a right-click, or the Menu key / Shift+F10 on the focused element, through
WinUI's `ContextRequested`. Tabs offer Save, Close and Close other tabs; page
cards Move page earlier/later, the two turns and Delete page; block cards their
row's five controls; an annotation (selected by the right-click) Edit,
Recolor, Reply, Duplicate, Lock or Unlock, and Delete; the page canvas Copy, then Highlight, Underline, Strikeout,
Add note and Edit text when that page has selected text, Rotate page left/right for the page
under the pointer (from the keyboard, the page on screen), Export as images and
Organize pages. An entry that cannot run now is disabled, never hidden.
`Tests/ContextMenusSmoke.targets` injects real input for Close other tabs, Shift+F10
on a page card plus Rotate page right, and a canvas right-click plus Rotate page
right. Leave the desktop alone while it runs.
`Tests/SelectedTextMenuSmoke.targets` runs the selected text's entries without
injecting input or taking the focus, and writes `selected-text-menu-smoke.log`.

Once a drag has selected text, a bar floats beside it with Copy, the markup colour,
the three marks, Note and, under **⋯**, Find in document and Edit text
(`MainWindow.SelectionBar.cs`). Find also takes words that wrap onto the
next line. The colour (`Viewer/MarkupColors.cs`) applies to every way of marking
text and lasts until the window closes. The bar follows scrolling and zoom,
stacks where one row does not fit, and Escape hides it without losing the
selection. `Viewer/SelectionBar.cs` holds its rules, covered by the facade
suite; `Tests/SelectionBarSmoke.targets` drives it without injecting input or
touching the clipboard, and writes `selection-bar-smoke.log`.

## Deep zoom

Past the point where a whole page no longer fits the per-page pixel budget, the
viewer stops scaling one bitmap and renders the viewport as tiles.

Three rules make that affordable, and each exists because breaking it was slow:

- **Tiles sit on a fixed grid in the page's pixel space, never on the scroll
  offset.** A grid anchored to the viewport yields a different tile set for every
  scrolled pixel, so nothing rendered can ever be reused.
- **One request covers the viewport.** `render_page_tiles` rasterizes every tile
  in a single actor job with the page loaded once — `FPDF_LoadPage` parses the
  content stream, which on a text-heavy page costs more than the raster itself.
  Tile batches also get their own lane in `PdfDocumentFacade`, so a batch and a
  full-page render never cancel each other.
- **A tiled page still gets a full-page bitmap, as a cheap bridge.** It is only
  ever seen stretched — before tiles land, and wherever one has not — so it is
  budgeted well below the page's own render target (`PageZoom.BridgeDpi`).
  Without it a page keeps whatever the last untiled zoom produced, which after a
  jump up from 10% is the minimum-DPI floor.

## First vertical

The window identifies itself as **Vitela**. Document/edit messages and print
status stay in a bottom status region, outside the document canvas. Long messages
ellipsize instead of forcing the window wider; hover over either line to read its
full text. Status lines declare polite live regions for assistive technology.

The **mode bar** across the top of the window (`MainWindow.ModeBar.cs`, ported
from Linux's `mode_bar.rs`) holds Home, Edit, Annotate, Organize, Sign and
Protect as one wrapping row of tabs above the views, next to the Vitela mark.
Home preserves the open document and offers a **Return to document** button;
document modes request a PDF first when none is open, and apply only when that
pick actually opens one. The bar stores no current mode: the checked tab is
derived from the screen on display and the tools panel's page
(`Viewer/ShellModes.cs`, unit tested), so a screen changed from anywhere else —
the palette, a Home tool, a shortcut, an open landing, Organize returning or
refusing — still shows as its mode. Protect opens its dialog over the current
screen, so it is a plain button and never the checked tab. Recent and My files
are no longer separate entries: Home shows the recent list, and **Open file**,
Home's quick actions and Ctrl+O open a PDF. The tools column has Edit, Annotate
and Fill & Sign pages with no tab strip of its own; the mode bar picks the page.
Comments is a section at the foot of Annotate, under the document properties,
listing saved comments and pending session notes. Existing controls retain their
handlers and permissions. Returning from Home or Organize restores the selected
tools page. Inactive pages take no layout space.
`Tests/ToolNavigationSmoke.targets` covers real mode-bar clicks, the busy/dialog
guard, Home and Organize returns, document replacement and unchanged edit history.
**Ctrl+Shift+H**, the zoom menu or the palette hide every annotation on the pages, for
reading, and show them again (`MainWindow.AnnotationVisibility.cs`). Reading a comment,
selecting an annotation or arming a tool shows them too. Print, thumbnails and saving
always keep them. `Tests/CommentCardsSmoke.targets` covers it.

**Ctrl+K** opens the command palette over Home, the editor or Organize: type to
find any command (English titles; English and Spanish synonyms, accents optional),
Up/Down to choose, Enter to run, Esc or a click outside to close. While open it
is modal: other Ctrl shortcuts and dropped files are ignored. A command that
cannot run now stays listed, dimmed, with its button's reason. Each entry runs
the handler its button already calls (`MainWindow.PaletteCommands.cs`); the
matcher, recents and catalog are pure (`Viewer/Palette*.cs`) and covered by the
facade suite. `Tests/CommandPaletteSmoke.targets` injects real keys: open from
each screen, search, run, recents, focus return, Ctrl+Z/Ctrl+Y in the query
leaving the document's history alone, Delete and Ctrl+End in the list reaching
nothing behind it, a row allowed since it was drawn redrawing instead of
running, and Edit from Organize keeping its own scroll. Every door into
Organize (mode bar, Home tool, palette) refuses with the same content-permission
sentence.
**Signing** appears above Form fields on Fill & Sign. Choose a `.pfx` or `.p12`
certificate, unlock it (empty passwords are accepted), select an identity and
choose a signed PDF destination. Cancel leaves the document unchanged; password
errors allow retry. The private-key handle is disposed when the flow ends.
Signing writes through a temporary sibling file, then reopens the signed PDF;
the panel shows **✓ This document is digitally signed.** This indicator detects
signature structure, not certificate trust or cryptographic validity. Signing
follows the core's signature-field permissions and is disabled while busy or
organizing. **Use card or token…** loads a PKCS#11 module; **Use a certificate from
this computer…** discovers RSA and ECDSA identities in `CurrentUser/My`. All three
sources share identity selection, signed destination and serialized reopen.
The native store signs SHA-256 digests without exporting private keys; its public
certificate chain is built offline with downloads and revocation retrieval disabled.

Encrypted signing retains protection. The core excludes only signature `/Contents`
from encryption and uses the same file key for user and owner opens. Reopening
delegates to the source handle, keeping both password roles when available.
`SigningSmoke.targets` checks the original encrypted-success assertion, password
protection, RSA/ECDSA provider signatures and generated native-source callbacks.
Core regressions additionally cover RC4, second signatures, retained text and a
structural rewrite after dual-password reopen. Physical token authentication and
vendor-driver integration still require hardware verification; this run does not
claim full source parity. Evidence is recorded in `.opencode/state/windows-parity.md`.

Annotate shows **Annotations** followed by Highlight, Underline, Strikeout, Ink,
Note, Shape and Stamp, then Previous annotation, Nudge, Grow, Restyle and Delete.
Selection actions follow the current annotation and document permissions;
Previous annotation requires a selection, matching Linux. Windows' additional
Pointer, Next annotation, Read note and numeric move/resize commands remain
available below the primary row. Document properties follow these controls.
Stroke width, Opacity and Line style beside Restyle change the selected annotation
from a menu of presets, one undo step each (`MainWindow.AnnotationStyle.cs`). While
the Ink or Shape tool is armed they set what it draws next instead, each tool with
its own style (`Viewer/DrawingStyles.cs`). Recent colors gives the selected annotation a
colour used before without opening the dialog. These styles and the recent colours are
kept between runs in `%LOCALAPPDATA%\Vitela\drawing-presets.txt`
(`Facade/DrawingPresetStore.cs`). Recolor in the
annotation's right-click menu lists the preset colours, the other recent ones and the
dialog. Ctrl+D, or Duplicate in the same menu, copies the selected annotation a step down and
right and selects the copy; dragging it with Ctrl held drops a copy where the drag ends, and Escape cancels a drag. Keep tool selected leaves the annotation tool
armed after each placement; Escape releases it. Text markup has only an opacity; notes, stamps and text boxes have none of the three.
`Tests/AnnotationStyleSmoke.targets` drives them without injecting input.
Restyle uses **Choose annotation color**, a native RGB-only Choose/Cancel dialog.
Cancellation or an unchanged choice adds no history. A chosen color commits once
against the captured annotation under the facade mutation gate; a changed,
deleted or retired target is refused. **Choose field color** shares the same
native presentation and preserves the selected field's font and size. Both
dialogs own modal state and restore inspector/annotation controls on exit.

**Document properties** is visible below Annotate, with Pages and editable Title,
Author, Subject, Keywords, Creator, Producer, Created and Modified. Text changes
are recorded immediately; there is no Apply button. Dates commit on Enter or
focus loss and accept `YYYY-MM-DD`, `YYYY-MM-DD HH:MM` or `YYYY-MM-DD HH:MM:SS`.
Invalid dates revert with a status message; empty input removes the date. Editing
preserves the original UTC offset. Component-valid metadata dates (including
future dates and February 30) match Linux rather than calendar-picker limits.
Fields follow document permissions and busy states; Undo/Redo refreshes values.

Fill & Sign exposes **Form fields**, a wrapping **Edit forms** / Text field /
Checkbox / Radio group / Dropdown row, **Field style**, and **Fill fields**.
Placement implies Edit forms; selecting another type disarms the previous type.
After placement, Edit forms stays active for selection. Click an existing field
in that mode, or focus its fill-row control while Edit forms is active, to select it for the common font,
4–400 pt size and Color inspector. Font and size changes apply immediately;
Color opens a native Choose/Cancel dialog. Structure permissions, busy state and
selection control availability. Drag a selected field on the page to move it,
or drag a corner handle to resize it; each drag is one undoable step, and a
click without movement edits nothing. The numeric position/size controls in the
field rows remain. Arming content editing or an annotation tool disarms Edit forms.

**Delete field** (or the Delete key) removes the selected field and its widgets
as one undoable step; Undo brings it back with its name, style and value. A
field the file already had is taken out of the saved PDF too, not just the
panel. A field pressed on the page leaves the focus on the page, so Delete and the
arrow keys are the field's; in its fill box, Delete edits the value. Deleting
needs the same structural permission as placing a field.

**Fill fields** records text and editable-dropdown values as they change, without
replacing the row or its keyboard focus. Checkboxes, radio export values and
fixed dropdowns use native controls; dropdowns include `(none)`. Field names are
edited in place: click and type. Enter or focus loss accepts a rename; Escape
restores the original name. Filling and renaming retain the core's distinct
permission checks. Unsupported kinds explicitly say **Unsupported field**, and
empty documents explain how to open or place fields. Clicking a field on the
canvas in Edit forms brings its row into view. Undo/Redo refreshes the rows.

Native regression checks: after opening the unchanged built-in sample, run
`powershell -File apps/windows/test-metadata.ps1` to exercise Properties text,
date normalization/rejection and Undo/Redo. The opt-in
`Tests/FormToolbarSmoke.targets` entry point exercises mode/type exclusivity,
the shared inspector with real-core font/size changes, canvas move/resize and
field delete with undo,
history and permission gates. `Tests/FormFillSmoke.targets` verifies immediate ordered typing, row/focus
preservation, native name accept/cancel, checkbox/radio/dropdown changes and
unsupported/empty/permission/busy/stale-row states against the built-in sample.
These harnesses never save a user PDF. Rebuild normally after any replacement-entry-point harness before
launching the app for use.

The **Comments** section has one card per comment, by page, saved or pending: its
text, author, date and replies. Click the text to reveal its rectangle and read it
whole, which works without annotation-edit permission. With it, a card resolves or
reopens the thread, replies, edits or copies the text, locks it against accidental
changes and deletes the thread, each as one undo step. Comments from an added PDF
are read-only. The search above the cards keeps those holding every word typed, in the
comment, its replies or their authors, whatever the case and accents
(`Viewer/CommentSearch.cs`). Filter keeps those with any value picked in each of author,
page, colour and type (`Viewer/CommentFilter.cs`). A page heading counts its shown
cards and goes to the page. Delete in the header removes every shown thread as one
step after asking, and says which it kept: locked, certified or read-only
(`Viewer/CommentRemoval.cs`). Export writes a review summary, as Markdown or CSV, of all
of them or the shown ones (`Viewer/CommentSummary.cs`); it needs the permission to copy
text. Flatten annotations, in the same menu, saves a copy with them drawn into its
pages. Deleting a comment the file carried redraws its page, since the page itself
paints it. `Tests/CommentCardsSmoke.targets` covers the cards.

Edit now shows an **Edit PDF** heading, an availability notice and separate
**Text** and **Images** cards with wrapping icon-and-label controls. The notice
explains missing documents, permission refusal, empty PDFs and busy states;
it disappears entirely when editing is available. All content commands are
disabled while the document is busy. Numeric move/resize commands remain below
the cards. This is a presentation step, not complete Linux editing parity:
insertion and image deletion/replacement still use the existing Windows dialogs.
**Delete text** now targets the run whose inline editor is open, without a
selector dialog. It is disabled until a run is opened; its hint follows that
target. Clicking Delete preserves the editor target and keyboard Tab access.
Deletion discards keystrokes not yet recorded, remains undoable, and is not
secure redaction. Deleting a run after a recorded retype amends that pending edit
into a removal, matching Linux; one Undo restores the original text from before
typing, and Redo removes it again. The shared core retains the original snapshot
for validation and saving, including when the retype substituted the font.
Inserted text can be reopened and retyped before saving; further typing amends
the same insertion, so one Undo removes it and Redo restores its latest text.
Escape cancels only that retyping and keeps the insertion. Deleting a pending
insertion remains disabled, matching Linux. Repeated moves of existing runs amend
one movement command. Moving newly inserted text updates that insertion, including
after retyping; one Undo removes it and Redo restores its latest text and position.
Existing text with a pending movement is refused before opening the inline
editor, with the same save-and-reopen guidance as Linux. Newly inserted text
remains retypable after movement because both edits amend its insertion.

Home starts with **Search recent files and tools** and **Open file**; its separate
search filters tool labels without running a document text search. Ctrl+O works
from both Home and the editor; Ctrl+S and Ctrl+P still target the open document
when Home is showing. The Home body scrolls on both axes in small windows.

The Tools card keeps GTK's six destinations and descriptions in the same order,
with a distinct accent per tool. Edit/Annotate/Sign reveal the corresponding tools
page; Organize opens the page grid; Compress and Protect use their existing dialogs.

Compress PDF shows the opened source byte size (decimal kB/MB), followed by the
Lossless, Balanced (default), and Small presets with their full descriptions.
New blank sessions have no source file size; the dialog says so rather than
predicting a saving. Pending inline text and field writes settle before output;
an unresolved text edit refuses the flow. Signed sources use the shared
signature-loss warning with Cancel as the default, even when there are no edits.
Compression reports measured uncompressed/compressed sizes before asking for a
native Save destination; no-gain results open no picker. Cancelling or writing a
copy never replaces the current session or its Undo history.

Export pages as images offers All pages (default), Current page, or Pages with
a `1-3,7` range entry enabled only for that choice. PNG/JPEG and 72–400 DPI
(150 default) are validated in the same dialog before a native folder picker.
The flow settles pending inline/field writes and guards against replacement or
close while selecting a folder. Each page reports progress; the first render or
write failure stops the export and reports the completed count. Existing files
keep Windows' safe unique-name policy, and the live session/history stay intact.

Extract pages opens a focused Pages to extract entry (`1-3,7`) with the current
document page-count hint. Empty/invalid ranges remain in the same dialog with
the shared-core error. Extraction/rewrite refusals appear before the dialog;
pending inline/field writes settle before output. A native Save picker owns the
destination/overwrite choice, and the new PDF is written through a temporary
sibling file. The source session and history are unchanged. For a signed source,
the completion status explains that the extracted signature no longer verifies;
there is no misleading preflight signature-loss modal for the untouched source.

Split PDF asks for cut points after pages (`3,7`) with a focused entry and the
page-count/new-file hint. Invalid cuts stay in the same modal. After the native
folder picker, one Cancel-default confirmation counts all existing part names
before any write; Replace keeps the planned names instead of silently adding
suffixes. Each complete temporary part replaces its destination; a failure stops
the chain and keeps earlier complete parts. Progress and the final folder/count
summary do not change the live session/history; signed parts receive the same
post-write invalid-signature explanation as Linux.
With no document open, a destination first requests a PDF. Cancelling that picker
does not arm a tool or claim a new navigation destination.

**Quick actions** offers New blank PDF, Open file… and Open the sample. New blank
PDF shares Ctrl+N's existing unsaved-changes guard and creates one A4 page through
the facade. The Keyboard shortcuts card lists Open, New, Save, Find and Print.

The welcome area offers **Select file**, accepts a PDF drop, and opens the picker
when its background is clicked. The drop highlight clears when the drag leaves or
completes. Non-PDF drops on Home report that only PDFs can be opened there; image
drops on an editor page still use the existing stamp workflow.

**Recent** reads the Windows desktop's shared Recent shortcuts, showing up to
eight existing local PDFs grouped by Today, Yesterday and Earlier. Successful
file opens register with that OS-owned history; Windows privacy settings still
govern it. The shortcut update time supplies the opened date. Cards render their
first page independently of the editor session; encrypted/unreadable thumbnails
leave a placeholder and never prompt for a password. Search filters file names
and hides empty groups.
A card's context menu (right-click, Shift+F10) or the Delete key offers **Remove
from Recent**. That never edits the shared OS history, which Explorer reads too:
Vitela records the path and time in `%LOCALAPPDATA%\Vitela\hidden-recents.txt`
and skips an entry whose shortcut is no newer than its removal, so the card stays
gone across restarts and returns only once the document is opened again, here or
in any other app.

With the app showing Home (or none running: the script then starts the Debug
build in English), run
`powershell -File apps/windows/test-home.ps1 -TestPicker` from the repository root
for the UI Automation smoke test. It checks
the initial screen, recent-card cap, no-match filtering and picker cancellation,
then restores the search text. It never opens a recent user document.
On a freshly launched instance, add `-TestSample` to check the built-in sample
quick action and Home/editor session preservation. That opt-in replaces the
current document; do not use it with work in progress.

The editor lays out like the Linux shell: Pages on the left, the canvas in the middle and Tools on the right.
Each side column has its own divider and toolbar toggle (**Pages**, **Tools**). Dragging a divider past the
column's minimum folds it instead of clipping its controls; the divider stays on screen, so dragging back
unfolds it, and the toggle reopens at the last width. Focused dividers also respond to Left and Right.
The canvas absorbs window resizes; the column rule lives in `Viewer/SideColumn.cs` and is unit tested.

The editor toolbar wraps whole Document, Output, History, Position, Zoom, Fit,
Panels and Find groups, in Linux's order. Every mode-bar tab, tool tile, toolbar,
Edit and Organize icon is the shared `assets/icons` drawing Linux uses, tinted
per role (`MainWindow.Icons.cs`, `Viewer/ShellIcons.cs`): neutral, accent and
muted follow the palette in both themes, a disabled control's icon goes muted,
and the icons stay out of the accessibility tree so buttons keep their own
names and shortcut tooltips. **Open sample** keeps its three-entry native menu.
Windows' extra page-navigation and document commands remain in separate groups.
**Find in document** opens a native flyout with the query, previous/next match
buttons and case-sensitive hint; Ctrl+F opens and focuses it, also from Home when
a document is retained. Existing search results remain in the tools column.

**Panels** shows or hides the right-hand column to give the document more room.
Fit width and Fit page adjust to the available space; a custom zoom stays fixed.
The column scrolls vertically so expanded properties, form fields and search
results remain reachable in short windows. Hiding it preserves the panel contents
and selections; the visibility choice survives opening another document. Running
a search opens the column again to display its status and results. This is a
window layout choice and does not change the PDF or its undo history.

Drag the divider beside the panels to adjust their width, or focus it with Tab
and press Left to widen or Right to narrow them. The width ranges from 300 to
600 DIPs, leaving at least 240 DIPs for the document when the window has room.
A smaller window temporarily limits the panel width; expanding it restores the
requested width. Hiding the panels or opening another document also preserves
the width for this window.

The current vertical opens a local PDF — either through the file picker or the
**Open sample** button, which loads the shared sample document copied beside
the executable as `Assets\vitela-sample.pdf` (see
[`assets/README.md`](../../assets/README.md)) — lazily renders its pages, and
supports case-sensitive text search. Selecting a result navigates to its page and highlights the
matching PDF-space character geometry. CI runs in
`.github/workflows/windows.yml`: the Rust workspace on a Windows runner, the
facade suite, and a full shell build (native dll + regenerated bindings +
MSBuild).

The current shell also edits document properties and can protect a saved copy
with AES-128 encryption. Protection asks for distinct open and permissions
passwords, warns before invalidating an existing signature, writes through a
temporary destination, and reopens the protected bytes with the new open
password.

Search selects the first result automatically. **Previous match** and **Next
match** move through the results with wraparound, scrolling to the selected
page. All matches are highlighted; the selected match has a stronger accent.
The status shows the selected match number and the submitted query, even if the
search box is edited afterward.
Press Enter in the search box to run the same search as **Find**.
The search box indicates that matching is case-sensitive; while a query runs,
the status names it, and an unsuccessful search reports which query found no matches.

The **Pages** panel lists every page of the open document. Select a page to jump
to it without searching; the selected row follows the page at the top of the
viewport when scrolling or navigating through search results. The list uses the
current zoom and page order, including after organizing or undo/redo. Navigation
does not change the PDF or its history, and is disabled while organizing or busy.

**Go to page** (Ctrl+G) jumps directly to a numbered page, even with the panels
hidden. Enter a whole number from 1 through the document's page count. The dialog
starts at the current viewport page; Cancel keeps the current position. Navigation
uses the current zoom and preserves undo/redo. Opening another document or changing
the page order while the dialog is open invalidates the request.

**Previous page** and **Next page** move one page from the page at the top of
the viewport, using the current zoom even when the panels are hidden. They do
not wrap: Previous is disabled on the first page and Next on the last. Both
are disabled without a visible document, while busy, organizing or showing a
modal dialog. Scrolling updates their availability; navigation preserves PDF
contents and undo/redo.

**First page** and **Last page** jump to either end of the document with the
current zoom and panel visibility preserved. First is disabled on the first
viewport page and Last on the last; both are disabled for a single-page document
and use the same busy, organize and modal guards as Previous/Next. These jumps
do not change PDF contents or undo/redo.

The page buttons also support **Ctrl+Up** (Previous), **Ctrl+Down** (Next),
**Ctrl+Home** (First) and **Ctrl+End** (Last). Their tooltips display the shortcuts;
they use the same current-viewport navigation and availability as clicking the
buttons, including when the panels are hidden.

**Resize image** lists the content images on the page at the top of the viewport.
Choose an image and enter its width and height in PDF points; its origin stays
fixed. Resource images and inline images use the same Rust resize command.
Dimensions must be finite and positive. At an odd angle one side follows the
other. The edit requires content-edit permission
and a document that can be fully rewritten; it refreshes the preview and supports
undo/redo. Save to keep the change. Reopen the dialog after any intervening edit.

**Move image** uses the same image list on the visible page. Enter X and Y in
PDF points (X increases rightward, Y upward) to move the image without changing
its dimensions. Coordinates must be finite; zero and negative values are allowed.
Moving uses the same permission, preview, undo/redo and snapshot checks as resizing.
The core refuses a second geometry edit on the same image while the first is
pending. Save first, then reopen the dialog; rereading alone does not clear it.

**Delete image** removes the image selected on the canvas (Edit content armed,
click an image). Resource and inline images use the same Rust command, with
preview refresh and undo/redo. Deletion requires content-edit permission and a
full rewrite. It is disabled until an image is selected and while the selected
image has a pending edit; the Images card hint says which. A selection made
before an edit on another page is re-read at click time rather than refused as
stale. Save to keep the deletion.

**Replace image** swaps the image selected on the canvas for a PNG or JPEG. The
chosen image keeps its position and dimensions; a different aspect ratio
stretches to that rectangle. Rust checks the image before the picker opens and
again at submission, including on imported pages. Every encoding is replaceable:
undo drops the queued replacement, so the original comes back exactly as the
file stored it. A pending move or
resize disables Replace until a save; the image can still be dragged, resized
or deleted again, each folding into the queued edit as one undo step, and the
selection frame follows the image to where it now is. Replacement requires
content-edit permission and a full rewrite, refreshes the preview and supports
undo/redo. Save to keep the replacement.

**Shapes** (B25 T-206) are the lines and boxes a page draws with vector
operators — a table's frame, a rule under a heading, a shaded panel. With Edit
content armed, every shape gets a faint dotted outline. Click a line, or the
border of a box, to select it: drag to move it, drag a corner handle to resize
it, and press Delete (or **Delete shape** in the Shapes card) to remove it.
Text outranks a shape, so a click on a cell's text inside a frame still retypes
the text, and an outline is hit only near its edges. Resizing rewrites the
path's coordinates, so the line width does not change, and the text inside a
frame is neither scaled nor moved. A rule stays a rule: it can be stretched
along its length but not made taller. Unlike images, a shape can be dragged
again straight away without saving. The core folds the second edit into the
first, so the save replays one edit per shape, but each edit is still an undo
step of its own. Clipping
paths (`re W n`) are not shapes and are never offered.

**Text blocks** (B25 T-207). A report generator often paints one phrase with
several operators, so "PRESUPUESTO Nº 3.725/1" can be three runs. The core joins
runs on one line, in one font and no more than a space apart, into a block, and
Edit content outlines blocks instead of fragments, and text works like a text
box in a slide editor: a click selects a block, Delete removes the selected
block, and a double-click (or F2) opens the editor over the whole block with its
full text. The first run receives the new text while the others are removed, and
typing stays one undo step. Press and drag a block more than a few pixels to move
all of its runs together, also as one undo step; it stays selected where it lands. Moved text is painted on top of everything else on the
page and outside any clip its field had, so it cannot vanish under a later
picture or outside a report field's box. Delete in a block editor removes the
whole block. A block
that already has an unsaved move cannot be retyped, and a retyped block cannot be
moved, until the document is saved; the status line says so. Lines stacked into
a paragraph are still separate blocks.

**Delete text** lists the text runs on the visible page, with their text and PDF
coordinates. Choose a run and confirm deletion; the PDF preview refreshes and
undo/redo restores or reapplies it. Deleting does not substitute composite fonts.
It requires content-edit permission and a full rewrite. Reopen the dialog after
any intervening edit. Save first if the run already has a pending edit, and save
to keep the deletion. This is content editing,
not secure redaction.

**Move text** lists text runs on the visible page and moves the chosen run to
X/Y coordinates in PDF points (X increases rightward, Y upward). Its text, font
and size remain intact, and other runs stay in place. Coordinates must be finite;
zero and negative values are allowed. The edit refreshes the preview and supports
undo/redo under the same permission and full-rewrite checks as Delete text.
Reopen the dialog after any intervening edit. Repeated moves retain the original
snapshot and share one Undo step; Redo restores the latest destination. Save and
reopen first if existing text has been retyped, and save to keep the new position.
Newly inserted text can be moved and retyped before saving; those changes update
the insertion while preserving its font and size, rather than stacking commands.
The core refuses runs painted by the double-quote spacing operator.

**Insert text** is a toggle, as on Linux: arm it (this also arms Edit content)
and click the page to open a blank outlined box there. Type one line and press
Enter, click elsewhere or move focus to insert it as real page content, not an
annotation; Escape or an empty box records nothing. The text is 14 pt Helvetica
whose box's bottom-left corner sits at the click. The toggle stays armed for the
next insertion until it is clicked again or Edit content is turned off; a click
on an existing image still selects the image. Each insertion uses a fresh font
resource so existing fonts and other pending insertions are preserved.
Characters outside the font's WinAnsi encoding are refused by the core and the
reason appears in the status line. Insertion refreshes the preview and supports
undo/redo; it requires content-edit permission and a full rewrite. Save to keep
it.

**Insert image** is the image twin of Insert text: arm it and click the page,
then choose a PNG or JPEG. It is added as real content, not a stamp annotation,
with its top-left corner at the click; the shared core preserves its proportions
with a longest side of 144 pt, as on Linux. Insertion refreshes the preview and
supports undo/redo; it requires content-edit permission and a full rewrite. Save
to keep the image.

**Export images** writes pages of the open document to separate PNG or JPEG
files in a chosen folder: all pages, the current page, or a typed range such
as `1-3,7`, at 72–400 DPI (150 by default). The range grammar, the file names
and the oversized-page check are the core's (`pdf-ffi`'s `export` module), so
this shell and the GTK one agree on all three. Every choice is checked while
the dialog is still open, and a document whose permissions forbid extraction
is refused there too. Existing files are preserved: name collisions receive a
unique suffix. Export stops at the first failed page and reports how many
were written; the open document remains editable.

**Extract pages** prunes a typed range of pages (the same `"1-3,7"` grammar as
Export images) into a new, self-contained PDF, written through a temporary
destination like Save. Nothing about the open document changes: the prune
runs against a clone, sharing the core's cut (`pdf_document::prune::prune_to`)
with the Linux shell's own Extract chain rather than reimplementing it. Two
gates are checked before the destination picker even opens: the document's
extraction permission (`/P` bit 5, the same bit Export images asks) and
whether it can survive a full rewrite at all — an encrypted document opened
with only one of its two passwords cannot be re-encrypted, so it cannot
produce a new page set either. A signed source is written anyway (extraction
never blocks on a signature the reader is not being asked to break), but the
status line says its signature no longer verifies.

**Split PDF** cuts after selected pages (for example `3,7` produces three
PDFs). The cut grammar, boundaries and file names come from the same Rust core
used by Linux; each part is extracted from the open document without changing
it. Parts are written through temporary files into a chosen folder. Existing
part names require one counted Replace/Cancel confirmation before any writes;
Cancel is the default. A failure reports how many parts were completed and keeps
those complete files. A signed source produces parts with signatures that no longer
verify.

**Organize pages** opens a dedicated full-width screen, replacing the editor
toolbar, canvas and side columns without discarding their layout preferences.
Its wrapping header presents **Undo**, **Redo**, **Add PDFs**, **Extract**,
**Split**, and **Save**, in that order. History and output actions reuse the
editor's commands and enabled-state owners; **Return to document** restores the
editor and the same session. Page edits lock navigation and header commands
until the shared facade finishes the edit.

**Add PDFs** picks one or more PDFs and appends every page of each, through the
FFI's two-phase batch import, matching Linux: `prepare_import` checks each source
without editing the document, then one `import_prepared` applies the whole pick
as **one undo step**, all or nothing. Progress counts prepared files (`N of M
PDFs`); **Cancel import** discards the prepared sources without changing pages
or history. Cancellation is disabled once the atomic apply begins. A locked
file asks for its own password (wrong ones re-ask); any other refusal — the
document's permissions, a source that forbids copying, something the core
cannot graft — stops the rest with the core's own reason. Pages the core had to
alter on the way in (a renamed form field, a dropped link) are listed in one
Cancel-default **Import anyway** confirmation before any pages are added. The
Documents view and page-card source labels name an imported block after the file
it came from.

The opt-in `Tests/ImportPdfsSmoke.targets` harness checks real-core multi-file
import, one undo/redo for the whole batch, cancelled/failed preparation preserving
history, warning confirmation, block names, rendering, an encrypted source's
password cancel/retry and a save round trip. It also deletes the final destination
block, imports into that zero-page session, and checks one Undo/Redo back to empty
and recovered pages. A real encrypted destination opened with its user password
checks permission refusal before the picker, unchanged pages/history, and control
restoration; direct facade apply must return the same refusal. The harness is built
and run like the Documents harness below. The file picker and visual presentation
of the password dialog, progress bar and Cancel still need a human eye check.

Organize opens on **Documents**; **Pages** switches to the individual-page grid.
Each document card shows a stacked first-page cover, its source name, page count
and current range. Split source runs display **Part 1**, **Part 2**, and so on.
Drag a document into a highlighted gap to move all its pages, or use the keyboard-
accessible **Move up**/**Move down** buttons. The first/last boundary moves are
disabled. **Rotate left**, **Rotate right**, and **Delete** act on the whole block;
each operation is one undo step. Cards rebuild from core-derived blocks after
edits/history, and stale cards cannot mutate a different layout or document.
Deleting the final document block leaves an empty Documents view; **Undo** or
adding a blank page recovers it. The existing individual-page deletion command
still refuses to remove the last page. Controls are disabled through mutation
and card refresh, not merely until the native call returns.

The opt-in `Tests/OrganizeDocumentsSmoke.targets` harness checks real-core range
operations, one-step Undo/Redo, zero-page deletion/recovery and split source parts.
Build it with full MSBuild and `-p:CustomAfterMicrosoftCommonTargets=<absolute
targets path>`, set `VITELA_SMOKE_OUTPUT` to an existing scratch directory, then
launch the app. Rebuild normally afterward. Mouse drag-gap highlighting and
placement, narrow-window wrapping and both themes still require visual checks.

Run `powershell -File apps/windows/test-organize.ps1` with the unchanged built-in
sample open to verify the dedicated screen, header gates, real-core blank-page
insertion, Undo/Redo, restored page count and return/reentry. The smoke never
writes the sample to disk or edits a user document; it ends back in the editor
with the added page undone (and available through Redo).

In **Organize**, **Add blank A4 page** appends a portrait page, while **Add
landscape A4 page** appends a horizontal one. Each page card can also insert
either orientation immediately before itself. Each insertion is one undoable
edit. The Rust core assigns its page ID and checks page-assembly permissions;
the preview is rebuilt and the new thumbnail loads asynchronously. Save the
document to keep the added page.

A "Form fields" panel fills in the AcroForm fields a document already has —
text, checkboxes, radio groups and dropdowns — gated on the fill permission
(ISO 32000-1 bit 6) rather than content editing. Each fill rebuilds the
preview, so pdfium paints the value from the regenerated appearance; the shell
draws no overlay of its own. The panel can also place single-line text fields,
checkboxes, two-option radio groups and non-editable dropdowns on a page.
New radio groups and dropdowns start with "Option 1" and "Option 2", as on
Linux. The core assigns each field's name and ID; placement is undoable and
requires both annotation and content-edit permissions. Click to use the default
size, or drag to define a field's rectangle in either direction.
Field names can be edited in the panel; renaming also requires both permissions,
while documents that permit only filling keep their value controls available.
Text fields and dropdowns can also have their font family (Helvetica, Times
Roman or Courier), size (1–72 pt), and text color changed independently in the
panel. Styling is undoable and requires the same structural permissions as
renaming. The color picker records one edit when it closes.
Existing fields can also be moved by editing their X and Y coordinates in PDF
points. Moving preserves the field's size and is undoable under the same
structural permissions as renaming.
Their width and height can be edited in PDF points without moving their origin.
Resizing requires finite, positive dimensions and the same structural permissions;
it is undoable and refreshes the page preview.

Annotation tools show a pressed state while armed. Only one can be active;
click it again, or choose **Pointer**, to disarm it. Placing an annotation
returns to pointer mode, including a refused placement. Entering text editing,
placing a form field, organizing pages or opening another document also clears
the active annotation tool. Choosing a tool does not change the PDF or its
undo history.

**Resize annotation** sets the selected annotation's width and height in PDF
points, keeping its bottom-left PDF-space origin fixed. Dimensions must be finite
and positive; stamps stretch to the new rectangle. Ink has no rectangle and cannot
be resized. The edit requires annotation-edit permission, refreshes the overlay
and records one undo step. Cancel or unchanged dimensions preserve history,
including redo. Save to keep the change.

**Move annotation** sets the selected annotation's bottom-left X/Y in unrotated
PDF points (X increases rightward, Y upward), keeping its size. Ink uses the
bottom-left bounds of its points and moves every point by the same offset.
Coordinates must be finite; zero and negative values are allowed. The edit
requires annotation-edit permission, refreshes the overlay and records one undo
step. Cancel or an unchanged position preserves redo. Save to keep the change.

**Note** asks for text after you click or drag to choose its rectangle. Notes
accept multiple lines; **Add** becomes available when the text is not blank.
Cancel closes the prompt without creating an annotation or an undo step. Adding
records one undoable edit through the core; save to keep the note.

**Text box** puts visible text on the page. Click to hang a 200 x 50 pt box from the
click point (kept on the page), or drag to draw the box; the dialog takes multiple
lines and **Add** is available when the text is not blank. The core wraps the text
(Helvetica, 12 pt, black, no border) and the overlay draws the core's own lines, so
what you see is what the saved file paints; it turns with a rotated page and clips to
the box. A character the PDF font cannot show (CJK, for example) keeps the dialog
open, names the character and keeps your text. Select a box to move it, resize it
(the text rewraps; it cannot go below one glyph wide and one line high), delete it, or
**Edit text box** to retype it in the same dialog: each edit is one undo step, and
saving the same text records nothing. Everything needs annotation-edit permission.
Save to keep it: the file gets a standard `/FreeText` annotation with an appearance
stream, so other viewers show it. Text boxes in files opened from elsewhere stay as
the PDF painted them and are not editable. Double-clicking a box to edit is not wired;
use the button.

**Stamp** asks for a PNG or JPEG after you click or drag on a page. The image
fills the chosen rectangle; a different aspect ratio stretches to fit. Cancel,
unreadable files and invalid images create no annotation or undo step. A successful
placement selects the stamp and displays its image, with move, resize and undo/redo
available. Save to keep it. Dropping an image or pasting a clipboard bitmap keeps
its existing proportional default placement.

**Draw signature** (Fill & Sign page, T-088) opens a white pad you sign on with the
mouse, a pen or a finger. **Use** stays disabled until there is a line; **Clear**
wipes the pad; Cancel arms nothing. The strokes become a transparent PNG with black
round-capped ink, cropped to the ink plus half a stroke (long side at most 1200 px),
and arm the same image Stamp the picker uses: the next click on a page places it
through the core's stamp placement, which keeps the proportions, and it lands
selected with its picture. Arming releases any other armed tool, form-field
placement or content editing; choosing a tool by hand, or leaving the Fill & Sign
page, disarms it. A PNG that is ready after another document opened arms nothing.
The stroke → PNG step is shell-side (no WinUI render target, so it is unit-tested)
because the core's stamp builder takes encoded image bytes, as on Android.
**Remember on this PC** is ticked by default and keeps the PNG at
`%LOCALAPPDATA%\Vitela\signature.png` — local, never roaming — written to a
`.partial` sibling and moved over. Unticked, the signature is used once and any
saved one is kept. With a saved signature, **Draw signature** first offers it:
**Use**, **Draw new** or **Delete** (no confirmation). `Tests/DrawnSignatureSmoke.targets`
runs the arming, placement and disarming rules in real WinUI; the pad's pointer
drawing is not automated. The offer opens with the keyboard focus on **Use**
(**Draw new** when the picture does not decode), never on **Delete**, so Enter
never forgets the signature; `Tests/SavedSignatureFocusSmoke.targets` injects a
real Enter for both cases without touching the remembered signature.

Select a note created in the current session with **Previous annotation** or
**Next annotation**, then choose
**Read note** to view its multiline text in a read-only dialog. Reading also works
when annotation editing is forbidden, and does not change the PDF or its history.
The dialog preserves the core's text, including blank note snapshots. Saving
keeps session notes available to read. After closing and reopening a PDF, existing
annotations are preserved in the file but are not yet listed by the core's session
snapshot, so this control cannot select those notes.

Resting the pointer on a note with text also shows that text in a tooltip, without
selecting it. Notes with blank text show none, and no tooltip appears while organizing,
busy, dragging, or behind a dialog.

If Windows cancels a page gesture or the page loses pointer capture, its pending
annotation drag or form-field placement is discarded without an undo step. An
armed tool stays available for another attempt. Text selection stops extending
and retains the last sampled range.

Drag on page text in Pointer mode, then press **Ctrl+C** to copy it. Selection
and copying each recheck the core's extraction permission, independently of
content/annotation editing. A refusal clears the selection and reports the
reason; copying without selected text reports what to do. Ctrl+C in an editable
control keeps its normal text-control behavior. Character and content loads
invalidated by an edit or history change cannot publish stale page data; failed
content parses can be retried by clicking again.

Leaving and reentering Edit content cancels obsolete asynchronous click requests.
An in-flight bitmap paste retains the page/center captured at invocation, not the
page reached by scrolling while the clipboard is being read. A page drop/paste
whose target session or page layout was replaced is ignored; busy/modal states
cannot accept a late image insertion. Drops classify the first local file by
content signature rather than filename: PDF content opens the document and PNG/JPEG
content dropped on a page becomes a stamp. Physical OS drag/drop gestures remain
outside the automated harness.

The opt-in `Tests/SelectionSmoke.targets` native harness checks actual sample
selection/highlights, actual clipboard output, refused/empty copying,
same-session stale-load disposal and obsolete inline-editor requests. Full Canvas parity
is not claimed: text movement/insertion amendments need FFI support, and content
image gestures and click-to-insert presentation still need shell work.

**Previous annotation** and **Next annotation** cycle through the document's
annotations in their snapshot order, wrapping at either end. With nothing
selected, Previous starts at the last annotation and Next at the first.
The viewer reveals the selected annotation, including on another page or outside
the zoomed viewport, using the page's current rotation and scale. These controls
also work when annotation editing is forbidden, and let you select an annotation
hidden under another without changing the PDF or its undo history.

Build the native library and regenerate its matching bindings before building the
WinUI app:

```powershell
./build.ps1
& (& "${env:ProgramFiles(x86)}\Microsoft Visual Studio\Installer\vswhere.exe" -latest -requires Microsoft.Component.MSBuild -find MSBuild\**\Bin\MSBuild.exe | Select-Object -First 1) Pdf.Windows/Pdf.Windows.csproj -restore -p:Configuration=Debug -p:Platform=x64
```

`dotnet build` cannot build this project: it fails to load the PRI packaging
tasks WinUI needs, so the shell must go through Visual Studio's MSBuild — which
is what `windows.yml` resolves with `vswhere` too. The build also fails with
MSB3021/MSB3027 while an instance of the app is running and holding `bin/`;
close it first.

`build.ps1` uses the pinned `uniffi-bindgen-cs v0.11.0+v0.31.0` installation to
generate bindings from the exact `pdf_ffi.dll` it copies beside the app. The
generated source and native DLL are local build artifacts and are not committed.

Facade behavior is checked without a WinUI runtime dependency:

```powershell
dotnet run --project Pdf.Windows.Facade.Tests/Pdf.Windows.Facade.Tests.csproj
```

## Inline text deletion runtime smoke

`Tests/ContentDeleteSmoke.targets` replaces the entry point with an opt-in native
test. Set `VITELA_SMOKE_OUTPUT` to an existing directory, build with
`-p:CustomAfterMicrosoftCommonTargets=<absolute path to ContentDeleteSmoke.targets>`,
then launch the app. It writes `content-delete-smoke.log` and exits. It checks the
inline target and hint, click-focus/Tab properties, busy and synthetic permission
gates, discarded unrecorded typing, real deletion/undo/redo, deletion after a
recorded retype with one-step original restoration, and saved-PDF reopening.
It does not simulate an actual pointer click or claim
full Linux editing parity. Rebuild without that property before normal use.

## Text movement runtime smoke

`Tests/TextMoveSmoke.targets` replaces the entry point with an opt-in native test.
Set `VITELA_SMOKE_OUTPUT` to an existing directory, build with
`-p:CustomAfterMicrosoftCommonTargets=<absolute path to TextMoveSmoke.targets>`,
then launch the app. `text-move-smoke.log` must start with `PASS`. It drives the
real Move text dialog twice, including native preview refresh, stale-target
refusal, cancel/no-op, Linux-compatible refusal to reopen a moved existing run
for retyping, one-step Undo/Redo and final-coordinate save/reopen. It also
click-inserts text, moves it, reopens it through canvas hit-testing to retype it,
moves it again and verifies one insertion Undo/Redo and final save/reopen.
Rebuild without that property before normal use. Physical pointer gestures are
not exercised by this harness.

## Canvas insertion runtime smoke

`Tests/CanvasInsertSmoke.targets` replaces the entry point with an opt-in native
test. Set `VITELA_SMOKE_OUTPUT` to an existing directory, build with
`-p:CustomAfterMicrosoftCommonTargets=<absolute path to CanvasInsertSmoke.targets>`,
then launch the app. It writes `canvas-insert-smoke.log` and exits. It checks
that the insert toggles arm Edit content and exclude each other, that a miss
click with Insert text opens a blank box at the click, that Escape and an empty
box record nothing, that a commit records exactly one undoable run which saves
at the click, that the pending run can be hit-tested and retyped repeatedly with
one Undo/Redo, that cancelling a recorded retype preserves its insertion, and
that the final text survives save/reopen. It also checks the Images card's
Nothing/Ready/pending states (the pending state
is synthetic), Delete on the canvas selection with one undo, re-reading a
selection made stale by an edit on another page, and that leaving Edit content
disarms the insert kind. The press is driven through the canvas gesture handler,
not a physical pointer, and Insert image's native picker is not automated.
Rebuild without that property before normal use.

## Path edit runtime smoke

`Tests/PathEditSmoke.targets` replaces the entry point the same way and writes
`path-edit-smoke.log`. It opens a one-page table (a stroked frame, a rule and
one text run) and drives the canvas gesture handler to check that a click on
the cell text opens the text editor rather than selecting the frame, that a
click on the border selects it, that a drag moves it, that a corner drag right
after resizes it with no save in between, that Delete removes the rule and one
undo restores it, and that the save reopens with the moved, resized frame and
the rule. As with the other smokes, the press is not a physical pointer.

## Text block runtime smoke

`Tests/TextBlockSmoke.targets` replaces the entry point the same way and writes
`text-block-smoke.log`. It opens a heading written as three show-text operators
beside a separate "Total" column, and drives the canvas gesture handler to check
that the heading reads as one block, that a drag moves the whole block and one
undo puts it back, that a click selects the block and a double-click opens one
editor over it, that Delete on the selection removes the block, that two writes
while typing are one undo step, that Delete in a block editor removes the block
and one undo restores it, and that the save reopens with the retyped block as one
run. As with the other smokes, the press is not a physical pointer.

## Bold, italic and underline for existing text

The Edit page's Text card has B, I and U toggles, and Ctrl+B / Ctrl+I / Ctrl+U
do the same in content-edit mode. They act on the open retype editor's text,
else the selected block, else every run of a multi-selection, and show the
first run's look as the core reads it (a restyle not saved yet included). A
bold or italic that is the run's own font, with no plain version on the page,
shows pressed and disabled with a tooltip saying why. With text selected in the
editor only the runs it covers whole are restyled; a selection inside a run, or
part of text already typed in, is refused with a status message. Because this
editor writes as the reader types, a restyle of its whole text commits it and
opens it again over the restyled text in its new weight and slant; a restyle of
some of its runs leaves the block selected.

`Tests/TextStyleSmoke.targets` replaces the entry point the same way as the
other smokes and writes `text-style-smoke.log`, driving the toggles through the
real handlers and the real core and checking the save.

## Multi-item selection (B25 T-208)

With Edit content armed, a press on empty page drags a dashed marquee that
selects every text block, image and shape it touches. SHIFT+click adds or
removes one item (extending a single selection already made), and SHIFT+drag
on empty page adds the marquee to the selection. A drag inside the dashed box
moves every member; Delete removes them all; Esc clears the selection. Each
move or delete is one undo step, and a selection dragged again before a save
folds into the first move. Moving content to another page is not here — that
is cut and paste (T-209, below).

`Tests/ContentSelectionSmoke.targets` replaces the entry point the same way and
writes `content-selection-smoke.log`. It opens a client box (a stroked frame with
two lines inside), a logo and a footer, and drives the canvas gesture handler to
check that a marquee from empty page gathers exactly the frame and its two lines,
that SHIFT+click toggles the logo in and out, that a drag inside the selection
moves every member and keeps them selected, that a second drag shares the first
one's undo step, that the save reopens with every member moved, and that a
marquee over the page plus Delete empties it in one undo step. As with the other
smokes, the press is not a physical pointer.

## Content clipboard (B25 T-209)

With Edit content armed, Ctrl+C copies what is selected — the multi-selection,
or the one block, image or shape selected on its own — and Ctrl+X cuts it (one
undo step). Ctrl+V pastes it with the top-left corner of its box where the
pointer last was, on that page or any other, and selects what it added: a drag
inside the dashed box then moves the whole paste, still one undo step with the
paste. The clip is a self-contained one-page PDF held by the window, so it
survives opening another document and pastes there too; the copied text also
goes on the system clipboard for other apps. Outside Edit content, or with no
clip held, Ctrl+C copies page text and Ctrl+V pastes a bitmap as before.

Ctrl+D duplicates the selection a step down and right on its own page, as one
undo step, and selects the copy (`MainWindow.DuplicateContent.cs`). It leaves both
clipboards alone. Dragging with Ctrl held drops the copy where the drag ends
instead (`MainWindow.DragCopy.cs`); Ctrl is read again at the release, and Escape
cancels the drag.

The card at the top of the Edit panel gives the selection's exact X, Y, W and H in
the unit chosen in the status bar, from the displayed page's top-left corner
(`Viewer/BoxFrame.cs`). Enter or leaving a field records what a drag would; a value
the page cannot take is put back. Text and several items only move. The lock keeps
the proportion. Its buttons center the selection on the page, line several items
up, space three or more evenly between the outermost two, and give images and
shapes the largest one's width or height (`Viewer/SelectionArrange.cs`). Like two drags of one selection, presses on
the same unsaved selection fold into one undo step.
`Tests/ContentSelectionSmoke.targets` covers these too.

Until the save, pasted content moves only as a whole: editing part of it,
deleting it (undo takes a paste back) or copying it again is refused with a
sentence saying so. Content with an unsaved edit is not copied, because the
clip is copied from the file. Content inside a form xobject is not copied yet.

`Tests/ContentClipboardSmoke.targets` replaces the entry point the same way and
writes `content-clipboard-smoke.log`. It copies a client box off page 1 with a
marquee and Ctrl+C, pastes it on page 2 at the pointer, drags the paste, checks
one undo takes it back, reopens the save with the box beside page 2's own
Courier `/F1` text, and cuts the box off page 1 and pastes it back.

## Note placement runtime smoke

`Tests/NotePlacementSmoke.targets` replaces the app entry point with an opt-in
WinUI harness. It exercises the real note dialog, cancel, blank validation,
placement geometry, undo/redo, control restoration and stale-session guards.
It also reads pending and saved session notes through the native snapshot adapter,
including empty and read-only snapshots, without adding history.
It writes `note-smoke.log` and `note-smoke.pdf` into the existing directory named
by `VITELA_SMOKE_OUTPUT`. A successful process exit alone is not a pass: the log
must start with `PASS`.

From the repository root, build the harness with Visual Studio MSBuild:

```powershell
$env:VITELA_SMOKE_OUTPUT = $env:TEMP
$env:PDFIUM_DYNAMIC_LIB_PATH = "$PWD\core\pdf-render\vendor\pdfium\bin\pdfium.dll"
& $msbuild apps/windows/Pdf.Windows/Pdf.Windows.csproj -restore -p:Configuration=Release -p:Platform=x64 -p:RuntimeIdentifier=win-x64 -p:SelfContained=true -p:WindowsAppSDKSelfContained=true "-p:CustomAfterMicrosoftCommonTargets=$PWD\apps\windows\Tests\NotePlacementSmoke.targets"
& ./apps/windows/Pdf.Windows/bin/x64/Release/net9.0-windows10.0.19041.0/win-x64/Pdf.Windows.exe
```

Here `$msbuild` is the Visual Studio MSBuild path resolved with `vswhere` above.
The saved note's `/Contents` should be exactly `  First line\rSecond line  `,
including the carriage return and two spaces at each end; inspect it with a PDF
parser such as pypdf. Rebuild without `CustomAfterMicrosoftCommonTargets` to
restore the normal app before packaging.

## Text box runtime smoke

`Tests/FreeTextSmoke.targets` runs the Text box flow in real WinUI against the
native core, with the same MSBuild and output-directory setup as the note smoke
(use `FreeTextSmoke.targets`). `freetext-smoke.log` must start with `PASS`. It
covers arming, blank validation, cancel, the encoding-gap refusal keeping the dialog
open, click placement, the overlay drawing the core's lines, edit / unchanged save /
undo / redo, resize rewrap and the minimum size, the saved `/FreeText` + `/AP`, a
stale session and the guards. It also renders `freetext-smoke-upright.png` and
`freetext-smoke-rotated.png` (the overlay on a 90-degree page) for eyeballing the
baseline placement. Rebuild without the custom targets afterward.

## Stamp placement runtime smoke

`Tests/StampPlacementSmoke.targets` runs the stamp flow in real WinUI with real
`StorageFile` reads and the native core. Only the picker response is substituted:
the operating system's file-selection UI still needs a manual check. The harness
covers PNG/JPEG insertion, chosen geometry, selection and preview, undo/redo,
save, cancellation, rejected files, stale-session guards and restored controls.

Use the same MSBuild and output directory setup as the note smoke, replacing
`NotePlacementSmoke.targets` with `StampPlacementSmoke.targets`, then run the app.
`stamp-smoke.log` must start with `PASS`; `stamp-smoke.pdf` contains the selected
two-pixel red/blue image as a stamp. Rebuild without the custom targets afterward.

## Annotation size runtime smoke

`Tests/AnnotationSizeSmoke.targets` exercises the real WinUI dimensions dialog
and native resize command. Use the note smoke setup with these targets, then run
the app; `annotation-size-smoke.log` must start with `PASS`. It checks validation,
cancel/no-op with redo preserved, exact geometry, undo/redo, save, stale snapshots
and guarded entry. `annotation-size-smoke.pdf` contains a shape at X 40, Y 80 with
width 123.5 and height 67.25 pt. Rebuild without custom targets afterward.

## Annotation position runtime smoke

`Tests/AnnotationPositionSmoke.targets` exercises the real WinUI position dialog
and native move command. Use the note smoke setup with these targets, then run
the app; it must exit with code 0 and `annotation-position-smoke.log` must start
with `PASS` without an `UNHANDLED` entry. It covers finite
input, negative/zero coordinates, cancel/no-op preserving redo, exact movement,
undo/redo, rotated pages, ink translation, stale snapshots and guarded entry.
`annotation-position-smoke.pdf` contains a shape at X 23.5, Y 47.25 with width
100 and height 40 pt, and ink points (-5, 0) and (15, 20), on a 90-degree page.
Rebuild without custom targets afterward.

## Page navigation runtime smoke

`Tests/PageNavigationSmoke.targets` exercises the real WinUI page-number dialog
and scrolling against a native document. Use the note smoke setup with these
targets and a fresh log destination, then run the app. It must exit with code 0;
`page-navigation-smoke.log` must start with `PASS` without an `UNHANDLED` entry.
It covers invalid numbers, cancellation, first/last pages at the current zoom,
hidden panels, preserved native undo/redo, stale page order/session and guarded
entry. It checks the Ctrl+G accelerator wiring; pressing the physical shortcut
still needs a manual check. It also invokes the Previous/Next page buttons,
checks first/last and single-page boundaries, scrolling, zoom, page-order changes
and restored controls after blocked entry. First/Last buttons are invoked against
the native document, including after zoom and page-order changes, with panels
hidden, at single-page boundaries and under the same entry guards.
The harness checks Ctrl+Up/Down/Home/End accelerator wiring and tooltip placement;
physical shortcut dispatch and interaction with focused text inputs still need
a manual check.
Rebuild without custom targets afterward.

## Page size in the status bar

The status bar shows the size of the first page on screen as it is turned (GTK
#763), between the message the bar holds and the save state. Only the editor
shows it. Clicking it picks millimetres, centimetres, inches or points (GTK
#853); `%LOCALAPPDATA%\Vitela\measure-unit.txt` remembers the choice.
`Viewer/PageSizeText.cs` and `Viewer/MeasureUnit.cs` write it, covered by the
facade suite; `Tests/PageSizeSmoke.targets` checks it in the running shell
without injecting input or taking the focus, and writes `page-size-smoke.log`.

## Save state in the status bar

Beside the page size, the status bar always says whether the document in front
matches its file: **Saved**, **Unsaved changes**, **Saving…** while a save, sign
or protect writes, or **Not saved yet** for an unchanged document with no file.
It reads the flag behind the tab's marker, and the window title carries the same
`•`. It shows on the editor and Organize and hides on Home. The rules live in
`Viewer/SaveState.cs` and `SessionEntry.DiffersFromFile`, covered by the facade
suite; `Tests/SaveStateSmoke.targets` drives edit, undo, redo, a write and Home in
the running shell without injecting input, and writes `save-state-smoke.log`.

## Page number field and zoom presets

The toolbar's page readout is an editable field beside "of N" (GTK #733). Enter
on a page that exists goes there and hands the focus to the page view; anything
else puts the current page back and keeps the number selected for another try.
Escape, or leaving the field, puts the current page back too, and a scroll never
overwrites a number being typed. Ctrl+L selects the field; Ctrl+G still opens
the Go to page dialog. The zoom percentage opens Fit width, Fit page and
50–400% presets through the zoom buttons' own path. The rules live in
`Viewer/PageFieldInput.cs` and `Viewer/ZoomPresets.cs`, covered by the facade
suite. `Tests/PageFieldSmoke.targets` injects real keys (SendInput): Ctrl+L, a
page number and Enter, a scroll while typing, Escape, Enter on page 0, then picks
200% and Fit page from the menu. It writes `page-field-smoke.log`; leave the
desktop alone while it runs and rebuild without custom targets afterward.
The canvas is named "Document pages" and each page is an accessible group
named "Page N of M" (GTK #739). The page on screen is the canvas's single Tab
stop (a focused page keeps it while scrolled away), so Tab enters the document
where the user is reading and leaves it with the next press, whatever the page
count. Enter in the page field hands the focus to that page. A page takes the
focus only from the keyboard or when handed it, never from a click, so a click
on the page or its blank canvas never pulls the keyboard out of an open retype
editor; and a page taking the focus never scrolls itself into view. A focused
page answers Ctrl+Home/End/Up/Down as the page buttons do, and Alt+Page Down /
Alt+Page Up turn to the next or previous page and give it the focus, keeping
the horizontal scroll (listed in Home's shortcuts). The rules live in
`Viewer/CanvasPages.cs` and `Viewer/CanvasPageKeys.cs`, covered by the facade
suite. `Tests/CanvasFocusSmoke.targets` clicks the blank canvas and the page
(real mouse input) with the retype editor open and checks the editor keeps its
text and the keyboard. `Tests/CanvasPagesSmoke.targets` checks the accessible
names, injects Tab and Shift+Tab around the canvas and Alt+Page Down/Up at 200%
with the page scrolled sideways, and writes `canvas-pages-smoke.log`.

The arrow keys move the selection by 1 pt as the page is drawn, 10 pt with
Shift (GTK #898): the page content in Edit content, the field in Edit forms,
and otherwise the annotation, through the same door as its drag. Presses made
while one is being recorded add up. A text field, a list, a menu or a dialog
keeps the arrows, and with nothing selected they scroll. The rule is
`Viewer/SelectionNudge.cs`.

**Bring forward**, **Send backward**, **Bring to front** and **Send to back**
(GTK #935) sit in the position card in Edit content, for one item or several,
and in an annotation's right-click menu, among the annotations drawn since the
file was opened. Each is one undo step. Their keys are Ctrl and the two keys right of 0 and P on
the number and letter rows (`[` and `]` on a US keyboard), with Shift for all
the way; the tooltip prints what this keyboard has there. What cannot move, or
already is there, says why in the status line. The words and keys are
`Viewer/SelectionOrder.cs`.

The same card mirrors the selected images and shapes, left to right or top to
bottom as the page is drawn, and turns them by a quarter (GTK #946, #948),
several as one about the middle of their box. Text is refused. A field shows
and sets the angle of one image, and turns anything else by what is typed. A
round handle over the selection turns it by dragging (GTK #950), with Shift in
steps of 15 degrees; the outline turns and the release records one step. An
image at an odd angle keeps its proportions, since any others would slant it.

**Group** and **Ungroup** (GTK #940) keep items together while the document is
open: in that card, in the page's right-click menu while something is selected
in Edit content, and on Ctrl+Alt+G and Ctrl+Alt+Shift+G. A press, a Shift press,
a marquee or a right click on one item then takes them all; a double click still
opens the text. A group is not saved and is no undo step. The core keeps it on
its items through edits, undo, signing and protecting (`core/pdf-ffi/src/groups.rs`);
the rules here are `Viewer/ContentGroups.cs`. Align and Distribute count a group
as one item and Match size leaves it as it is (`Viewer/ContentUnits.cs`).

## Packaging and signing

The distribution is a self-contained zip: the shell, the .NET and Windows App
SDK runtimes, `pdf_ffi.dll`, and **PDFium**. That last one is the reason the
packaging step exists at all. `pdf-render` resolves PDFium at runtime through
`PDFIUM_DYNAMIC_LIB_PATH`, then a path into the build machine's own
`core/pdf-render/vendor/pdfium` tree that is baked in at compile time, then the
bare library name. Only the first describes a shipped app — so
`Facade/BundledPdfium.cs` points the core at the copy staged beside the
executable, and a build that skips the staging renders on the machine that
produced it and nowhere else.

Build self-contained, then package:

```powershell
& (& "${env:ProgramFiles(x86)}\Microsoft Visual Studio\Installer\vswhere.exe" -latest -requires Microsoft.Component.MSBuild -find MSBuild\**\Bin\MSBuild.exe | Select-Object -First 1) Pdf.Windows/Pdf.Windows.csproj -restore -p:Configuration=Release -p:Platform=x64 -p:RuntimeIdentifier=win-x64 -p:SelfContained=true -p:WindowsAppSDKSelfContained=true
```

**Do not use `-t:Publish` here.** Publishing this project drops the compiled
XAML (`App.xbf`, `MainWindow.xbf`) and the app's resource index
(`Pdf.Windows.pri`); the published app then dies on its first frame inside
`Microsoft.UI.Xaml.dll` with a stowed `E_FAIL` (`0xC000027B`). The complete,
runnable app is the build output at
`Pdf.Windows\bin\x64\Release\<tfm>\win-x64`, which is what the packaging script
picks up — and it fails closed if those three files are missing.

Run the two scripts below from the repository root.

```powershell
./scripts/package-windows.ps1 -DevelopmentSigningCertificate
./scripts/verify-windows-package.ps1 -AllowUntrustedSignature
```

`package-windows.ps1` expects the pinned `pdfium-win-x64.tgz` at
`build/windows/tools/` (or `-PdfiumArchive`) and refuses anything that is not
the checksummed Windows/x64/non-V8/non-XFA build. `verify-windows-package.ps1`
works from the produced zip — contents, Authenticode signature, and a render of
page one performed by `Pdf.Windows.PackageSmoke` using nothing but the packaged
files, with `PDFIUM_DYNAMIC_LIB_PATH` cleared.

The two signing modes are not interchangeable. `-DevelopmentSigningCertificate`
mints a throwaway certificate no machine trusts; a release passes
`-SigningPfxBase64`/`-SigningPfxPassword`, which `windows.yml` supplies from the
`WINDOWS_SIGNING_PFX_BASE64` and `WINDOWS_SIGNING_PFX_PASSWORD` secrets. Until
those secrets exist, every CI package is development-signed and says so in the
job log.

## Microsoft Store

The Store build is the same app as an MSIX. The Store installs it, keeps every
copy up to date, and signs it, so it needs no certificate of ours. Everything
else stays unpackaged: `-p:VitelaStorePackage=true` is the only switch, and
nothing but `scripts/package-windows-store.ps1` sets it.

```powershell
./build.ps1 -Configuration Release        # from apps/windows
./scripts/package-windows-store.ps1       # from the repository root
```

The script checks the PDFium input with the same code as the zip
(`scripts/windows-pdfium.ps1`). It builds into `build/windows-store/`, with its
own `bin`/`obj`, and then opens the `.msix` it produced. It refuses the package
unless all of these hold:

- the identity and version are the ones requested;
- `pdfium.dll` is the pinned binary;
- `resources.pri` indexes `App.xbf` and `MainWindow.xbf`, because a packaged
  WinUI app carries its compiled XAML inside the PRI, not as loose files;
- the licenses are present;
- the Windows App SDK is declared as a framework dependency.

`.NET` is self-contained, but the Windows App SDK is not: the Store installs
that runtime alongside the app. The `windows.yml` package job runs the script
on every change.

The committed `Package.appxmanifest` carries a development identity. The real
`Name`, `Publisher` and `PublisherDisplayName` come from the Partner Center
reservation, and the script writes them, plus the version, into a build-time
copy.

To smoke-test the package locally, turn on Developer Mode and register the
unpacked layout. The package is unsigned, so it cannot be installed directly:

```powershell
Add-AppxPackage -Register build\windows-store\layout\AppxManifest.xml
```

### Releasing

Releases are cut with `scripts/release.sh` (see the root README), and the tag
is the only source of truth for the version. The tag starts `release.yml`,
which refuses it unless it points at a commit on `main` and then runs every
platform's tests. Only after all of them pass does it call
`windows-store.yml`, which:

1. receives the tag's MSIX translation (`scripts/release-version.sh <tag> msix`);
2. builds and checks the MSIX;
3. submits it with the Microsoft Store Developer CLI.

MSIX has no way to mark a prerelease, so the order alpha < beta < rc < final
is folded into the Build field (`patch×400 + rank×100 + N`). For example,
`v0.2.0-beta.1` becomes `0.2.101.0` and `v0.2.0` becomes `0.2.300.0`. A Store
update can never go backwards.

Certification takes from a few hours to a few business days. After that, the
Store updates installed copies on its own.

One-time setup, outside the repository:

1. Create a Partner Center developer account and reserve the app name.
2. Make the **first submission by hand**. That covers the listing, screenshots,
   age rating, privacy policy, and the `runFullTrust` justification. The
   workflow ships updates after it.
3. Register an Entra ID app and add it to Partner Center (Account settings →
   User management → Microsoft Entra applications) with the Manager role.
4. In GitHub, create the `microsoft-store` environment with:
   - variables: `STORE_PRODUCT_ID`, `STORE_IDENTITY_NAME`, `STORE_PUBLISHER`,
     `STORE_PUBLISHER_DISPLAY_NAME`, all from Partner Center → Product identity;
   - secrets: `PARTNER_CENTER_TENANT_ID`, `PARTNER_CENTER_SELLER_ID`,
     `PARTNER_CENTER_CLIENT_ID`, `PARTNER_CENTER_CLIENT_SECRET`.

The workflow checks that configuration first and names whatever is missing.

The Store tiles under `Pdf.Windows/Package/Images` are generated from the brand
mark with `python scripts/windows-store-images.py`.

## Diagnosing a reported failure

Failures shown to the user are deliberately vague — the shell never puts a
document's path, contents, or a decryption result on screen — and instead carry
a correlation id: *"The document could not be processed. Reference: fab46b34…"*.

Look that id up in

```
%LOCALAPPDATA%\Vitela\diagnostics.log
```

Each line carries a UTC timestamp, the failure category, the operation, the
correlation id, the session and page it happened on, and a sanitized detail —
usually the exception type. Document names, paths and contents are deliberately
absent, so the log can be attached to a bug report as-is. It is capped at 256 KB
with one previous generation kept beside it as `diagnostics.log.1`.
