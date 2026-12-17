# Comments panel: threaded comments beside the page

Status: **approved** by the maintainer (2026-12-15); every open question in
section 9 is decided. Linux GTK first; the other
shells follow once the core surface is settled.

## 1. Goal and scope

Notes today are invisible: a session note is a `/Text` annotation the canvas
draws as a faint blue outline, with the text only in a hover tooltip. This
proposal replaces that with a Google Docs–style comment column: each comment
is a card beside the page, aligned with what it comments on, showing who wrote
it and when, with replies and resolve. Managing comments in bulk is a first
class goal: delete one, delete the selected ones, delete all.

Everything is stored as standard PDF annotations (ISO 32000-1 §12.5), so
comments made in Vitela show in Acrobat, Edge, Preview and pdf.js, and comments
made there show in Vitela.

Non-goals: real-time collaboration or any network sync (comments travel with
the file; `PRIVACY.md` forbids network access), @mentions, emoji reactions,
notifications, comment-level permissions.

## 2. What exists today

- `AnnotationKind::TextNote { rect, contents, popup }`
  (`core/pdf-document/src/annotation.rs`): no author, no dates, no replies,
  no state.
- `pdf_save::comments()` (T-235) merges the opened file's comments
  (`pdf_manip::LopdfDocument::comments`, read from the object graph with
  `/T` author and `/M` date) with the session's text notes. **File comments
  are read-only**: they carry no `AnnotationId`, so they cannot be edited,
  replied to or deleted. Exposed over FFI as `FfiComment`; used by web (T-241).
- Linux has no comments UI: `tools_panel.rs` explicitly has no Comments page.
- `Command::Batch` and `Command::RemoveAnnotation` exist, so a multi-delete can
  be one undo step.
- Selection toolbar "Nota" (#867) and the context menu (#862) create a
  `/Text` note 144×36 pt to the right of the selection, not tied to the text.

## 3. User-facing behaviour

### 3.1 Layout

```
┌ mode bar ─────────────────────────────────────────────────────────┐
│ ┌──────────── canvas ────────────┐ ┌ comments ┐ ┌ tools panel ┐   │
│ │  …dependen[cies. For exa]mple… │ │ ┌──────┐ │ │             │   │
│ │                                │ │ │ card │ │ │             │   │
│ └────────────────────────────────┘ │ └──────┘ │ └─────────────┘   │
└───────────────────────────────────────────────────────────────────┘
```

- A column between the canvas and the right tools panel, ~300 px wide.
- Shown automatically when the document has at least one comment; a toolbar
  toggle hides/shows it (remembered per session). Hidden when empty.
- It scrolls **with the canvas**: each card sits at the vertical position of
  its anchor. Cards that would overlap are pushed down; the focused card is
  placed exactly at its anchor and the others shift around it (Google Docs
  behaviour).
- Narrow window (column would leave the canvas < ~500 px): the column
  collapses to small markers at the page edge; clicking one opens its card in
  a popover.

### 3.2 Anchors on the page

- **Comment on selected text** (selection toolbar "Comentar", context menu):
  the text gets a light highlight (`/Highlight` with `/Contents`, the Acrobat
  convention for "highlight + comment"). The card's anchor is the highlight.
- **Comment on a point** (Annotate panel "Nota", click on the page): a small
  note icon (~20×20 pt, `/Text` with `/Name /Comment`), drawn by the overlay
  and written with an `/AP` so every viewer shows the same icon.
- Hovering a card tints its anchor; hovering an anchor raises its card.
  Clicking either focuses the pair. A resolved comment's anchor is drawn faded.

### 3.3 The card

- Header: avatar (initials on a colour derived from the author name), author,
  date ("22:07 Hoy", "Ayer", "12 dic"), ✓ resolve button, ⋮ menu.
- Body: the text. Focused card shows replies below and a "Responder" field.
- ⋮ menu: Editar (any comment, see 9.3), Copiar texto, Bloquear /
  Desbloquear, Eliminar hilo.
- Locked comment (9.5): a padlock in the header. The lock sits on the
  thread root and freezes the whole thread: Editar, Eliminar, the ✓
  resolve/reopen button (its tooltip says the comment is locked), the
  "Responder" field and the retyping of any reply are all unavailable until
  Desbloquear is chosen. Desbloquear itself is always available. The
  compose card has a "Bloquear comentario" toggle (off by default). The
  tooltip calls it protection against accidental changes, never a
  signature.
- New comment: the card opens inline in the column in edit mode
  (Comentar / Cancelar) instead of the current modal dialog. Ctrl+Enter posts,
  Escape cancels; an empty comment is discarded with its anchor.

### 3.4 Bulk management

- **Selection**: Ctrl+click toggles a card, Shift+click selects a range (page
  order), Ctrl+A in the column selects all visible cards. Selected cards show
  a check mark and an accent border.
- **Delete**: Supr/Delete removes the selected threads; a header bar appears
  while ≥1 card is selected: "3 seleccionados · Eliminar · Cancelar".
- **Column header menu**: Filtrar (Todos / Abiertos / Resueltos / por autor),
  Eliminar todos los comentarios, Eliminar resueltos, Eliminar los filtrados.
  "Eliminar todos" asks for confirmation with the count; everything else does
  not, because it is undoable.
- Locked threads are skipped by every bulk delete; the status line says how
  many were kept ("2 comentarios bloqueados no se eliminaron").
- Every bulk action is **one undo step** (`Command::Batch`). Deleting a thread
  deletes its anchor, its replies and its popup.
- Count in the header: "Comentarios (12)".

### 3.4a Navigating comments

- The column header shows the focused comment's position, "Comentario 8 de
  19", with ‹ › buttons. They step through threads in page order (the same
  order as the column), scroll the canvas to the anchor and focus the card;
  they wrap at the ends. With no card focused, › goes to the first comment
  after the current viewport.
