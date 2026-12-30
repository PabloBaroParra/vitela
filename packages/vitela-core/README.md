# @vitela/core

Vitela's PDF engine for the browser: the Rust core (`core/pdf-wasm`) and
pdfium, both as WebAssembly, running in a module Web Worker behind a typed,
framework-agnostic client. No server: documents never leave the page.

Today the engine opens (with or without a password), renders pages to RGBA,
moves, rotates, removes and inserts blank pages (with undo/redo),
searches, selects text, and saves the document back to bytes.

## Install

```bash
npm install @vitela/core
```

Published from `npm-v*` tags of the Vitela repository
([`npm-release.yml`](../../.github/workflows/npm-release.yml)), with provenance.

## Usage

```ts
import { createEngine, PASSWORD_REQUIRED, errorKind } from '@vitela/core';

const engine = createEngine();
await engine.ready; // both WASM modules loaded

const bytes = new Uint8Array(await file.arrayBuffer());
try {
  // The buffer is transferred to the worker: `bytes` is detached afterwards.
  const { handle, info } = await engine.open(bytes);
  const page = await engine.renderPage(handle, 0, 96);
  canvas.width = page.width;
  canvas.height = page.height;
  canvas.getContext('2d')!.putImageData(new ImageData(page.rgba, page.width, page.height), 0, 0);
  await engine.close(handle);
} catch (error) {
  if (errorKind(error) === PASSWORD_REQUIRED) {
    // ask for a password and call engine.open(bytes, password)
  }
}
```

Every failure from the engine is an `EngineError` whose `name` is the core's
failure kind (`PasswordRequired`, `WrongPassword`, `TextExtractionDenied`,
`SignaturesWouldBeInvalidated`, `DocumentNotFound`, ...).

## API

