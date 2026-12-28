# @vitela/viewer

Vitela's PDF editor for any web page: view, organize (reorder, rotate,
delete, add blank pages and pages from other PDFs), annotate, stamp (a picture
picked, dropped or pasted), search, select text and
save, all in the browser on top of [`@vitela/core`](../vitela-core/README.md)
(the engine, as WebAssembly in a Web Worker). No server: documents never
leave the page.

React and React DOM 19.3.1 are peer dependencies. A page that does not use
React itself mounts the editor with `mountViewer` and never touches React,
but the two packages still have to be installed.

## Install

```bash
npm install @vitela/viewer react@19.3.1 react-dom@19.3.1
```

`@vitela/core` comes with it, at the same version. Both packages are published
from `npm-v*` tags of the Vitela repository
([`npm-release.yml`](../../.github/workflows/npm-release.yml)), with provenance.
To try a build that is not on npm, see
[`examples/embed-vite`](../../examples/embed-vite): it installs both packages
from `npm pack` tarballs.

## Usage

Import the stylesheet once, and **give the editor's container a height**:
the editor fills its container (`height: 100%`), it does not size itself.

### React

```tsx
import { VitelaViewer } from '@vitela/viewer';
import '@vitela/viewer/style.css';

export function Editor() {
  return (
    <div style={{ height: 600 }}>
      <VitelaViewer
        source="/files/report.pdf"
        onSave={async (bytes, name, type) => {
          await fetch(`/api/files/${encodeURIComponent(name)}`, {
            method: 'PUT',
            headers: { 'Content-Type': type },
            body: bytes,
          });
        }}
      />
    </div>
  );
}
```

### Without React

```ts
import { mountViewer } from '@vitela/viewer';
import '@vitela/viewer/style.css';

const viewer = mountViewer(document.getElementById('editor')!, {
  source: '/files/report.pdf',
  onSave: (bytes, name) => upload(bytes, name),
});

viewer.open(someFile);      // a File, a Uint8Array or a URL
viewer.save();              // as the Save button: bytes go to onSave
viewer.destroy();           // unmounts, closes the document, stops the editor's engine
```

## Options

`<VitelaViewer>` props, and `mountViewer`'s options (the same, minus `ref`):