- Shortcuts: Ctrl+Alt+↓ / Ctrl+Alt+↑ for next / previous while the canvas or
  the column has focus.
- Filters (3.4) apply: "de N" counts only the comments the filter shows, and
  ‹ › skip the hidden ones.

### 3.6 Mobile layout (Android, iOS, narrow web)

There is no room for a column, so comments use a bottom sheet over the page:

- Tapping an anchor (highlight or note icon) opens the sheet for that
  thread. Header: "COMENTARIO 8 DE 19", a close button. Body: the comment
  text, then a meta line "Nota · Autor · 24 nov 2026" (author and date only
  when present, 3.5), then replies and a "Responder" field.
- The anchored text stays highlighted and visible above the sheet; the page
  scrolls so the anchor is not hidden under it.
- Footer: "Todos los comentarios" and ‹ › (same order and wrap as 3.4a).
  ‹ › move the page to the next anchor and swap the sheet's contents.
- The sheet has a drag handle: half height by default, drag up for the full
  thread, down to dismiss.
- "Todos los comentarios" opens a full-height list (one row per thread: text
  preview, author, date, resolved mark). Long-press starts multi-select;
  the list's top bar then offers Eliminar and Seleccionar todo, and its ⋮
  menu the bulk actions of 3.4 (Eliminar todos, Eliminar resueltos,
  Eliminar los filtrados) and the filters.
- The ✓ resolve button and the ⋮ menu (3.3) sit in the sheet header next to
  close; locked comments show the padlock there.

### 3.5 Author and date (optional)

Signing a comment is opt-in; an anonymous, undated comment is a first-class
comment.

- Settings: "Nombre para comentarios" (empty by default) and "Añadir fecha a
  mis comentarios" (off by default). The first time the user comments, the
  compose card offers "Firmar con nombre y fecha" with the OS real name
  (`g_get_real_name`) prefilled; dismissing it keeps comments anonymous.
