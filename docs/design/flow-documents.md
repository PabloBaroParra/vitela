# Flow documents: Vitela's own word-processing format

Status: **approved** by the maintainer (2026-12-07). Every open question is
decided (section 9); implementation starts with the phase 0 spike.

## 1. Goal and scope

Vitela edits PDFs. This proposal adds a second kind of document: one the
user *writes*, like a Word document. Text reflows as it is typed, paragraphs and
characters carry styles, there are lists, tables, images, charts, headers,
footers and page numbers, and the result paginates automatically and exports to
PDF.

Decisions already taken by the maintainer, and treated here as constraints:

- **Vitela gets its own format.** A flow model (reflowing text plus a layout
  engine that paginates and exports to PDF), separate from the existing PDF
  content-edit path, which only edits fixed-position text runs.
- **No DOCX.** No import, no export, not in any phase.
- **Templates are the same format plus metadata and placeholders.** They are
  uploaded and downloaded only through Vitela web. Native apps never fetch
  anything over the network ([`PRIVACY.md`](../../PRIVACY.md): "Vitela works
  entirely on your device"). A user downloads a template in the browser and
  opens the file in the app like any other file.
- **Extensions: `.vitela` (documents) and `.vitelat` (templates).** Every shell
  registers both, plus `.pdf` where it does not already, so the OS offers Vitela
  as a suggested app when opening any of them (7.3).
- **Save as `.pdf` keeps the document editable.** A PDF exported by Vitela
  carries its `.vitela` source inside it (4.6). Any reader shows an ordinary
  PDF; Vitela reopens it as an editable flow document with nothing lost. PDFs
  made elsewhere are not converted into flow documents; they keep opening in the
  existing PDF editor.

Non-goals: DOCX/ODT/RTF interchange, reconstructing a flow document from an
arbitrary PDF, real-time collaboration, macros or
scripting, formulas inside chart data, and any network access from native
shells.

## 2. What exists today, and what this reuses

A short survey of the workspace (`Cargo.toml`, `core/pdf-*`):

| Area | Where | What it gives the flow work |
| --- | --- | --- |
| Command + undo model | `core/pdf-document/src/edit_log.rs` | `Command` enum with `apply(&mut Document) -> bool` (refuses without mutating), `inverse()` built from values captured at record time ("undo never needs to reconstruct destroyed data"), `Command::Batch` for one-step multi-edits, `EditLog { entries, redo_stack }` with `apply`/`undo`/`redo`, and `amend` for folding a further edit into the entry already describing it (documented as safe only for the inert page-content commands). The flow command set copies the apply/inverse/batch contract, not `amend` (section 6). |
| Text wrapping | `core/pdf-edit/src/encoding/wrap.rs` | `wrap_greedy` with a caller-supplied `width_of`: the right shape (measurement injected), but greedy, space-only, Helvetica-oriented. Not reusable for real typesetting; the flow engine needs UAX #14 breaking, shaping and hyphenation. |
| Fonts | `core/pdf-edit/src/encoding/` (`afm_widths.rs`, `fallback.rs`, `to_unicode.rs`, `winansi.rs`), `core/pdf-edit/src/style.rs` | Standard-14 AFM widths, WinAnsi encoding, `/ToUnicode` *reading*, and detection of embedded programs (`/FontFile2`, ...). There is **no** TrueType/OpenType shaping, **no** subsetting and **no** Type0/CIDFont *writing*. That is the largest new piece of core work. |
| Paragraph text blocks | `core/pdf-edit/src/group/paragraph.rs`, `core/pdf-ffi/src/text_blocks.rs` | Heuristic grouping of fixed-position lines into paragraphs of an existing PDF. Different problem (recovering structure); not reused, and the two must not be confused in the UI. |
| New PDF skeleton | `core/pdf-manip/src/create_blank.rs` | `pdf_manip::create_blank_document(size, orientation)` (public API) on lopdf; the export starts from it. |
| Image XObjects | `core/pdf-edit/src/insert.rs` (`image_xobject`), `core/pdf-edit/src/decode.rs` (`MAX_IMAGE_PIXELS`, `MAX_IMAGE_SIDE`), `image` crate (png, jpeg) | Image decoding, size limits and XObject writing to reuse for exported images. |
| Links and outlines | `core/pdf-manip/src/links.rs`, `destinations.rs` | Destination vocabulary for export of internal links and a heading outline. |
| Compression | `core/pdf-compress` | Optional post-pass on the exported PDF (the same presets the shells already offer). |
| Rendering | `core/pdf-render` (pdfium actor, RGBA bitmaps) | The first-slice preview path (section 5.8). |
| Save / checkpoints | `core/pdf-save` (`checkpoint.rs`, `rewrite.rs`, `preview.rs`) | PDF-specific; the flow format does **not** go through it. A first export writes a new file, so its encryption/signature gates do not apply; re-saving over an existing Vitela PDF does meet signatures and encryption, handled by 4.6. |
| FFI | `core/pdf-ffi` (uniffi `=0.31.0`, `DocumentHandle` wrapping `Mutex<DocumentState>` in `src/document.rs`) | A sibling `FlowDocumentHandle` object, same pattern (section 7). |
| Web | `core/pdf-wasm` (`Engine` via `wasm-bindgen =0.2.130`), `packages/vitela-core`, `packages/vitela-viewer`, `apps/web` | The engine runs in a Web Worker with no server; the flow engine joins it. CI already checks `pdf-wasm` on `wasm32-unknown-unknown` (`.github/workflows/core.yml`), so every new dependency must build there. |
| Supply chain | `deny.toml` | Advisories, bans and sources are enforced. There is **no `[licenses]` section** yet ("License policy is intentionally deferred"), so license fit is checked by hand below; this proposal recommends adding an allow-list when the first flow crate lands. |
| Already in `Cargo.lock` | | `serde`, `serde_json`, `flate2`/`miniz_oxide`, `unicode-bidi`, `image`. |

## 3. Document model

The model is a tree. Every node that a command can address carries a stable,
core-minted id (as `PageId` is minted by the core today), so commands and
selections survive edits elsewhere in the document.

```
Document
├─ meta          title, author, subject, keywords, language, created/modified
├─ settings      default tab stop, hyphenation on/off + zone, compatibility flags
├─ theme         named colours and fonts (headings/body) used by styles and charts
├─ styles        paragraph, character, table and list styles
├─ numbering     list definitions (abstract) and list instances
├─ fonts         font table: family -> embedded or bundled font files
├─ media         images, by content hash
├─ charts        chart parts, by id
└─ sections[]
   ├─ page_setup     size, orientation, margins, header/footer distance, columns
   ├─ headers/footers  default / first page / even pages, each a block list
   ├─ page_numbering   format (1, i, I, a, A), restart at N or continue
   └─ blocks[]
      ├─ Paragraph { id, style, props, content: Inline[] }
      └─ Table     { id, style, props, grid, rows[] }
```

### 3.1 Sections and page setup

A section owns its page setup: page size (named or custom, in points),
orientation, four margins, header and footer distances, column count and gap,
vertical alignment, and whether the first page and even pages get their own
header/footer. A section break starts a new page (next/odd/even page) or, later,
continues on the same page with a new column layout.

### 3.2 Paragraphs and inline content

A paragraph holds a sequence of inlines:

- `Text { text, char_style?, props }` — a run. Adjacent runs with equal
  formatting are merged on normalisation, so the run list is canonical.
- `Tab`, `LineBreak`, `PageBreak`, `ColumnBreak`.
- `Image { media, width, height, crop?, alt }` — inline, laid out as a glyph.
- `Chart { chart, width, height, alt }` — inline.
- `Field { kind, format, cached }` — see 3.9.
- `Placeholder { key }` — templates, see 4.4.

Text positions are `(paragraph id, offset)` where the offset is a UTF-8 byte
offset into the paragraph's text in which every non-text inline occupies
exactly 3 bytes (the UTF-8 length of U+FFFC, which stands in for it). Shells
receive and return offsets in this same unit, through FFI and wasm alike; they
never convert to UTF-16 or characters. The core only hands out offsets on
grapheme-cluster boundaries, so shells never split a cluster.

Paragraph properties: alignment (start, end, centre, justify), indents (start,
end, first line / hanging), spacing before/after, line spacing (multiple, exact,
at least), tab stops, keep with next, keep lines together, page break before,
widow/orphan control, outline level, base direction (LTR, RTL, auto), list
membership (`list instance`, `level`), borders and shading.

Character properties: font family, size, bold, italic, underline style,
strikethrough, colour, highlight, superscript/subscript, small caps, all caps,
letter spacing, language (drives hyphenation and shaping), hidden.

### 3.3 Styles and inheritance

Four style kinds: paragraph, character, table and list. Each style has an id, a
display name, `based_on` (single inheritance, cycles rejected on load and by
the command that sets it), `next` (the style a new paragraph gets after Enter)
and a partial property set.

Resolution of a run's effective properties, last wins:

1. document defaults,
2. the table style's conditional formatting (when inside a table),
3. the paragraph style chain, root first,
4. the paragraph's direct properties,
5. the character style chain, root first,
6. the run's direct properties.

Built-in styles (Normal, Heading 1-6, Title, Subtitle, Quote, List Paragraph,
Caption, Table Grid, ...) are defined in the file like any other style, so a
document renders the same on a build that has changed its defaults.

### 3.4 Lists

A list *definition* has up to nine levels; each level sets number format
(decimal, lower/upper alpha, lower/upper roman, bullet, none), a text template
such as `%1.%2.`, start value, bullet character and its font, indent and the tab
after the label. A list *instance* points to a definition and may override start
values. Paragraphs join a list by `(instance, level)`. Restarting numbering is a
new instance, so "continue previous list" and "restart at 1" are both explicit.

### 3.5 Tables

- `grid`: column widths (fixed points, or proportional for autofit later).
- `rows[]`: height rule (auto, at least, exact), header row (repeats on every
  page the table spans), can't split.
- `cells[]`: blocks (paragraphs and nested tables), `col_span`, `row_span`,
  vertical alignment, padding, shading, per-edge borders.
- Merged cells are stored on the origin cell; covered grid positions are absent.
  The loader validates that spans tile the grid exactly and refuses a file
  that does not.
- Borders: style (none, single, double, dotted, dashed), width, colour, per
  table edge, per inside edge and per cell edge. Conflicts resolve as in
  collapsed CSS borders: cell over table, then the wider border, then the
  stronger style.
- Table styles with conditional regions (header row, first column, banded rows)
  come in the table phase, not the first.

### 3.6 Images

Stored once in `media/` by content hash (identical images deduplicate). PNG and
JPEG first (already decoded by the `image` crate with those features). SVG
images come later, not in the first phases, because they need a vector parser.
Inline placement only at first.

Floating objects (images and text boxes with text wrap) are decided as **in the
format from 1.0, implemented later**. The model already defines an inline
`Anchor { object, position, wrap }` attached to a paragraph: `position` is an
offset relative to the paragraph, margin or page, and `wrap` is `square`,
`top-bottom`, `behind` or `in-front`. Documents that use it list
`"floating-objects"` in `manifest.required_features` (4.3), so a Vitela that
cannot lay them out yet opens the file read-only instead of misplacing them.
Layout support lands after tables (phase 6), because wrapping text around an
object is one of the most expensive Word features to lay out well.

### 3.7 Charts

A chart part is self-contained JSON:

- `kind`: decided first set **column, bar, line, pie**; area, scatter and
  others later. Unknown kinds follow the unknown-node rule (4.3).
- `data`: a small embedded table — categories plus named series of numbers. No
  formulas, no external links.
- `axes`, `legend`, `title`, `labels`, `colors` (theme colours by default).

The chart is drawn by the layout crate itself into vector primitives (paths,
fills, strokes and text set by the same shaping pipeline), so it exports to PDF
as vectors, prints sharply and matches the document's fonts. No charting
dependency is proposed: the needed chart types are small and a dependency would
bring its own text rendering. Editing a chart edits its data table through a
grid dialog in each shell. Decided: the grid also **accepts pasted
tab-separated text**, which is what Excel, LibreOffice Calc and Google Sheets
put on the clipboard (first row/column read as headers when not numeric).
Importing a CSV file comes later.

### 3.8 Headers, footers and page numbers

Each section has up to three header and three footer variants (default, first,
even). They are block lists, so they can hold paragraphs, tables and images. A
section without its own header inherits the previous section's ("link to
previous"), as Word does. Page numbers are fields inside them.

### 3.9 Fields

`Field { kind, format, cached }`, evaluated by the layout pass:

- `Page`, `NumPages`, `SectionPages`, `Section` — with the section's numbering
  format.
- `Date`/`Time` (creation, save, or print) with a locale-aware pattern. The
  current time is never read from the system inside the core: layout, save
  and export take an explicit `clock` input (the shell passes the wall clock,
  tests a fixed instant), which also stamps `meta` created/modified.
- `DocProperty` (title, author, subject).
- Later: `Toc` (table of contents from outline levels), `Ref` to a bookmark,
  `Seq` for captions.

`cached` holds the last result so a reader that cannot evaluate a field still
shows text. `NumPages` can change page count by changing width, so field
layout follows a monotonic rule that guarantees convergence: within one layout
run, a field's reserved width only grows (it is the maximum of every value the
field has taken in that run, and never shrinks back until the next run).
Widths are bounded, so the passes reach a fixed point. A hard cap on passes
(the same constant for preview and export) is a safety net: on reaching it,
the layout keeps the last pass as is, so preview and export still agree.