- `createEngine(options?)` → `EngineClient`. The supported entry point: it
  spawns the worker, sends it the init message it waits for, and wraps it.
  It throws synchronously, before any worker exists, on an invalid option,
  on a relative URL with no page to resolve it against, or where there are
  no Web Workers (server-side rendering): call it in the browser.
  - `assetBaseUrl?: string | URL` — a directory serving `pdf_wasm_bg.wasm`,
    `pdfium.js` and `pdfium.wasm` (for example a CDN; it must allow CORS).
    Relative URLs resolve against the page. The files must be the ones this
    package version ships; see [CDN integrity](#cdn-integrity). Default: the
    copies shipped in `dist/generated/`, which your bundler emits as assets.
  - `workerUrl?: string | URL` — the worker script, for bundlers that do not
    follow `new Worker(new URL('…', import.meta.url))`. Build it from
    `dist/worker/worker.js`. Relative URLs resolve against the page.
  - `loadTimeoutMs?: number` — how long each of the three asset fetches may
    take before the engine fails (default `60000`).
- `EngineClient` — what `createEngine` returns; implements `Engine`: `ready`,
  `open`, `renderPage`, `close`, `saveToBytes`, `applyEdit`, `undo`, `redo`,
  `prepareImport`, `discardImport`, `importPrepared`, `duplicatePages`, `search`, `selectText`,
  `selectWord`, `annotations`, `comments`, `commentThreads`, `formFields`,
  `freeTextLayout`, `stampPlacement`, `holdsEncryptedContent`.
  `renderPage(document, pageIndex, dpi, options?)` draws a page whole;
  `{ hideAnnotations: true }` leaves out the annotations the file carries, for
  a reading view (form fields are still drawn). Only that picture changes:
  saves, exports and prints keep them.
  `search(document, query, options?)` is case-sensitive unless
  `{ matchCase: false }` says otherwise (`SearchOptions`): leaving it out keeps
  what the call did before the option existed. Accents count either way.
  `holdsEncryptedContent(document)` is the core's rule for whether a
  document holds anything from an encrypted PDF (the document itself, pages
  imported from one, content pasted from one): a host must never write such a
  document's `saveToBytes` anywhere the user did not choose, such as a
  crash-recovery copy, since it would be stored there decrypted.
  An edit answers with the document as it is now (`EditedDocument`: page
  sizes, page ids, blocks, undo/redo state, the session's annotations and the
  id of the one it added, the form fields, and `paintRevision`: the newest
  page-content step still applied, 0 as opened — a viewer that keeps bitmaps
  by page id and turn adds it to its key, so a watermark and its undo repaint
  the pages; and `contentBaseGeneration`: which in-memory base the
  page-content reads are valid against, bumped when the core writes pending
  content edits into a new base — a checkpoint — or undo or redo steps across
  one), and the engine has already refreshed its preview
  when the step changed the pixels, so the next render shows it.
  `applyEdit` takes a page edit (`move`/`rotate`/`remove`, or `insertBlank`: one
  A4 page, `portrait` or `landscape`, at a position) or an annotation
  edit (`AnnotationEdit`: add markup, a shape, ink, a note, free text or an
  image stamp; move, resize, recolour, restroke, retext or remove one by
  id), each one undo step. A shape and ink take an optional `stroke`
  (`StrokeStyle`: `widthPt`, a whole number from 1 to 255; `opacityPercent`,
  1 to 100; `dash`, `solid`, `dashed` or `dotted`), each part of it 1 pt,
  opaque and solid when left out; `restrokeAnnotation` changes the parts it
  names of one already there, and the snapshot says what each has
  (`Annotation.stroke`). A text box takes an optional `style`
  (`FreeTextStyle`: `font`, `helvetica`, `timesRoman` or `courier`; `sizePt`, 4
  to 400; `color`), black 12 pt Helvetica in what is left out;
  `restyleFreeText` changes the parts it names, and grows the box down when its
  text no longer fits; the snapshot has it (`Annotation.style`). Both reject
  with `TextBoxTooNarrow` when one letter would be wider than the box and with
  `TextBoxNoRoom` when the page ends before the text does (an `addFreeText`
  only when it is given a `style`); a new box is never grown, so text that runs
  past it with page to spare is added clipped. A value out of range rejects with
  `UnsupportedOperation`, as `restyleFreeText` does for what is no text box
  (`AnnotationNotFound` for one that is gone). Annotation edits change no pixels — the preview leaves the
  session's annotations out — so the UI draws them itself from
  `EditedDocument.annotations` (the same list `annotations(handle)` answers),
  and they cost no preview refresh. One markup box is one annotation: mark up
  a selection over three lines with three edits. `DocumentInfo` says whether
  annotating is allowed (`annotationEditingAllowed`); a refused edit rejects
  with `EditNotPermitted`, free text its font cannot show with
  `EncodingGap`, an undecodable stamp with `InvalidImage`, an unknown id with
  `AnnotationNotFound`. `comments(handle)` lists the file's own comments
  (read-only) and the session's notes; `commentThreads(handle)` lists them
  (`CommentThread`) with their `replies` under them, the entries of
  `comments` that are part of them (`listed`; an annotation with text grouped
  with another, `/RT /Group`, is a thread of its own), their `subtype`, `color`,
  dates (`D:YYYYMMDDHHmmSS` and `Z` or `+HH'mm'`; `null` when the file's is
  missing or not a valid date) and `fileDate` (the file's own string, of the
  last change first, to show it no more precise than it is), their `status` (`Accepted`, `Rejected`,
  `Completed` or `null`), whether that makes them `resolved`, and the
  `annotationId` `comments` gives them. By that id four annotation edits change
  a thread, of the file or of the session: `addCommentReply` (no author, no
  date), `setCommentResolved` (or reopened), `setCommentText` (its author stays)
  and `removeCommentThread` (with its replies; one the file carries is painted
  by the pages, so its removal does refresh the preview). `frozen` says why a
  thread takes none of them (`readOnly`, `locked`, `certified`; `null` when it
  does), and `textEditable` whether its text can be retyped: not a text box the
  file drew. A locked thread rejects with `UnsupportedOperation`. The list is not
  refused for permissions: check `textExtractionAllowed` before taking the text
  out of the document. `freeTextLayout` lays text out the way
  a free-text box will draw it (with that `style`, if one is given); `stampPlacement` sizes a dropped image. A
  stamp's image is copied to the worker, not transferred, and the engine
  never hands it back: keep it to draw the stamp.
  Forms: `formFields(handle)` lists the document's AcroForm fields
  (`FormField`, by `kind`: `text` with its `value`, `multiline` and
  `maxLength`; `checkbox` with `checked`; `radio` with its `buttons`, each an
  export value and its own box, and the `selected` one; `dropdown` with its
  `options`, `editable` and `selected`), the opened file's own included, so
  the list is not empty at open; `EditedDocument.formFields` is the same
  list after every step. Each has an `id`, its `/T` `name`, its `pageIndex`
  and its widget `rect` on the page as drawn (to scroll a field into view).
  List boxes, push buttons and signature fields stay in the file but are not
  listed. `applyEdit(handle, { kind: 'setFieldValue', fieldId, value })`
  fills one in as one undo step, `value` being `{ kind: 'text', text }`,
  `{ kind: 'checked', checked }` or `{ kind: 'choice', option }` (an export
  value for a radio group; `null` chooses nothing). Unlike an annotation
  edit, a fill changes the pixels — pdfium paints the field — so the engine
  refreshes its preview inside the same request, and on the fill's undo and
  redo: the next render already shows the value. `DocumentInfo` says
  whether filling is allowed (`formFillAllowed`, the same permission bit as
  annotating); a refused fill rejects with `EditNotPermitted` (asked
  first), an unknown id with `FormFieldNotFound`, and a value the field
  cannot hold (the wrong kind, a choice it does not offer, text past its
  `maxLength`) with `UnsupportedOperation`. Filling a field with the value
  it already has is still a step: compare before you send.
  Form authoring (T-270): `applyEdit` also creates and changes fields, each
  as one undo step that refreshes the preview like a fill.
  `{ kind: 'addFormField', page, fieldKind, rect, name }` places a `text`
  field (single-line), an unchecked `checkbox`, a `radio` group of two
  buttons ("Option 1" over "Option 2", stacked in the box) or a `dropdown`
  offering the same two, in 12 pt black Helvetica, named `name` (trimmed)
  or, when `null`, after its kind (`Text_1`, `Checkbox_1`, ...: the native
  shells' names). `moveFormField` and `resizeFormField` (`fieldId`, `rect`)
  give it a new box — a radio group's buttons go and scale with it —
  `renameFormField` (`fieldId`, `name`) a new `/T`, and `removeFormField`
  (`fieldId`) takes it away. Boxes are on the page as drawn, so a field
  placed on a turned page lands where it was drawn. A field placed this
  session lists with `existing: false`. `formFieldEditingRefusal(handle)`
  says why the document refuses all of these (it needs the modify-contents
  permission on top of the fill one), or `null`; a refused edit rejects
  with `EditNotPermitted` (asked first), then `PageIndexOutOfBounds` or
  `FormFieldNotFound`, then `UnsupportedOperation` for a box with no area
  or a name that is blank or another field's.
  Adding other PDFs takes two steps: `prepareImport(bytes, password?)` opens
  one source (a locked one rejects with `PasswordRequired`/`WrongPassword`
  until given its password), and `importPrepared(handle, ids, index)` adds
  every prepared source at once as one undo step (`ImportedDocument`: the
  edited document plus each source's block id); `discardImport` drops a
  source a pick abandoned.
  `duplicatePages(handle, from, count)` puts a copy of a run of pages right
  after it as one undo step, unsaved edits included, and answers a
  `DuplicatedDocument`: the edited document and `notes`, what the copies lack
  (`links` to other pages, duplicated with them or not, accessibility
  `tags`, the names of form `fields`). In `info.blocks`, copies listed apart
  from their originals say what those are from (`source.copyOf`). A page with a
  signature, an XFA form or layers rejects with `UnsupportedOperation`; a
  protected document with unsaved edits on its pages with `UnsavedPageEdits`
  (`UNSAVED_PAGE_EDITS`), until the saved file is opened: a save alone does
  not clear the edits.
  Compress: `compressPresets()` lists the presets (`lossless`, `balanced`,
  `small`, the core's own order); `compressionRefusal(handle)` says why a
  document cannot be compressed (`CompressRefusal`: today only
  `encryptedDocumentNotRewritable` — the web keeps a document's protection —
  with the core's message) or `null`; `compressionInvalidatesSignatures(handle)`
  is `true` for a signed file even with nothing edited (a compressed save is
  always a full rewrite). `saveCompressedToBytes(handle, preset,
  invalidateSignatures)` answers a `CompressedDocument`: the PDF with every
  edit (the bytes are transferred), `beforeBytes` (the ordinary save's size,
  not the opened file's), `afterBytes`, `savedBytes`, `reduced` and
  `refusals`. When `reduced` is false the bytes are the ordinary save: there
  is no smaller copy. It records no edit, and rejects with
  `SignaturesWouldBeInvalidated` unless told the user agreed.
  Protect: `protectionRefusal(handle)` says why a document cannot be
  protected (the core's clause: today only a document whose permissions
  withhold modification — the Windows and Android gate) or `null`;
  `protectionInvalidatesSignatures(handle)` asks whether the protected copy
  breaks a signature. `protectToBytes(handle, { openPassword,
  permissionsPassword }, invalidateSignatures)` answers the PDF with every
  edit under new AES-128 protection, every permission granted (the bytes are
  transferred). Both passwords are required and must differ — the core's
  rule: it rejects with `InvalidPasswords` (`INVALID_PASSWORDS`) and its
  sentence, so the UI need not repeat it. It also rejects with
  `EditNotPermitted`, `SignaturesWouldBeInvalidated` (unless told the user
  agreed) and `SaveFailed`. It records no edit, the open document's own
  protection does not change, and the engine keeps neither password.
  Sign with a certificate: `signingRefusal(handle)` says why a document
  cannot be signed (its permissions withhold form-field changes, or it has no
  pages) or `null`. `openSigningCertificate(pfxBytes, password)` unlocks a
  `.pfx`/`.p12` in the engine's worker (the bytes are transferred) and answers
  a `SigningCertificate`: an `id` and its `identities` (`id`, `displayName`,
  `signerName` — the certificate's common name). The private key stays in
  the worker; a wrong password rejects with `WrongPassword`
  (`WRONG_PASSWORD`), a file the adapter cannot read with
  `UnsupportedOperation`. `signToBytes(handle, certificate, identityId,
  { pageIndex, rect, lines, reason?, location? })` answers the signed PDF
  (transferred): the document's pending edits saved first, then the signature
  appended as an incremental update (a detached CMS over the `/ByteRange`).
  `rect` is the visible box on the page as drawn (top-left points, the
  page's rotation applied), `null` for an invisible signature; `lines` are
  drawn in it in Helvetica. It records no edit and rejects with
  `EditNotPermitted`, `PageIndexOutOfBounds`, `SignaturesWouldBeInvalidated`
  (pending edits that need a full rewrite of a signed file) and
  `SaveFailed`. `closeSigningCertificate(id)` drops the certificate; the
  engine keeps no password. No timestamp, OCSP or CRL is embedded.
  Read the signatures a document carries: `readSignatures(handle, trusted)`
  answers `{ signatures, pendingEdits }`, each signature with its
  `fieldName`, `pageIndex`, `signerName`, `reason`, `location`, `signedAt`
  (ms; the document's own claim), `status` (`valid`, `modifiedAfter`,
  `invalid` with its `problem` code, `unsupported` with an English
  `unsupportedReason`), `identity` (`trusted`, `notTrusted`, `expired` — a
  trusted chain with a certificate outside its validity — `unknown`)
  checked against `trusted`
  (DER certificates), and the `signerCertificate` (DER). Checked offline,
  against the file as opened (`pendingEdits` says when the session has
  edits the check did not see). `describeCertificate(der)` answers a
  certificate's `commonName`, `subject`, `notAfter` and canonical `der`, or
  `null`, for a trust list.
  Document properties: `documentProperties(handle)` answers the six text keys
  of `/Info` (`title`, `author`, `subject`, `keywords`, `creator`,
  `producer`; `null` for an absent key) as the next save would write them —
  the last pending change's, else the file's — however restricted the
  document is. `metadataRefusal(handle)` says why they cannot be changed (the
  core's clause: the document's permissions withhold modification, the gate
  every native shell asks) or `null`. A change is an ordinary edit:
  `applyEdit(handle, { kind: 'setDocumentProperties', properties })` records
  one undo step (an empty or `null` key is removed, the creation and
  modification dates are kept, the values the document already has record
  nothing) and rejects with `EditNotPermitted` on a refused document; Save
  writes it into `/Info`. No XMP stream is written, as on the native shells.
  Watermarks: `watermarkDefaults()` answers the core's starting looks (text:
  size in points, opacity, angle, over the content; picture: scale, opacity,
  angle, behind the content), and `watermarkRefusal(handle)` says why no
  stamp can be added (the core's clause: the document withholds
  modification, or its encryption cannot survive the rewrite) or `null`.
  `applyEdit(handle, { kind: 'addWatermark', pages, mark, opacity,
  rotationDegrees, behind })` stamps `mark` — `{ kind: 'text', text,
  fontSize }` in Helvetica and the core's grey, or `{ kind: 'picture', image,
  scale }` with PNG or JPEG bytes — on the 0-based `pages`, as one undo step
  that refreshes the preview and that Save paints into each page's content
  stream. It rejects with `EditNotPermitted` (or `UnsupportedOperation`) as
  `watermarkRefusal` says, `PageIndexOutOfBounds`, `EncodingGap`,
  `InvalidImage`, or `UnsupportedOperation` for blank text, a repeated page
  or a look outside the core's ranges; nothing is recorded then. A page whose
  content stream the core cannot rewrite (a chain of filters) fails the
  preview refresh, and the stamp is taken back out (`SaveFailed`).
  The page-content model (T-258, read-only; the edits come in T-259 on):
  `contentEditingRefusal(handle)` says why an editor of the page content
  cannot be offered (the core's clause: the content edit's own gate — the
  modify permission, or an encryption the full rewrite cannot keep — then the
  text permission every content read is behind) or `null`.
  `readPageContent(handle, pageIndex)` answers what the page paints, every
  pending content edit laid on: its text runs (`ContentRun`: id, box on the
  page as drawn, the font's resource name and kind, text, and `editable`,
  `false` when the font does not say what every code is), images
  (`ContentImage`) and vector paths (`ContentPath`, stroked, filled or both).
  It parses the page on every call — cache by page id, `paintRevision` and
  `contentBaseGeneration`, and ask only for the pages in view.
  `readTextBlocks` and `readParagraphBlocks` group the runs into one-line
  blocks or into paragraphs (`TextBlock`: member run ids, box, text, lines,
  leading, alignment — the core's grouping), `textRunStyle(handle,
  pageIndex, runId)` reads a run's base font, size, colour, spacing and face
  (`null` for a run only a pending insertion added), `pageFontFamilies`
  each font's `/BaseFont` by resource name, and `contentBaseGeneration` the
  current base. The reads reject with `TextExtractionDenied`,
  `PageIndexOutOfBounds`, and `textRunStyle` with `UnsupportedOperation` for
  an id the page does not hold now.
  Text runs (T-259) are edited through `applyEdit` with a `TextRunEdit`
  naming a run by the id its page's last read handed out: `retypeTextRun`
  (`text`), `moveTextRun` (`dx, dy` points on the page as drawn),
  `removeTextRun` and `restyleTextRuns` (`runIds` and a `TextRunLook`: bold,
  italic, underline, strike — all of them one step). Each is one undo step
  and moves `paintRevision`; a second retype or move of the same run folds
  into its step, and an edit that changes nothing records nothing. They
  reject as `contentEditingRefusal` says, then `PageIndexOutOfBounds`,
  `UnsupportedOperation` for a run the page does not hold now, or
  `EncodingGap`. `textRunLook(handle, pageIndex, runId)` reads how a run looks
  now, a queued restyle included, and whether bold / italic can come off
  (`canRemoveBold`: `false` for a bold font whose page has no regular
  sibling); `textRunFontProgram` hands out the program its font embeds
  (`FontProgram`: `format` and `bytes`; `null` for a standard-14 font).
  The size, the letter spacing and the colour of text: `textOffer(handle, pageIndex, runIds)` reads
  how runs look now, one entry per run the page paints them with — `sizePt`,
  `letterSpacingPt` (added after each letter; may be negative), `color`
  (`null` for one that cannot be read) and why they cannot change
  (`sizeRefusal`, of the letter spacing too, and `colorRefusal`: a
  `TextStyleRefusal`, or `null`).
  When the runs are exactly one paragraph of several lines, `paragraph` says
  how those are arranged, else it is `null`: `alignedAs` (every
  `TextAlignment` they are at already), `leadingPt` (baseline to baseline, on
  average), `evenlySpaced`, and why they cannot be moved at all (`refusal`),
  spaced (`spacingRefusal`), justified (`justifyRefusal`) or put to an edge or
  the centre (`edgeRefusal`).
  `applyEdit` with a `setTextStyle` (`page`, `members` and a `change`:
  `sizePt`, 1–1000, `letterSpacingPt`, -0.2–1 times the size, `color`, and for a whole paragraph `alignment` and
  `leadingPt`, 0.9–2.4 times the size; any of them together) gives every run among the members the
  change as one step of its own; the images and shapes among them are left
  alone. Its answer has `styledMembers`: the members by the ids their page has
  for them now, in the order given, or `null` when one cannot be told — text
  that changed may be anywhere, so do not look for it by its place. Some
  refusals are known only by trying: `textStyleRefusal(error)` reads the same
  `TextStyleRefusal` from what it rejects with, or `null`.
  The format of one text given to another: `copyTextFormat(handle, pageIndex,
  runIds)` answers a `TextFormat` — `sizePt`, `letterSpacingPt`, `color`,
  `bold`, `italic`, `underline`, each only when it is the same all along the
  runs. It is a plain value of no document: keep it and give it to any text
  with a `giveTextFormat` edit (`page`, `members`, `format`), one step whole or
  not at all. Its answer has `formatGiven`: `changed` (`false` when the text
  looked so already, which records nothing) and `members`, as `styledMembers`
  above. Both reject with a `TextFormatRefusal` as their kind
  (`textFormatRefusal` tells one), and giving it also as `setTextStyle` does
  (`textStyleRefusal`).
  What is painted over what: `restackOffer(handle, pageIndex, members)` reads
  which ways a selection can go — `forward` (over the next item that overlaps
  it), `backward`, `toFront`, `toBack`, each `null` when it can or a
  `RestackRefusal` — or `null` when the page cannot say without trying.
  `applyEdit` with a `restackContent` (`page`, `members`, `to`) does it as one
  step; the members keep their order among themselves. Its answer has
  `restackedMembers`, as `styledMembers` above: things that overlap may be in
  the same place, so do not look for them by it. It rejects with the
  `RestackRefusal` as its kind (`restackRefusal` tells one), or `SAVE_FIRST`
  for an item with an unsaved edit that only the saved file can tell from
  another.
  Mirroring and turning images and shapes: `transformOffer(handle, pageIndex,
  members)` reads why a selection cannot be (`refusal`, a `TransformRefusal`;
  text never can, nor what holds some), the `angle` one image alone is at, and
  whether it is `oblique`: a `resizeImage` to other proportions would slant
  it. `applyEdit` with a `transformContent` (`page`, `members`, `change`: a
  `{ mirror: 'horizontal' | 'vertical' }` or a `{ turn: degrees }`) does it
  about the middle of the box they cover together, as one step. Both are as
  the page is drawn, and a turn is clockwise, so set an image to an angle by
  turning it by what is missing. Its answer has `transformedMembers`, as
  `styledMembers` above; it rejects with the `TransformRefusal` as its kind
  (`transformRefusal`), or `SAVE_FIRST`.
  Cropping one image: `cropOffer(handle, pageIndex, imageId)` reads why it
  cannot be (`refusal`, a `CropRefusal`), how much is `hidden` on each side,
  the `corners` of the whole of it and the part that has to stay in sight
  (`least`). `applyEdit` with a `cropImage` (`page`, `imageId`, `hidden`) hides
  that much of the whole image, in place of any earlier crop, as one step; four
  zeros show it whole. The sides are as the page is drawn and the lengths are
  points along the image's own edges. Its answer has `croppedMembers`, as
  `styledMembers` above; it rejects with the `CropRefusal` as its kind
  (`cropRefusal`), or `SAVE_FIRST`. The hidden part stays in the file: this is
  not redaction. `renderUncropped(handle, pageIndex, imageId, dpi, options?)`
  is `renderPage` with nothing of that image hidden, to show what is being
  cropped; it records nothing.
  Images (T-260) are edited through `applyEdit` with an `ImageEdit` naming an
  image by the id its page's last read handed out: `moveImage` (`dx, dy`
  points on the page as drawn), `resizeImage` (`rect`, the box on the page as
  drawn), `removeImage`, `replaceImage` (`bytes`, a PNG or JPEG) — or a new
  one: `insertImage` (`page`, `at`, the top-left corner on the page as drawn,
  and `bytes`; the size is the core's, the image's own proportions with the
  longest side two inches, the same box `stampPlacement` answers). Each is
  one undo step and moves `paintRevision`; a second move or resize of the
  same image (a resize after a move too) folds into its queued edit and is
  still a step of its own, and one that
  changes nothing records nothing. They reject as `contentEditingRefusal`
  says, then `PageIndexOutOfBounds`, `UnsupportedOperation` for an image the
  page does not hold now or a box with no area, or `InvalidImage`.
  Vector paths (T-263) — rules, borders, shaded boxes — are edited through
  `applyEdit` with a `PathEdit` naming a path by the id its page's last read
  handed out: `movePath` (`dx, dy` points on the page as drawn), `resizePath`
  (`rect`, the box on the page as drawn: the core rewrites the coordinates,
  so the line width is kept, and a side the path is flat along — a rule's
  height — stays flat whatever `rect` gives it) and `removePath`. Each is one
  undo step and moves `paintRevision`; a second move or resize of the same
  path, or its removal, folds into its queued edit and is still a step of
  its own, and one that changes nothing
  records nothing. They reject as `contentEditingRefusal` says, then
  `PageIndexOutOfBounds`, or `UnsupportedOperation` for a path the page does
  not hold now or a box that takes a side it has to nothing.
  Text as blocks (T-261) is edited through `applyEdit` with a
  `TextBlockEdit`: `retypeTextBlock` (`page`, `runIds` — a block's runs
  exactly as `readParagraphBlocks` lists them — and `text`, each line break
  the reader's) retypes a whole block as one step: a paragraph wraps every
  typed line to its width and paints the lines it grows like its own, a
  one-line block puts all of the text in its first run, text with nothing to
  show removes the block, a second retype of the same block folds into its
  step and the text it shows records nothing; `insertText` (`page`, `at`, the
  top-left corner on the page as drawn, `text` — one line — and `sizePt`,
  1–72) paints a new line in Helvetica under a fresh font resource. Both
  reject as `contentEditingRefusal` says, then `PageIndexOutOfBounds`,
  `UnsupportedOperation` for runs that are not one block now or an insertion
  with nothing to show, a line break or a size out of range, or
  `EncodingGap`.
  Several items at once, and the content clipboard (T-262): every content
  item reads with `pending` — `true` while only an unsaved insertion or paste
  holds it. `applyEdit` takes a `SelectionEdit`: `moveContentSelection`
  (`page`, `members` — `{ runIds, imageIds, pathIds }` from the page's last
  read — and `dx, dy` on the page as drawn) and `removeContentSelection`
  (`page`, `members`), one step each; a second move of the same selection
  folds into its step, a zero move records nothing, a selection that is
  exactly what a pending paste added moves the paste itself, and part of one
  is refused (`UnsupportedOperation`) until a save. `copyContentSelection(handle,
  pageIndex, members, forCut?)` answers a `ContentClip` — `pdf` (a one-page
  PDF, transferred), `bbox` (the core's box, PDF points), `rect` (that box
  on the source page as drawn) and `fromEncrypted` (whether the session held
  anything from an encrypted PDF) — and records nothing; members with an
  unsaved edit are copied as they read now. It rejects with
  `TextExtractionDenied`, or, with `forCut`, `EditNotPermitted` ("cutting
  content is not permitted": a cut needs extraction and content editing)
  before anything is read; then `PageIndexOutOfBounds` or
  `UnsupportedOperation`. A cut is that copy and a `removeContentSelection`
  after it. `pasteContent` (`page`, `clip` handed back unchanged, `at` the
  box's top-left corner on the page as drawn) writes the clip as one step,
  onto any page of any document of the session; it rejects as
  `contentEditingRefusal`'s first gate says, then `PageIndexOutOfBounds`.
  `checkImageReplacement(handle, pageIndex, imageId)` resolves when the image
  can be replaced and rejects with the core's refusal otherwise
  (`EditNotPermitted`, or `UnsupportedOperation`: an unsaved edit in a
  session that cannot checkpoint, a picture undo could not put back): ask it
  before opening a file picker.
  Extract and Split: `extractionRefusal(handle)` says why no page can leave
  the document (the core's sentence: its `/P` withholds extraction — bit 5,
  not page assembly — or its encryption cannot survive the rewrite, e.g.
  opened with only one of its two passwords) or `null`;
  `extractSourceIsSigned(handle)` says whether the file as opened is signed
  (an extracted copy's signature no longer verifies). `extractPages(handle,
  pages)` answers a new PDF of `pages` (zero-based, ascending, unique; the
  current order) with every pending edit, protected as the source is (the
  bytes are transferred); it rejects with `InvalidPageSelection`,
  `PageIndexOutOfBounds`, `UnsupportedOperation` and `SaveFailed`, and
  records no edit. `planSplit(cuts, totalPages, documentName)` answers the
  `SplitPart`s (`{ first, last, fileName }`, `report-part1.pdf`…) a split
  after the one-based pages `cuts` (`"3,7"`) makes, by the core's grammar and
  names (rejects with `InvalidPageSelection` and a sentence: one page, no
  cut, a cut after the last page); each part is then one `extractPages`.
  Flatten: `flattenRefusal(handle)` says why the annotations cannot be made
  part of the pages (the core's sentence: the permissions withhold changing
  the pages or the annotations, or the encryption cannot survive the rewrite)
  or `null`. `flattenToBytes(handle)` answers a `FlattenedDocument`: a new PDF
  (`bytes`, transferred) with every pending edit, protected as the source is,
  and its report — `flattened`, `keptWithoutAppearance` and `keptHidden`
  count annotations, `signed` says a signature will not verify in it. Links,
  form fields, attached files and redaction marks stay as they are and are not
  counted. It rejects with `EditNotPermitted`, `UnsupportedOperation` and
  `SaveFailed`, and records no edit.
  Images to PDF: `imagesToPdf(images, { pageSize, margin })` needs no open
  document. It answers a new PDF with one page per image (PNG or JPEG bytes,
  transferred), in order: `pageSize` `fit` makes each page the image itself
  (one pixel a point, scaled down whole past A4's long side, 842 pt), `a4` and `letter`
  turn to landscape for a wide image and scale it to fit inside the margin,
  centred; `margin` is `none` or `small` (20 pt, A4 and Letter only). A JPEG
  goes in as it is (`/DCTDecode`, baseline or progressive, gray or RGB),
  its EXIF orientation drawn by the page, cut at its end-of-image marker and
  its metadata (EXIF, XMP, MPF, comments) dropped; anything else is re-encoded, and a PNG keeps its alpha
  as a soft mask. It answers `{ kind: 'created', bytes }`; `{ kind:
  'unreadable', index, reason }` when an image cannot be read (`index` says
  which to name); or `{ kind: 'tooLarge' }` when the images add up to more
  than 384 MiB, or those it re-encodes need more than 512 MiB of pixels
  together (fewer at a time would fit).
  Nothing is made on a refusal. It rejects with `UnsupportedOperation` (no
  images) and `SaveFailed`.
  Export images: `imageExportFormats()` (`png`, `jpeg`; there is no JPEG
  quality — the core's encoder has none), `parsePageSelection(input,
  totalPages)` reads `"1-3,7"` into zero-based pages by the core's grammar
  (rejects with `InvalidPageSelection`, whose message is a sentence for the
  person who typed it), `pageImageFileNames(name, pages, totalPages, format)`
  names each file (`report.pdf` page 3 of 12 as JPEG is `report-03.jpg`), and
  `firstPageTooLargeToExport(handle, pages, dpi)` names the first page over
  the raster ceiling (32 Mpx), or `null`. An export is a snapshot of what a
  save would write now — every pending edit, annotation and fill drawn in,
  no signature question since nothing is written — opened with
  `openImageExport(handle)` — it answers `{ handle, pageCount }`, the
  snapshot's own page count, which is what to plan the export against
  (rejects with `UnsupportedOperation` when the document withholds
  extraction) — read one page at a time with
  `exportPageImage(export, pageIndex, dpi, format)` (the encoded file,
  transferred; rendered by the core's renderer and encoded by its
  `encode_rgba_image`, not by a canvas) and freed with
  `closeImageExport(export)`. Close it however the export ends: the snapshot
  holds the engine's memory until then. It records no edit.
  Print: `openPrintSnapshot(handle)` opens the same snapshot **for printing
  only** — same answer, pages drawn with `exportPageImage`, freed with
  `closeImageExport` — behind the print permission instead of the
  extraction one: `DocumentInfo.printAllowed` (`/P` bit 3, or the owner
  password) says whether it is allowed, and when it is not it rejects with
  `UnsupportedOperation`. It is
  not a second way to export: its pages are drawn at 150 DPI at most, and a
  finer `exportPageImage` on it is refused with `UnsupportedOperation`. Use
  `openImageExport` to write images.
  `terminate()` stops the worker for good (every open document goes with it):
  pending and later calls fail with "the engine was terminated", and so does
  a `ready` still pending. Calling it again does nothing.
  Its constructor is public, but wrapping a port yourself is
  not a supported setup: the worker answers nothing until it receives the
  init message that `createEngine` sends.
- `EngineError`, `errorKind`, `errorMessage`, and the kind constants
  `PASSWORD_REQUIRED`, `WRONG_PASSWORD`, `TEXT_EXTRACTION_DENIED`,
  `SIGNATURES_WOULD_BE_INVALIDATED`, `EDIT_NOT_PERMITTED`, `ENCODING_GAP`, `TEXT_BOX_NO_ROOM`, `TEXT_BOX_TOO_NARROW`,
  `ANNOTATION_NOT_FOUND`, `INVALID_IMAGE`, `FORM_FIELD_NOT_FOUND`.
- Types: `Engine`, `DocumentHandle`, `DocumentInfo`, `OpenedDocument`,
  `Edit`, `PageEdit`, `AnnotationEdit`, `MarkupKind`, `FormEdit`,
  `FieldValue`, `WatermarkEdit`, `WatermarkMark`, `WatermarkDefaults`,
  `PageContent`, `ContentItem`, `ContentRun`, `ContentImage`, `ContentPath`,
  `ContentFontKind`, `TextBlock`, `TextLine`, `TextRunStyle`,
  `EditedDocument`, `Annotation`, `Comment`, `CommentReply`, `CommentThread`, `ReviewStatus`,
  `FormField`,
  `RadioButton`, `FreeTextLayout`, `FreeTextLine`, `FreeTextFont`, `FreeTextStyle`, `Rgb`,
  `PageRect`, `DocumentBlock`, `BlockSource`, `PreparedImport`,
  `ImportedDocument`, `DuplicatedDocument`, `DuplicateNote`, `PageSize`, `PagePoint`, `PageRects`, `RenderedPage`,
  `SearchHit`, `SearchOptions`, `TextSelection`, and the protocol types `MessagePortLike`,
  `RequestEnvelope`, `WorkerMessage`.

All geometry is in PDF points on the page as drawn (top-left origin,
`/Rotate` applied) — annotations, comments and form fields too, so a selection's rects
can be marked up as they come; see the doc comments in
`dist/core/types.d.ts`. The one exception is a free-text box's layout, which
is in the box's own frame and turns with the page.

## Loading failures

`engine.ready` rejects (and every pending and later call fails) with a
message naming what went wrong: the URL and HTTP status of a file that did
not load, the URL of a fetch that hit a network or CORS error or ran past
`loadTimeoutMs`, or the file whose integrity check failed.

## CDN integrity

With `assetBaseUrl`, the three files come from a host this package does not
control, so the worker checks each one before compiling or evaluating it: it
hashes the bytes with WebCrypto (`crypto.subtle.digest('SHA-256', …)`) and
compares them with the sha256 of the exact files this package version ships
(computed when the package is built, `dist/generated/integrity.js`). Any
mismatch fails the engine with
`integrity check failed for <file>: sha256 is …, expected …`. So serve the
files from the same `@vitela/core` version, unmodified; a CDN that
modifies their bytes will be refused.

WebCrypto exists only in secure contexts, so a page using `assetBaseUrl`
must be served over HTTPS (or from `localhost`). The default, bundled copies
are part of your own build and are not checked.

## Content Security Policy

pdfium's Emscripten glue (`pdfium.js`) is not an ES module and cannot be
`importScripts`-ed in a module worker, so the worker evaluates its text with
`new Function`. If you set a CSP, it needs:

- `script-src 'unsafe-eval' 'wasm-unsafe-eval'` where the worker runs —
  `'unsafe-eval'` for that `new Function`, `'wasm-unsafe-eval'` to compile the
  two WebAssembly modules (`'unsafe-eval'` already implies it; list both);
- `worker-src` (on the page) allowing the worker script's origin (`'self'`
  for the bundled worker, or the origin of `workerUrl`);
- `connect-src` (where the worker runs) allowing wherever the three assets
  are fetched from (`'self'`, or the `assetBaseUrl` host).

Under CSP Level 3, a worker loaded from a URL is governed by the policy on
its own script's response, not the page's (only `blob:`/`data:` workers
inherit the page's). So if your server sends a CSP with every response,
the one on the worker script must carry the `script-src` and `connect-src`
above; the page's needs `worker-src`. For example, with bundled assets and
the same policy everywhere:

```
Content-Security-Policy: script-src 'self' 'unsafe-eval' 'wasm-unsafe-eval'; worker-src 'self'; connect-src 'self'
```

## Bundlers

The worker and the WASM files are referenced with
`new URL('…', import.meta.url)`, which Vite and webpack 5 follow out of the
box. Two settings matter:

- **Vite:** set `worker: { format: 'es' }` (the worker is a module worker),
  keep pdfium out of data: URIs with `build.assetsInlineLimit: 0`, and
  exclude the package from dependency pre-bundling, which would break the
  relative asset URLs: `optimizeDeps: { exclude: ['@vitela/core'] }`.
- **Other setups:** copy `dist/generated/engine/pdf_wasm_bg.wasm` and
  `dist/generated/pdfium/pdfium.{js,wasm}` to one directory and pass it as
  `assetBaseUrl` (they are then integrity-checked, see above).

## Building from source

In the Vitela repository (npm workspaces at the root):

```bash
npm ci
npm run build:wasm -w @vitela/core   # core/pdf-wasm + pinned pdfium into src/generated/
npm run build -w @vitela/core        # dist/: ESM + .d.ts, worker, WASM, digests
npm run watch -w @vitela/core        # keep dist/ current while editing
npm test -w @vitela/core             # Vitest, including the real-pdfium test
```

Builds overwrite `dist/` in place, so a dev server reading it keeps working
(`apps/web`'s `npm run dev` runs `watch` alongside Vite). `npm run clean`
removes it; `npm pack` / `npm publish` always clean first.

`build:wasm` needs `rustup target add wasm32-unknown-unknown` and
`cargo install wasm-bindgen-cli --version 0.2.130 --locked`.
It then runs Binaryen's `wasm-opt -Oz` over `pdf_wasm_bg.wasm`, before the
digests are written. `scripts/fetch-binaryen.sh` downloads that one pinned
release (sha256-checked, cached in `target/binaryen/`), so a local build and CI
produce the same bytes; there is nothing to install and no way to skip it.

## Layout

```
src/
  index.ts          public entry: re-exports only
  createEngine.ts   validates options, spawns the worker, sends it init, wraps it
  core/             typed worker client, shared types, message protocol, errors
  worker/           the Web Worker: plans, fetches (with a deadline) and verifies
                    the assets, loads pdfium + core/pdf-wasm, serves requests
  generated/        build output of scripts/build-wasm.sh and the asset digests
                    from scripts/write-integrity.mjs (git-ignored)
scripts/            build-wasm.sh, fetch-binaryen.sh, write-integrity.mjs,
                    copy-assets.mjs, watch.mjs, clean-dist.mjs
licenses/pdfium/    PDFium's licence and its third-party components' licences
```

## Licence

`MIT OR Apache-2.0`. The bundled pdfium binary keeps its own licence
(BSD-3-Clause, plus the licences of the libraries built into it); the full
texts ship in [`licenses/pdfium/`](licenses/pdfium) and are listed in
[NOTICE](NOTICE).