- Name empty → no `/T` is written. Date off → no `/CreationDate` / `/M` are
  written. Each is independent: name without date and date without name are
  both valid.
- A card without author shows a neutral avatar (note glyph) and no name line;
  a card without date shows no time. File comments missing `/T` or a date
  render the same way.
- The "por autor" filter lists "Sin autor" as its own entry.
- Changing the setting affects new comments and replies only, never existing
  ones.

## 4. PDF representation

| Concept | Stored as |
| --- | --- |
| Comment on text | `/Highlight` + `/QuadPoints` + `/Contents` + `/Popup` |
| Comment on a point | `/Text` `/Name /Comment` + `/AP` + `/Popup` |
| Author | `/T` (text string, UTF-16BE when not PDFDocEncoding) |
| Created / modified | `/CreationDate` / `/M` (PDF date, local offset) |
| Reply | `/Text` with `/IRT` → parent, `/RT /R`, hidden (no `/AP`, `/F` NoView) |
| Resolved | `/Text` with `/IRT` → parent, `/StateModel /Review`, `/State /Completed` (`/Accepted`/`/Rejected` read but shown as resolved) |
| Reopened | same, `/State /None` — latest state reply wins |
| Identity | `/NM` (unique name), so replies survive object renumbering |
| Locked | `/F` bits 8 `Locked` + 10 `LockedContents` on the root |