## 4. On-disk container

### 4.1 Package

A ZIP archive, like ODF and EPUB:

```
mimetype                  first entry, stored (not compressed), no extra field
manifest.json             format id, version, required features, part list
document.json             sections and blocks
styles.json               styles, numbering, theme
meta.json                 document properties
template.json             only in templates (4.4)
media/<sha256>.<ext>      images
fonts/<sha256>.<ext>      embedded font files (TTF/OTF)
charts/<id>.json          chart parts
thumbnails/first-page.png optional, for file pickers and the template gallery
```

`mimetype` holds `application/vnd.vitela.document+zip` (or `...template+zip`),
so the type can be sniffed from the first bytes without unzipping. JSON is
chosen over a binary encoding because the parts stay inspectable, diffable and
easy to test against, `serde_json` is already in the lockfile, and the sizes
that matter (images, fonts) are binary parts anyway.

ZIP handling must be bounded: maximum entry count, maximum uncompressed size
per part and in total, refusal of paths with `..` or absolute paths, refusal of
duplicate names, and JSON nesting limits. Beyond the container, the loader also:

- caps decoded image dimensions before decoding (`image::Limits`, with the same
  bounds as `pdf-edit`'s `MAX_IMAGE_PIXELS` / `MAX_IMAGE_SIDE`), so a small
  file cannot claim a huge bitmap;
- checks that every `media/<sha256>` and `fonts/<sha256>` part hashes to its
  name, and refuses the file otherwise;
- rejects dangling references: every style (`based_on`, `next`, paragraph,
  character, table, list), list instance and definition, media, chart and font
  a node names must exist;
- caps layout work: table grid size (rows x columns), chart series count and
  length, nesting depth of tables in cells and of blocks in headers/footers.

Fonts and images are parsed only by memory-safe Rust parsers. A fuzz target
for the loader belongs in the first slice.

### 4.2 File extension

Decided: **`.vitela`** for documents and **`.vitelat`** for templates. One container, two extensions, so an OS file association can open
a template as "new document from this template" rather than editing the
template in place.

### 4.3 Versioning and compatibility

- `manifest.json` carries `format: "vitela-flow"` and `version: { major, minor }`.
- **Minor** bumps only add optional data. A reader of 1.2 opens a 1.5 file.
- **Major** bumps may change meaning. A reader refuses a higher major with a
  clear "made by a newer Vitela" message, never a partial load.
- **Unknown properties are kept.** Every JSON object type in the model keeps an
  `extra` map of keys it did not recognise and writes them back on save, so a
  round trip through an older Vitela does not strip newer data.
- **Saving after an older reader edited.** Such a reader writes its own
  `version` in the manifest, not the file's. It keeps `extra` only on nodes
  whose content it did not change; on a node it edited, unknown data may
  describe the old content, so it is dropped. It also records
  `edited_by_older: <its version>` in `manifest.json`, so a newer reader knows
  to revalidate whatever newer data survived.
- **Unknown node types** (a future block or inline) load as opaque nodes that
  keep their JSON, render as a visible placeholder box with the part's
  `fallback_text` if it has one, and cannot be edited, only moved or deleted.
- **Required features.** `manifest.required_features` lists features a reader
  must support to render correctly (for example `"floating-objects"`). A
  reader that does not support one, whether it does not know the name or
  knows it but cannot lay it out yet (floating objects before phase 6), opens
  the document read-only with a notice.
  Optional features are not listed, and are handled by the two rules above.
- Older formats are upgraded on load by explicit, tested migrations
  (`v1 -> v2`), never by tolerant guessing.

### 4.4 Templates

A template is the same package with `mimetype` `application/vnd.vitela.template+zip`
and a `template.json`:

```
{ "id", "name", "description", "category", "locale", "author", "license",
  "version", "placeholders": [
    { "key": "client_name", "label": "Client name", "type": "text",
      "required": true, "default": null, "help": "..." }
  ] }
```

Placeholder types: `text`, `multiline`, `date`, `number`, `choice` (with
options) and `image`. In the body a placeholder is an inline
`Placeholder { key }` (or, for `image`, an image with a placeholder key). The
same key may appear several times and fills everywhere at once.

"New from template" creates a new untitled document: it copies the body,
styles and media, drops `template.json` except the placeholder definitions,
and shows a fill-in panel. Filling a placeholder replaces it with ordinary
runs that keep the placeholder's formatting; unfilled ones stay as visible
prompts and are omitted (or flagged, per a setting) on PDF export.

Distribution: templates are uploaded and downloaded only through Vitela web. The
native apps only open `.vitelat` files the user already has. `apps/web` has no
server (`apps/web/README.md`: "No server"), so "uploading" is a pull request to
the curated catalog (4.5).

### 4.5 Template catalog and contributions

Decided: templates are a **catalog curated in this repository**. Anyone may
propose one by pull request; the maintainer previews and merges it, and the next
deploy of Vitela web publishes it. No server, accounts or upload form.

**Layout in the repo.** Each template is stored *unpacked*, so a PR shows a
readable diff instead of an opaque zip:

```
templates/
  <id>/                     kebab-case, unique, never reused
    template.json           metadata + placeholders (4.4)
    document.json
    styles.json
    media/…                 images, each under a size cap
    LICENSE                 the template's license (see below)
```

A build step packs each folder into `<id>.vitelat` plus a catalog index
(`catalog.json`: id, name, description, category, locale, version, thumbnail)
that Vitela web serves as static files.

**How to submit (contributor guide, to live in `templates/README.md`):**

1. Make the template in Vitela and use **Save as template** (`.vitelat`).
2. Unpack it into `templates/<id>/` with the repo's tool
   (`cargo run -p pdf-flow --bin vitela-template -- unpack file.vitelat templates/<id>`).
3. Fill in `template.json`: name, description, category, locale, author.
4. Open a PR titled `feat(templates): add <id>`. Use only your own work or
   material you may relicense; no fonts of your own: use only the **v1
   baseline** bundled fonts (5.5), which every Vitela reading format 1.0 has,
   so nothing is embedded; no logos or trademarks of others, no personal data.

**What CI checks on every template PR** (a `templates` job, zero network):

- the folder packs and loads through the same bounded loader the apps use
  (4.1), with the schema, size and part-count limits;
- `template.json` is complete, the id matches the folder, placeholders are
  well formed and every placeholder used in the body is declared;
- no embedded fonts, and every font referenced is a v1 baseline bundled font
  with its baseline hash; no unknown parts, media under the cap;
- the license file is the catalog's license.

**How the maintainer previews it.** Template PRs come from forks, so the work
is split in two workflows and PR content never runs with write access:

- **`pull_request` job (unprivileged).** Read-only `GITHUB_TOKEN`, no secrets.
  It checks out the PR, runs the checks above, lays out the template and
  uploads, as workflow artifacts, the packed `.vitelat`, a PDF of the template
  with its placeholder prompts visible, one PNG per page, and the PR number.
- **`workflow_run` job (privileged, comment only).** Triggered when the first
  completes; it has `pull-requests: write`, but never checks out or executes PR
  content. It only downloads the artifacts, treats them as data (validating
  the PR number and file names), and adds or updates one PR comment listing
  them with the first page inline.

The maintainer reviews the images without checking anything out, and can
download the `.vitelat` to open it in Vitela.

**License.** Every catalog template uses one license so users can reuse
documents made from it freely. Decided: **CC0 1.0**; by opening the PR the
contributor dedicates the template to the public domain.

### 4.6 Vitela PDFs: the source travels inside the export

"Save as PDF" writes an ordinary PDF (5.7) and attaches the `.vitela` package
to it, so one file is both a portable PDF and an editable document (the same
idea as LibreOffice's hybrid PDF).

- **Where.** The package is an embedded file (`/EmbeddedFiles` name tree, and
  `/AF` on the catalog with `/AFRelationship /Source`, PDF 2.0's associated
  files), with subtype `application/vnd.vitela.document+zip` and a fixed name
  (`source.vitela`). Readers that show attachments list it; others ignore it.
- **Freshness.** The check covers the **whole file**, not only page content,
  so annotations, form values, metadata or signatures added by any tool are
  caught. As the very last export step (after any `pdf-compress` pass), Vitela
  hashes every byte of the final PDF except a fixed-size placeholder, the same
  `/ByteRange` technique PDF signatures use, and writes the SHA-256 into that
  placeholder in the catalog's `/VitelaSource` dictionary. That dictionary is
  a **direct, uncompressed object outside any object stream**, so the
  placeholder sits at a fixed byte position, and the placeholder string is
  **exempt from encryption** exactly as a signature's `/Contents` is. Nothing
  about the digest lives inside the attachment, so there is no circularity.
  The attachment also records the **layout-engine version**, the export
  options (compression preset, encryption on/off), the hashes of the fonts
  used and **`exported_at`, the clock instant the export used** (3.9): every
    save- or print-time field in the exported pages was evaluated with it.
  On open, Vitela runs **all four checks** (none short-circuits the others,
  so the outcome can name every failure):
  1. the `/ByteRange` ends at the end of the file (any incremental update,
     including a signature, appends bytes and fails here);
  2. the recomputed digest matches (any full rewrite fails here);
  3. the attachment loads (4.1) and its format version is supported (4.3);
  4. laying the attachment out again and exporting it with the recorded
     `exported_at` as the clock gives the same page content as the file, so a
     crafted PDF cannot show one text in other readers and another in Vitela.
     Byte-identical output is only promised by one engine with one set of
     fonts, so step 4 can only run when the running Vitela has the recorded
     engine version and every recorded font hash; otherwise its result is
     **unverified**. Unverified is never treated as a pass: the values that
     decide it come from the file itself, so a crafted file could claim an
     unknown engine to dodge the check.

  Outcomes:
  - **1-3 pass and 4 passes:** open as a flow document (with an
    "Open as PDF" escape). If the attachment lists a required feature this
    Vitela does not support, the 4.3 rule applies: it opens read-only with a
    notice.
  - **1 or 2 fails, 3 passes:** the file was changed outside Vitela. Open in
    the PDF editor, which always works because the PDF is valid on its own.
    Step 4 compares page content only, so it still tells whether the
    attachment matches the pages (annotations, form values and signatures do
    not touch page content):
    - **4 passes:** offer "Edit the original Vitela document (changes made
      outside Vitela, including signatures, will be lost)";
    - **4 unverified:** the same offer with the "this Vitela cannot confirm it
      matches the pages" wording and the re-save confirmation of the
      unverified case below;
    - **4 fails:** no offer, and the mismatch warning below.

    If the user chooses an offer and the source needs an unsupported required
    feature, it opens read-only (4.3).
  - **3 fails:** PDF editor only, with a notice that the attached source cannot
    be opened by this Vitela; no "Edit the original" offer.
  - **1-3 pass, 4 fails:** PDF editor, with a warning that the attached source
    does not match the pages; no "Edit the original" offer.
  - **1-3 pass, 4 unverified** (made by another Vitela version or font set):
    PDF editor, with an offer "Edit the attached document (this Vitela cannot
    confirm it matches the pages)". Choosing it opens the source as a flow
    document, and its first re-save over the `.pdf` asks the user to confirm
    that the visible pages will be replaced by the document's content.

  In no case are the PDF's changes and the source merged.