| Option | Default | What it does |
|---|---|---|
| `source` | none | The PDF to open once the engine is ready: a `File`, a `Uint8Array` or a URL (`string` or `URL`, fetched with `fetch`; relative URLs resolve against the page). A new value opens the new document. Bytes are copied: your array stays usable. |
| `name` | the URL's file name, else `document.pdf` | The document's name (status line, and the name `onSave` receives). A `File` keeps its own unless you give one. |
| `engine` | none | An engine you started with `createEngine()` from `@vitela/core`. It keeps running after the editor unmounts (the editor only closes its document). Passing a different engine closes the open document in the old one, drops its unsaved edits, and reopens the latest `source`/`open()` in the new one once it is ready. |
| `engineOptions` | `{}` | Options for the engine the editor starts itself when given no `engine` (see `createEngine` in `@vitela/core`: `assetBaseUrl`, `workerUrl`, `loadTimeoutMs`). Read once, at mount. That engine is terminated when the editor unmounts. |
| `onSave` | none | `(bytes, name, type) => void \| Promise<void>`: receives every file the editor writes — every save, and the other files below — with its media type. A rejection fails that write and the editor says so; once a save resolves the editor counts the edits as saved. Without it, a save writes over the opened file when the browser allows it (Chromium's file handles), else downloads, and every other file downloads; **Save as** (a menu on Save, Ctrl/⌘+Shift+S) is offered only then, see [Save as](#save-as). |
| `filePicker` | `true` | Whether the editor offers its "Open PDF" button. Dropping a PDF on the editor still opens it. |
| `initialScreen` | `'view'` | The screen every document opens in: `'view'` or `'organize'`. |
| `eventScope` | `'editor'` | Which page events the editor takes; see [Keys and drops](#keys-and-drops). `'window'` is for a page that is all editor. |
| `locale` | the browser's | The editor's language, a BCP 47 tag: `es` and every `es-*` (`es-MX`, `es-419`) give Spanish, anything else English. Without it the editor takes the first of `navigator.languages` it has (Spanish or English), else English. A new value switches the language. |
| `ref` | none | (React only) a `VitelaViewerHandle`: `open(source, name?)` and `save()`, as on `mountViewer`'s handle. |

`open` and `save` return nothing: the editor shows how the open or the save
went in its own status line, and saved bytes arrive in `onSave`. Calls on a
`mountViewer` handle after `destroy()` do nothing.

What reaches `onSave`, told apart by name and `type`:

| From | `name` | `type` | Counts the edits as saved |
|---|---|---|---|
| Save, Save anyway, Save a copy | the document's name | `application/pdf` | yes |
| Compress | `<name>-compressed.pdf` | `application/pdf` | no |
| Flatten annotations | `<name>-flattened.pdf` (`-aplanado` in Spanish; protected when the document is) | `application/pdf` | no |
| Protect | `<name>-protected.pdf` (encrypted: it needs the open password chosen in the dialog) | `application/pdf` | no |
| Extract (Organize, or a page's right-click menu) | `<name>-extract.pdf` (protected when the document is) | `application/pdf` | no |
| Split (Organize) | one call per part, named by the engine: `<name>-part<n>.pdf`, `n` zero-padded to the number of parts | `application/pdf` | no |
| Export images | one call per page, named by the engine: `<name>-<page>.png` or `.jpg`, the page number zero-padded to the page count (`report-03.jpg`) | `image/png` or `image/jpeg` | no |
| Export summary (comments) | `<name>-comments.md` or `.csv` (`-comentarios` in Spanish) | `text/markdown` or `text/csv` | no |

### Save as

Without `onSave`, a menu on the Save button (and Ctrl/⌘+Shift+S) saves the
document under another name: to a file chosen in the browser's picker, which
becomes the open document's file (Chromium), or as a downloaded copy under a
name the editor asks for (elsewhere, and in a cross-origin frame). With
`onSave` the names and places are yours, so there is no Save as and the key is
left to the page: offer your own, and `save()` for the bytes.

The bytes are made before the picker opens, because Chromium empties the file
chosen there: an engine error or a cancelled question touches no file. Only the
write can fail after it. It then may leave the chosen file empty (what it had is
lost if it existed; the editor never deletes it), and the editor says so, keeps
the bytes to try again or download, and marks the document unsaved. A crash
before the write ends can leave that file empty too. The document
also counts as unsaved from the pick until the write ends (`onDirtyChange`).

`DocumentWorkspace` hosts are told with `onSavedAs` (the document's new name and
handle) and `onFileWritten` (a file replaced by any save, or about to be: call
`markUnsaved()` on another workspace that has it open). Neither is waited for,
and a save goes on if one fails. A custom `delivery`
offers Save as by having `chooseFile`.

### Language

The editor speaks English and Spanish. Its messages ship inside the package
(no locale file is fetched), so a strict CSP or an offline page needs nothing
more. Messages that come from the PDF engine itself (why the core refused an
edit, a parse error) stay in English inside the translated sentence.

```tsx
<VitelaViewer locale="es" source={file} />            // always Spanish
mountViewer(element, { locale: navigator.language }); // the same as the default
```

For your own React components next to the editor, `LocaleProvider`,
`useLocale`, `detectLocale`, `resolveLocale` and `createTranslator` are
exported too (see apps/web, which translates its landing page with them).

An image export calls `onSave` once per page, in page order, waiting for each
call to settle; a rejection stops the export there and the editor says how
many pages went out. A split does the same, once per part. The images show the document as a save would write it
now, unsaved edits included.

## Bundler (Vite)

Nothing in your `vite.config` is required by the editor. The consumer's
config can be just what your page needs anyway:

```ts
// vite.config.ts
import { defineConfig } from 'vite';
import react from '@vitejs/plugin-react'; // only if your page itself uses JSX

export default defineConfig({ plugins: [react()] });
```

What was checked, with Vite 8.3.8 and the packed tarballs
(`examples/embed-vite`, Playwright in Chromium, Firefox and WebKit, dev
server and production build):

- **Dev server: no `optimizeDeps.exclude` needed.** Vite pre-bundles
  `@vitela/viewer` together with `@vitela/core` into
  `node_modules/.vite/deps/`, and rewrites the engine's
  `new Worker(new URL('./worker/worker.js', import.meta.url))` to point back
  at `node_modules/@vitela/core/dist/worker/worker.js`, so the worker and its
  WASM load from the package. Adding
  `optimizeDeps: { exclude: ['@vitela/core', '@vitela/viewer'] }` also works,
  but changes nothing.
- **Build: no `worker` or `build` options needed.** The worker is bundled
  into one file (Vite's default worker format works) and both `.wasm` files
  and the pdfium glue are emitted as assets.

Other Vite versions and other bundlers were not tested. If yours does not
follow `new Worker(new URL('…', import.meta.url))`, serve the files yourself
and pass `engineOptions: { workerUrl, assetBaseUrl }` (see `@vitela/core`).

## Editing the text of a page

In "Edit content" the tools panel shows the size, the letter spacing and the
colour of the selected text — a line, a whole paragraph, or every text of a selection — and
changes them, one undo step per change: the size and the letter spacing (which
may be negative) on Enter, on leaving the field or a step at a time, the colour from the palette or the browser's own
picker. A whole paragraph is also aligned — left, centred, right or
justified — and its line spacing set. Text whose look cannot be changed says
why. A document whose
permissions withhold content changes does not offer the mode.

Copy format takes the size, the letter spacing, the colour, bold, italic and
underline of the selected text and gives them to the next text pressed, a line
or a whole paragraph on any page, as one undo step; Escape lets go of it. By
keyboard the arrows choose that text and Enter gives it. Ctrl+Alt+C and
Ctrl+Alt+V copy and give without waiting for a press. The format is kept for
other documents of the same `EditorSession`.

## What is painted over what

In "Edit content" the tools panel's Order buttons bring the selected text,
image, shape or several items to the front, forward, backward or to the back,
one undo step each. "Forward" is over the next item that overlaps it. A button
that would change nothing is off, and says why when pressed.

In "Edit content" the tools panel shows where the selection is and how large, in
points from the top left of the page as drawn, and takes both typed: anything
is moved, one image or one shape is resized too, an image in proportion unless
that is let go. Two buttons centre the selection on the page. A value goes in
on Enter or when its field is left, and a save takes one still being typed.

In "Edit content" what is dragged, or resized by a handle, snaps to the edges of
the other items and of the page, and what is dragged to their centres too, with
a line drawn there; Alt held lets go. Shift held keeps a drag straight.

In "Edit content" the tools panel mirrors the selected images and shapes and
turns them, by a quarter or by any angle typed, as the page is drawn
(`transformOffer` and `transformContent` of `@vitela/core`); one image shows
the angle it is at.

In "Edit content" one selected image is cropped (`cropOffer` and `cropImage` of
`@vitela/core`): Crop shows the whole of it with a handle on each side and
corner, and four fields in the tools panel do the same from the keyboard.
Nothing is written until Apply; Remove crop shows all of it again. The hidden
part stays in the file: cropping is not redaction, and the panel says so.

## Keys and drops

With the default `eventScope: 'editor'`:

- The editor's keys (Ctrl/⌘+S, Ctrl/⌘+Shift+S for Save as unless you take the
  bytes with `onSave`, Ctrl/⌘+O, Ctrl/⌘+Z and Ctrl/⌘+Y, Ctrl/⌘+C, Ctrl/⌘+P,
  Escape, and Ctrl/⌘+D while an annotation, or content in "Edit content", is
  selected; and Ctrl+], Ctrl+[ and the same with Shift, never ⌘, while content
  is selected there; and Ctrl+Alt+C and Ctrl+Alt+V while text is) act only when
  the focus is inside the editor, or, when nothing has the focus, when the
  user's last click, focus or drop was inside it. Keys elsewhere on your
  page are yours.
- Ctrl++ (or Ctrl+=), Ctrl+- and Ctrl+0 (⌘ on a Mac) zoom the pages, not your
  page, under the same rule, except where text is typed. With
  `eventScope: 'window'` too they need the focus in the editor: they are how
  people zoom the browser, and anywhere else on the page they still do.
- Ctrl/⌘+P in the editor prints the editor's pages, not your page: they go
  into a hidden frame inside the editor's root, which prints itself, so your
  page's print styles are never involved. Pressed elsewhere on your page, the
  key is the browser's and prints your page as usual. On a document whose
  permissions withhold printing the editor still takes the key there, and
  prints nothing.
- Ctrl+F (⌘F on a Mac), F3 and Shift+F3 search the document, whose pages the
  browser's own find cannot read, only with the focus in the editor, with
  `eventScope: 'window'` too. Elsewhere on your page they are the browser's,
  and so is a second Ctrl+F, pressed in the search field.
- Ctrl/⌘+V: the editor listens to the page's `paste` event under the same rule
  as its keys. It takes one that brings a picture (a PNG or JPEG goes on the
  page; any other file is refused with a notice), or that comes while content
  copied in "Edit content" is held there, and cancels it (`preventDefault`).
  It leaves to your page and the browser: text, also when a picture of it comes
  along (Excel, Word); a paste in a text field, the editor's own included, or
  behind one of its dialogs; one your page already cancelled; and every paste
  made elsewhere on your page.
- Only files dropped **on the editor** open in it. A file dropped anywhere
  else on your page is your page's business: the editor does not cancel the
  event, so unless your page handles it, the browser does what it does with
  a dropped file (usually opens it in the tab).

## Styles: what is scoped and what is not

The editor's stylesheet stays under its root class `.vitela`: its tokens,
fonts and resets never reach your `html`, `body`, links or buttons. Two
things are **not** isolated (no Shadow DOM: it breaks the editor's dialogs
and text selection):

- **Your type selectors reach into the editor.** A rule such as
  `button { text-transform: uppercase }` or `p { margin: 2em }` applies to
  the editor's elements too; where both set the same property with the same
  specificity, the stylesheet loaded later wins. Prefer classes on your own
  elements, or scope your element rules (`.my-page button`).
- **The editor's class names have no prefix.** Its rules for `.dialog`,
  `.button--primary`, `.workspace`, `.page-card`, … are not under `.vitela`,
  so an element of your page with one of those classes picks them up.

The narrow-screen layout follows the viewport (`max-width: 600px`), not the
editor's container.

## Not supported yet

- Mounting the editor inside a Shadow DOM: its key and drop scoping relies on
  `contains`, which does not cross shadow roots.
- Two editors on the same page: each has its own root and scope, but this
  was not tested.
- Telling saves apart in `onSave`: when saving would break a signature, the
  editor asks, and both "Save anyway" and "Save a copy" hand the bytes to
  `onSave` under the document's name. The other files (a compressed or flattened copy,
  a protected copy, page images) are told apart by their name and `type` (see the table
  under Options).
- Editing a page's existing text (it comes with the engine's content editing).

## Lower-level exports

`DocumentWorkspace` (the editor without the engine and source wiring:
`engine`, `intro`, `standIn`, …), `useEngineStatus` and `StatusLine` are the
pieces Vitela's own web app builds its shell from. They are public but
lower-level; a host page wants `VitelaViewer` or `mountViewer`.

`VitelaViewer` and `mountViewer` stay one document at a time. For a host that
keeps several documents open (the web app's document tabs), `DocumentWorkspace`
takes three opt-in props, all additive: `onOpenRequest(source, fileHandle?)`
(a picked or dropped PDF goes to the host instead of opening in place; the
host opens it with the handle's `open`, here or in another workspace),
`onOpenAbandoned(failure | null)` (an open ended without a document: failed,
or its password prompt cancelled) and `active` (default `true`; an inactive
workspace is hidden and inert, takes no key or drop, offers no picker and
drops its page bitmaps, keeping its document, history, scroll, zoom and
screen). Its handle gains `pick()`, which shows the "Open PDF" picker from a
host's own button. Workspaces inside an `<EditorSession>` share one content
clipboard, one last drawn signature, one "Show annotations" setting and the
recent annotation colours (otherwise each keeps its own).

Ink, shapes and markup take any colour, from the palette, the browser's own
picker or the last six chosen in it. Those are forgotten with the page unless
the host provides a `localStorage`-like store (`getItem`, `setItem`) through
`<LayoutStorageContext value={…}>`, where the side columns' layout is kept
too; one that throws is as none. It goes outside the `<EditorSession>`, which
is what holds the recent colours: inside it, they are not kept. The web app gives the origin's
`localStorage`.

The signatures panel's trust list (the certificates trusted to vouch for
signers) is kept in memory unless the host hands the editor a
`TrustedCertificateStorage` (`list`, `put`, `remove` of `{ id, der }`, and
optionally `subscribe` to hear of changes made in another window) through
`<SignatureTrustProvider storage={…}>`; the web app keeps it in IndexedDB.
`memoryTrustStorage()` is the in-memory one. Every panel of one engine and
storage shares one list, and names each certificate from its stored DER.

## License

MIT OR Apache-2.0.