Reading rules: any markup annotation with non-empty `/Contents` and no `/IRT`
is a thread root (today's `comments()` filter); `/IRT` children are replies or
state changes; orphan replies become roots.

## 5. Core changes

1. **Model**: `CommentMeta { author, created, modified, name }` on `TextNote`
   and on markup kinds that can carry a comment (`Highlight` first);
   `AnnotationKind::Reply { parent, contents, meta }` and
   `AnnotationKind::ReviewState { parent, state, meta }`.
2. **File comments become editable** (decided, 9.1: behave like Docs). The
   real blocker: comments from the opened file live only in the object graph.
   On open, every comment thread of the opened file (roots + `/IRT` children)
   is lifted into the `AnnotationSet`: a root as
   `AnnotationKind::FileComment { subtype, rect, contents, meta }`, a reply
   as `Reply`, a review state as `ReviewState`. `Document.file_annotations`
   pairs each with the object it came from and the value it was lifted as.
   A lifted annotation is never re-appended: the save edits it **in place**,
   in its own object, writing only the keys whose model value changed
   (`/Contents` — dropping a stale `/RC` with it — `/T`, `/NM`,
   `/CreationDate`, `/M`, `/State`, the lock bits of `/F`); `/AP`, `/C`,
   `/QuadPoints`, its popup and custom keys stay as the file had them, and an
   untouched one is not written at all. A removed one leaves every page's
   `/Annots` that lists it, with its own popup and whatever names it as
   `/IRT` or `/Parent`. Not lifted, and so still read-only: imported PDFs'
   comments, comments written inline in `/Annots`, and an entry naming an
   object that is only a reference; an object listed twice is lifted once,
   where it is first listed. A free-text box (root or reply) cannot be
   retyped — its `/AP` draws its words. A file certified with DocMDP `/P` 1
   or 2 refuses editing or removing the comments it carries
   (`EditRefusal::CertifiedDocument`).
3. **Commands**: `AddReply`, `SetReviewState`, `EditCommentText` build
   ordinary `AddAnnotation`/`ReplaceAnnotation` commands; removing a comment
   removes its thread (children with the root) as one
   `RemoveAnnotations`, whose undo is `RestoreAnnotations` putting each
   one back in its own slot — not a `Batch` of `RemoveAnnotation`.
4. **Save**: write `/T`, `/CreationDate`, `/M`, `/NM`, `/IRT`, `/RT`,
   `/StateModel`, `/State`; `/AP` for the `/Text` icon.
5. **Query**: a separate `comment_threads()` returns threads
   (`CommentThread { root, replies, state }`) with ids for every entry the
   model holds; the flat `comments()` list is kept for the shells that read
   it, and now carries the ids of lifted file comments too. Those ids are
   not in `annotations()` (pdfium draws lifted comments, no overlay does),
   so a shell selects a comment's annotation only when `annotations()`
   lists it.
6. **FFI**: same surface for the other shells; web's T-241 list migrates.
7. Permissions: all writes go through the existing annotation permission gate
   (`refusal-annotation-forbidden`); the panel stays readable.

## 6. Linux GTK changes

- `app/comments/` module: column widget, card widget, layout (anchor → y with
  overlap push), selection model, header menu.
- Overlay: note icon instead of outline; anchor tint on hover/focus; faded
  when resolved.
- Selection toolbar / context menu "Nota" → "Comentar" creating a
  highlight-anchored comment and opening its card inline (replaces the modal
  dialog in `annotations/note.rs`).
- Settings: comment author name.
- Strings in `en.ftl` / `es.ftl`.

## 7. Phases

0. Fixes that stand alone, ahead of this: note icon on the canvas; Annotate
   tab leaving content-edit mode.
1. Core: metadata, replies, state, threads query, save/round-trip tests
   against Acrobat-made fixtures.
2. Core: file comments editable (9.1).
3. Linux: column, cards, inline compose, author setting.
4. Linux: selection, bulk delete, filters, undo.
5. Windows, Android (bottom sheet, 3.6), web (column, or the sheet when
   narrow).

## 8. Tests

- Round trip: Vitela → save → reopen keeps author, dates, replies, state.
- Interop fixtures: comments + replies + resolved made in Acrobat open as
  threads; Vitela output opens as threads in Acrobat and pdf.js (manual).
- Bulk delete of N threads is one undo; undo restores order and replies.
- Layout: overlapping anchors never overlap cards; focused card aligns.

## 9. Open questions

1. ~~File comments~~ **Decided:** behave like Docs — file comments can be
   edited, replied to, resolved and deleted like the user's own (5.2).
   Author and date are optional on every comment (3.5).
2. ~~Comment on selected text~~ **Decided:** the selected text is
   highlighted (`/Highlight` + `/Contents`) and its card sits beside it in the
   column (3.2). The `/Text` icon is only for comments on a point.
3. ~~Edit others' comments~~ **Decided:** every comment is editable,
   whoever wrote it; editing never changes its `/T` (author stays the
   original), only `/Contents` and, when the date setting is on, `/M`.
4. ~~Column visibility default~~ **Decided:** auto-show when the document has
   comments. A future Settings screen (Vitela has none yet; it is its own
   piece of work) offers "Columna de comentarios": Automática (default),
   Siempre visible, Siempre oculta, Solo contador (a toolbar badge with the
   comment count that opens the column on click). The toolbar toggle (3.1)
   overrides the setting for the current document only.
5. ~~Locking a comment~~ **Decided:** a per-comment padlock that sets
   `Locked` + `LockedContents`, removable on purpose through Desbloquear
   (3.3); presented as protection against accidental changes. Background:
   PDF cannot enforce authorship — `/T` is plain text anyone can type, so
   "only the same user edits it" is not provable from the file. What PDF does
   offer is the annotation flags `Locked` (bit 8: no move/resize/delete) and
   `LockedContents` (bit 10, PDF 1.7: no text change), which Acrobat honours
   and any editor can clear. Real enforcement needs a digital signature over
   the document, which freezes all annotations, not one author's.
   **Scope (decided):** the padlock goes on the thread root and freezes the
   whole thread, not just the root's text: while it holds, the root cannot be
   retyped, moved, resized, restyled or deleted, the thread takes no new
   reply and no resolve or reopen, and no reply in it — found up the parent
   chain, replies to replies included — can be retyped. Each refusal names
   the root. Unlocking is always allowed, and undoing a lock always works:
   the rule is enforced where edits are built (`pdf_annotate::comments`),
   not when they are applied.