- **Re-save.** Saving a flow document opened from a Vitela PDF writes a new
  Vitela PDF back to the same `.pdf` path; the user never has to know a
  `.vitela` exists. "Save as" can still choose `.vitela`.
- **Signatures and encryption.** Signing is an incremental update, so a signed
  Vitela PDF fails step 1 and opens in the PDF editor; editing the original
  requires confirming that the signatures will be dropped. If export applies a
  password (5.7), the attachment is encrypted with the document, so the source
  is no more exposed than the pages. To re-save an encrypted Vitela PDF with
  the same protection, Vitela keeps the passwords the user typed to open it in
  memory for the session (never on disk) and re-applies them; if it was opened
  without the owner password, re-save asks for it.
- **What it exposes.** The attachment holds everything in the document,
  including unfilled placeholders, hidden text and full fonts (it also makes
  the PDF larger). Decided: embedding is **on by default**, and the export
  dialog offers **"PDF only"**, which writes no attachment (the file then
  reopens in the PDF editor like any other PDF).
- **Bounded parsing.** The attachment is loaded through the same bounded ZIP
  loader as a `.vitela` file (4.1), after the PDF itself has opened normally.

The PDF editor's own detection is a cheap check for the catalog `/AF` entry
with that subtype, so a Vitela PDF can show "Edit as document" even when it
was opened from the PDF side.

## 5. Layout engine

### 5.1 Crates

Two new workspace crates, keeping the `pdf-*` prefix so they fall under the
existing per-crate gates, README tables and CI filters (the prefix names the
product's core, not only PDF parsing; the export target *is* PDF):

- **`core/pdf-flow`** — model, container I/O, style resolution, commands and
  the flow edit log. No font or layout dependencies, so it is fast to test
  and fuzz.
- **`core/pdf-typeset`** — fonts, shaping, bidi, line breaking, hyphenation,
  pagination, table and chart layout, the positioned display list, hit testing
  and PDF export (5.7) and the preview render (5.8). Depends on `pdf-flow`,
  `pdf-manip` (skeleton, links), `pdf-edit` (image XObject writing and image
  limits), `pdf-render` (preview bitmaps), `lopdf`, and optionally
  `pdf-compress` (behind a cargo feature, for the compression post-pass).

`pdf-ffi` and `pdf-wasm` depend on both. Nothing in the existing PDF path
depends on them.

### 5.2 Pipeline

1. **Resolve** styles into effective properties per run (`pdf-flow`).
2. **Itemise** each paragraph: bidi levels (UAX #9), script runs, font
   selection with fallback, language.
3. **Shape** each item into glyphs with advances and cluster mapping.
4. **Break** lines: UAX #14 opportunities plus hyphenation points; greedy
   first, optimal (Knuth-Plass-style total fit) for justified text later.
   Lines are reordered visually (bidi) after breaking.
5. **Paginate**: stack lines and table rows into columns and pages, honouring
   keep-with-next, keep-together, page-break-before, widow/orphan control
   (default two lines) and header-row repetition. Headers/footers are laid
   out first per page, to know the body area.
6. **Evaluate fields** and repeat 4-5 for affected paragraphs until stable
   (convergence and the pass cap: 3.9).
7. **Emit** a display list per page: glyph runs (font, size, positions, text
   for `/ToUnicode` and selection), rectangles, paths, images.

Layout is incremental. A paragraph's shaped lines are cached under a key of
its content hash, resolved style, language, the hashes of the font files used
and the line width, so typing reshapes one paragraph. Pagination restarts from
the page *before* the edited paragraph's first page (keep-with-next and
widow/orphan rules can pull lines back onto it) and stops as soon as page
breaks line up again. When the page count changes, fields are re-evaluated on
every page, not only the repaginated ones.

### 5.3 Shaping and layout stack: options

Licenses and wasm notes are from each project's published metadata and must be
re-checked at pin time.

| | A. `cosmic-text` | B. `parley` (Linebender) | C. Own layout on `harfrust` |
| --- | --- | --- | --- |
| What it is | Complete UI text stack: font DB, shaping, bidi, wrapping, editor buffer | Rich-text paragraph layout, with `fontique` font enumeration and `skrifa` | Our own itemise/break/paginate on top of a shaping crate (`harfrust`, the HarfBuzz project's Rust port; `rustybuzz` is the older equivalent) plus `skrifa` or `ttf-parser` for metrics |
| License | MIT OR Apache-2.0 | MIT OR Apache-2.0 (verify transitive ICU4X crates, which are Unicode-3.0) | `harfrust` MIT; `skrifa`/`ttf-parser`, `unicode-bidi`, `unicode-linebreak`, `hypher` MIT and/or Apache-2.0 |
| wasm32 | Yes, but no system fonts there; fonts must be fed in | Yes, same caveat | Yes (pure Rust, no system access) |
| Pagination, columns, tables | None: built for a scrolling UI line buffer | None: paragraph level only | Ours by construction |
| Hyphenation, justification quality | No hyphenation; basic justify | No hyphenation; justify supported | We choose (`hypher` patterns; Knuth-Plass later) |
| Determinism across platforms | Font fallback reads the system font DB by default | `fontique` reads system fonts by default | Only fonts in the document or bundled with Vitela: identical output on every platform |
| Caret / hit testing | Built in | Built in (`PlainEditor`) | Ours, from cluster maps |
| Risk | Pulls a UI editor model we would fight; API churn | Pre-1.0, frequent breaking changes; still need our own pagination around it | More code to own: itemisation, breaking, bidi reorder, hit testing |

`swash` (MIT OR Apache-2.0) was also considered: good scaling and metrics, but
its shaper is less complete than HarfBuzz for complex scripts, and Linebender's
own stack has been moving shaping to `harfrust`.

### 5.4 Recommendation

**Option C: an own paragraph and page layout in `pdf-typeset`, shaping with
`harfrust`, font parsing with `skrifa` (or `ttf-parser`), bidi with
`unicode-bidi`, breaking with `unicode-linebreak`, hyphenation with `hypher`, and
subsetting with `subsetter`, writing PDF through the existing `lopdf`.**

Why: a word processor's hard parts — pagination, keeps, widows and orphans,
tables split across pages, header-row repetition, headers/footers, fields that
change page count — sit above paragraph layout, and neither A nor B helps with
them. What they do provide (paragraph layout and caret mapping) is the smaller
part, and taking it would mean adopting their font discovery, which breaks
the requirement that a document lays out identically on Linux, Windows, Android
and the web. Shaping is the part that really must not be re-implemented, and C
takes it from the HarfBuzz port. Keep shaping behind an internal trait, so
`rustybuzz` or a future `parley` can be swapped in if C proves too costly.

### 5.5 Fonts

- **Bundled fonts.** A small default set ships with every shell so a new
  document has good fonts on every platform with no system lookup. Decided:
  **Noto Sans** and **Noto Serif** (regular, bold, italic, bold italic),
  subset to Latin, Greek and Cyrillic, under SIL OFL 1.1 with its license text
  shipped alongside. Noto Sans Mono and wider script coverage come later.
- **The v1 baseline is frozen.** Its font files never change, byte for byte.
  Wider coverage or fixes ship as new font ids (for example `noto-sans@2`),
  never by replacing a baseline file, so a referenced hash never changes
  meaning.
- **System fonts** are never read at layout time, to keep output deterministic
  and on-device-safe. A user may *import* a font file into a document on
  purpose; it is then embedded in the file.
- **In the file** a font is referenced by family and style, and its file is
  either embedded (`fonts/`) or a bundled-font id plus its hash. Decided:
  **bundled fonts are referenced, not embedded**, so `.vitela` files stay a few
  KB. Embedded are user-imported fonts and any bundled font that is not in the
  **v1 baseline set** (the fonts every Vitela that reads format 1.0 ships), so a
  file never depends on a font an older Vitela lacks. Because the baseline is
  frozen, a referenced font whose hash does not match the local copy can only
  mean a damaged install: Vitela reports it and opens the document read-only.
  Exported PDFs always embed subsets (5.7).
- **In the exported PDF**, every font is embedded as a subset, as
  `Type0`/`CIDFontType2` (or `CIDFontType0` for CFF) with `Identity-H` and a
  generated `/ToUnicode`, so text stays searchable and selectable. Writing
  `/ToUnicode` is new; reading it already exists in
  `core/pdf-edit/src/encoding/to_unicode.rs`.
- Fallback per character: run font, then the document's theme fallback, then
  the bundled fallback; a character no font covers draws `.notdef` and the
  editor flags it.

### 5.6 Hyphenation

`hypher` embeds compact TeX pattern tries per language and builds for wasm.
Languages are compiled in by feature, so binary size is a choice. Decided:
phase 1 ships none; phase 2 ships **Spanish and English**, the shells' UI
languages; others (Catalan, Portuguese, French, German, ...) are added later at
a few tens of KB each. The language comes from the paragraph's or run's `lang`,
defaulting to the document's. Pattern licenses
vary by language and must be listed in the release's third-party notices.

### 5.7 PDF export

`pdf-typeset` turns each page's display list into a content stream on a
skeleton from `pdf_manip::create_blank_document`, with:

- subset fonts (5.5), images as XObjects (reusing `pdf-edit`'s
  `image_xobject`), vector paths for borders, shading and charts;
- document info from `meta`, an outline from headings' outline levels and link
  annotations for internal links (`pdf-manip/src/links.rs`,
  `destinations.rs`);
- optional compression through `pdf-compress` (the same presets as the PDF
  editor);
- optional encryption with user and owner passwords, which also covers the
  embedded source (4.6);
- the embedded `.vitela` source and its digest (4.6), unless "PDF only" is
  chosen.

Export takes the same explicit clock as layout and save (3.9); it never reads
the system time itself.

The exported file is a new PDF, so it can then be opened in Vitela's PDF editor
like any other.

Decided: export writes **tagged PDF from phase 1**. The model already knows the
structure, so the exporter emits a structure tree (`/StructTreeRoot`,
`/MarkInfo << /Marked true >>`, marked-content IDs in page streams): `H1`-`H6`
from heading outline levels, `P`, `L`/`LI`, `Table`/`TR`/`TH`/`TD`, `Figure`
with the image's alt text, artifacts for headers, footers and page numbers,
plus `/Lang` and a `/Title` shown in the window. Each phase that adds a block
type adds its tags. Target: PDF/UA-1 conformance once tables land.

**PDF/A** is a later export option, and specifically **PDF/A-3** (PDF/A-3b,
then 3a), because it is the level that permits the embedded `.vitela` source
(4.6) as an associated file. It adds XMP metadata, an sRGB output intent and
the rule that every font is embedded.

### 5.8 On-screen rendering

First slice: the core exports the pages that changed into an in-memory PDF and
renders them through `pdf-render` (pdfium), the path every shell already uses
for bitmaps. This guarantees that what the user sees is exactly what export
produces, and adds no rasteriser. Fonts are written once per session as full
programs for preview and only subset on export, so a keystroke costs a page
content stream, not a font. Caret, selection and placeholder highlights are
drawn by shells as overlays from geometry the core returns, as text selection
already works.

If measured keystroke-to-pixel latency on a long page misses budget (target
one frame for a paragraph-local edit on a mid-range Android phone), a core
rasteriser of the display list becomes a later phase.

## 6. Editing model

### 6.1 Commands and undo

Same contract as `core/pdf-document/src/edit_log.rs`, in its own enum in
`pdf-flow` (the existing `Command` is about PDF pages, annotations and queued
content edits; flow commands mutate a different model):

- `FlowCommand::apply(&mut FlowDocument) -> bool` refuses without mutating.
- Each command carries what its inverse needs, captured at record time:
  `DeleteRange` carries the removed fragment (runs, inlines, whole blocks and
  their ids); `SetParagraphProps` carries `before` and `after`.
- `FlowCommand::Batch(Vec<FlowCommand>)` makes one undo step of several edits
  (paste, apply style to a selection, insert table). Unlike the existing
  `Command::Batch`, whose children must be inert page-content edits
  (`is_batchable`), flow children mutate the model as they apply, so the batch
  is **transactional**: children apply in order, each capturing its inverse
  data against the state the earlier children left; if a child refuses, the
  children already applied are undone in reverse order with those inverses
  and the batch returns `false` with the model unchanged. Undoing a batch
  applies the children's inverses in reverse under the same rule, so an undo
  or redo either completes or leaves model and log exactly as they were.
- Commands that create nodes (`SplitParagraph`, `InsertBlock`, `InsertRow`,
  ...) mint the new ids once, when the command is recorded, and carry them;
  every `apply` and redo reuses those ids, so later commands that address the
  new nodes stay valid across undo/redo.
- A `FlowEditLog` with `apply`/`undo`/`redo` and coalescing: consecutive
  `InsertText` at adjacent offsets in one paragraph fold into one entry until
  the caret moves, a word boundary is passed after a pause, or formatting
  changes. Backspace runs coalesce the same way. Coalescing does **not** use
  `EditLog::amend`-style in-place replacement, whose own doc comment limits it
  to inert content commands (flow commands have already mutated the model).
  Instead it composes a new command from the entry and the new edit, whose
  inverse undoes all folded edits at once, and replaces the entry with it. The
  "pause" is measured with an injected clock, so tests are deterministic.
- Each entry also records the selection before and after, so undo puts the
  caret back where the user expects.

Command set (first slice in bold): **InsertText**, **DeleteRange**,
**SplitParagraph**, **MergeParagraphs**, **SetRunProps**,
**SetParagraphProps**, **ApplyParagraphStyle**, SetCharStyle, DefineStyle /
ChangeStyle / DeleteStyle, SetList / ChangeListLevel, InsertBlock /
RemoveBlock / MoveBlock, table commands (InsertRow/Column, Remove*, MergeCells,
SplitCell, SetCellProps, SetBorders), InsertImage / ResizeImage,
InsertChart / SetChartData / SetChartProps, InsertField, SetPageSetup,
InsertSectionBreak, SetHeaderFooter, FillPlaceholder.

Unlike PDF page-content commands, which are inert on `apply` and replayed at
save, flow commands change the model immediately: the model is the document and
the file is its serialisation. Saving is a pure function of (model, clock):
the clock (3.9) is the only source of time.

Whether to extract a generic `EditLog<C>` shared by both enums is left for when
the second log exists and the duplication is concrete.

### 6.2 Selections and intent-level operations

The core owns the selection (caret, range, or table cell block) and offers
intent-level operations that shells call directly: type text, delete
backward/forward (by grapheme or word), Enter, Tab / Shift+Tab (list level or
cell move), toggle bold/italic/underline, set style, cut/copy/paste,
move caret by character/word/line/page with visual order in bidi text. These
compile to `FlowCommand`s. Shells stay thin: they translate input events and
draw overlays.

IME: shells forward composition updates (`set_composition(text, cursor)`) and
the final commit; the composition renders inline but enters the edit log only
on commit.

Clipboard: the internal format is a fragment of the model (JSON, the same
schema as the document) plus plain text for other apps. A pasted fragment is
untrusted input like a file: it goes through the same bounded, validating
loader (4.1), with the same limits and reference checks, before any command
is built from it.

## 7. How shells consume it

### 7.1 Native (`pdf-ffi`)

A new uniffi object `FlowDocumentHandle` beside `DocumentHandle`, same pattern
(`Mutex<FlowState>`, `Arc`-shared), with coarse methods:

- lifecycle: `new_blank(page_setup)`, `open(bytes)`, `new_from_template(bytes)`,
  `save() -> bytes`, `export_pdf(options) -> bytes`;
- view: `page_count()`, `page_size(i)`, `render_page(i, scale)` (RGBA, through
  `pdf-render`), `caret_rect()`, `selection_rects(page)`, `hit_test(page, x, y)`;
- editing: the intent operations of 6.2, `undo()`, `redo()`, `can_undo()`;
- panels: `current_style()`, `styles()`, `placeholders()`,
  `fill_placeholder(key, value)`, chart data get/set.

Shells add a "New document" / "Open .vitela" entry and a writer screen. File
access stays the shells' job (pickers, Open with, share), so no network or new
permission is involved; the Android manifest still requests none.

### 7.2 Web (`pdf-wasm`, `@vitela/core`, `@vitela/writer`)

The same operations are exposed from wasm with a typed worker API in
`@vitela/core`, which both packages share. Decided: the editor UI is a **new
package, `@vitela/writer`**, beside `@vitela/viewer`, so embedders of the PDF
viewer do not download the writer. For the same reason the flow engine
(`pdf-flow` + `pdf-typeset`, bundled fonts and hyphenation patterns) is not
linked into the viewer's wasm: it builds either as its own wasm module loaded
on demand or behind a cargo feature of `pdf-wasm`, chosen in the phase 0 spike
by measured size. Decided: the web opens and edits `.vitela` documents
as well as templates, entirely in the browser; files never leave the device.
The template gallery lives in `apps/web`: download a template, or start a
document from it in the browser. Both arrive with the web port (phase 7);
until then the catalog is built and validated in CI (4.5) and templates are
used from the Linux GTK shell.

### 7.3 File associations

Each shell registers `.vitela`, `.vitelat` and `.pdf` (most already handle
`.pdf`) so the OS lists Vitela as a suggested app:

- **Windows:** file type associations in the MSIX manifest (and the unpackaged
  build's registration), with an icon per type.
- **Android:** `ACTION_VIEW` intent filters for the two MIME types and the
  extensions (the existing Open with path), still with no new permission.
- **Linux:** a shared-mime-info XML for both types, `MimeType=` in the
  `.desktop` file, and icons; the AppImage installs them through its desktop
  integration.
- **macOS/iOS (later):** `UTExportedTypeDeclarations` for both types.

Opening a `.pdf` routes by content: a Vitela PDF that passes all four checks (4.6) opens as a flow
document, everything else in the PDF editor.

## 8. Phased plan

Each phase ends with the core gates (`cargo fmt`, `clippy -D warnings`,
`cargo test` per crate, `pdf-wasm` on wasm32) and at least one shell.

0. **Approval and spike.** Pin `harfrust`, `skrifa`, `unicode-linebreak`,
   `hypher`, `subsetter` and a zip crate; confirm they build on wasm32 and on
   Android; add a `[licenses]` allow-list to `deny.toml`; measure render latency
   of the pdfium preview path on a dense page.
1. **Smallest useful slice: write, paginate, save, export.** New blank document
   (A4/Letter, margins), paragraphs, bold/italic/underline/size/colour,
   alignment, Normal + Heading 1-3 + Title styles, automatic pagination with
   widow/orphan control, undo/redo, save/open `.vitela`, export to tagged PDF with
   embedded subset fonts and the embedded source (4.6), reopening a Vitela PDF
   as a document, and file associations in that shell (7.3). Noto Sans and Noto Serif only, LTR only, no hyphenation.
   Core plus the Linux GTK shell.
2. **Structure.** Lists, headers/footers, page numbers and `NumPages`, section
   breaks and per-section page setup, inline images, styles panel (define and
   modify styles), keep-with-next/together, page breaks, hyphenation for
   Spanish and English.
3. **Tables.** Grid, merged cells, borders and shading, repeat header rows,
   rows split across pages, nested tables, table styles.
4. **Charts.** Column, bar, line, pie with an embedded data grid that accepts
   pasted spreadsheet cells; vector export. CSV file import later.
5. **Templates.** `.vitelat`, placeholders, the fill-in panel and **Save as
   template** in the core and the Linux GTK shell; the `templates/` catalog,
   the pack/unpack tool, the contributor guide and the CI validation + preview
   workflows (4.5). The web gallery, download and "start in the browser" come
   with the web port (phase 7).
6. **Breadth.** Floating images and text boxes with text wrap (3.6), RTL and
   complex scripts hardening, multi-column sections, find and replace,
   outline/navigation pane, more chart types, CSV import, justified text with
   optimal breaking.
7. **Ports.** Remaining shells reach parity with phase 5 (Windows, Android,
   web), in the order the maintainer picks; the web port brings
   `@vitela/writer` and the template gallery in `apps/web` (7.2).
8. **Word features, in the decided order** (each its own slice, core first,
   then shells):
   1. **Table of contents, footnotes and endnotes.** TOC as a field rebuilt
      from heading outline levels; notes laid out at page or document end.
   2. **Comments.** Anchored to a range; UI reuses the shells' existing PDF
      comments panel patterns.
   3. **Track changes.** Insertions, deletions and formatting changes recorded
      with author and time, accept/reject; touches every command, undo and the
      file format (a `required_features` entry).
   4. **Mail merge.** Template placeholders plus a data list (pasted from a
      spreadsheet like chart data), producing one document or PDF per row.
   5. **Equations.** Needs its own math layout engine; last.

## 9. Decisions on the open questions

1. ~~**Extensions and MIME types**~~ — decided: `.vitela` / `.vitelat`
   (`application/vnd.vitela.document+zip` / `...template+zip`), and Vitela PDFs
   carry the source (4.6).
2. ~~**Bundled fonts**~~ — decided: SIL OFL 1.1 is acceptable (ship the
   license text, never sell the fonts on their own). First build bundles
   **Noto Sans** and **Noto Serif**, subset to Latin, Greek and Cyrillic;
   Noto Sans Mono and other scripts come later.
3. ~~**Fonts inside `.vitela` files**~~ — decided: reference bundled fonts by
   id + hash; embed user-imported fonts and any font outside the v1 baseline
   set (5.5).
4. ~~**Template uploads**~~ — decided: a catalog curated in the repo;
   contributions by pull request, previewed by CI (4.5).
5. ~~**First shell**~~ — decided: Linux GTK for phase 1; Windows, Android and
   web follow (phase 7).
6. ~~**Floating objects**~~ — decided: in the format from 1.0 (`Anchor`, 3.6),
   laid out in phase 6; inline only until then.
7. ~~**Charts**~~ — decided: column, bar, line, pie first; data grid with
   paste from spreadsheets; CSV file import later (3.7).
8. ~~**Word features beyond the plan**~~ — decided: TOC + footnotes/endnotes,
   then comments, track changes, mail merge, equations (phase 8).
9. ~~**Web packaging**~~ — decided: new package `@vitela/writer`; the flow
   engine stays out of the viewer's wasm (7.2).
10. ~~**Export targets**~~ — decided: tagged PDF from phase 1; PDF/A-3 as a
    later export option (5.7).
11. ~~**Hyphenation languages**~~ — decided: Spanish and English in phase 2;
    more later (5.6).
12. ~~**Opening `.vitela` on the web**~~ — decided: yes. `@vitela/writer` is
    the full editor (open, edit, save `.vitela`, export PDF), all in the
    browser with no upload, arriving with the web port (phase 7).
13. ~~**Source inside exported PDFs**~~ — decided: embedded by default; the
    export dialog offers "PDF only" (no attachment) for sharing (4.6).
14. ~~**Catalog license**~~ — decided: CC0 1.0 for every catalog template
    (4.5).
