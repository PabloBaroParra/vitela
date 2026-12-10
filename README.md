<p align="center"><strong>English</strong> · <a href="README.es.md">Español</a></p>

<p align="center">
  <picture>
    <source media="(prefers-color-scheme: dark)" srcset="assets/brand/vitela-app-mark-dark.svg">
    <img src="assets/brand/vitela-app-mark.svg" alt="Vitela logo" width="120">
  </picture>
</p>

<h1 align="center">Vitela</h1>

<p align="center">
  <strong>An offline-first, cross-platform PDF editor with a Rust core.</strong><br>
  View, annotate, sign, and reorganize PDFs — without your documents ever leaving your machine.
</p>

<p align="center">
  <a href="https://github.com/PabloBaroParra/vitela/actions/workflows/core.yml"><img src="https://img.shields.io/github/actions/workflow/status/PabloBaroParra/vitela/core.yml?branch=main&label=core&logo=rust" alt="Core CI status"></a>
  <a href="https://github.com/PabloBaroParra/vitela/releases"><img src="https://img.shields.io/github/v/release/PabloBaroParra/vitela?include_prereleases&label=release" alt="Latest release"></a>
  <a href="#license"><img src="https://img.shields.io/badge/license-MIT%20OR%20Apache--2.0-blue" alt="License: MIT OR Apache-2.0"></a>
  <img src="https://img.shields.io/badge/telemetry-none-brightgreen" alt="Zero telemetry">
  <img src="https://img.shields.io/badge/platforms-Windows%20%C2%B7%20Linux%20%C2%B7%20Android%20%C2%B7%20macOS%20%C2%B7%20iOS-lightgrey" alt="Platforms">
</p>

<p align="center">
  <a href="https://apps.microsoft.com/detail/9n5cxsh1t5dm"><img src="https://get.microsoft.com/images/en-us%20dark.svg" alt="Get it from Microsoft" height="52"></a>
</p>

<p align="center">
  <img src="docs/store/windows/screenshots/en/01-read.png" alt="Vitela on Windows: an open PDF with the page list on the left and the annotation tools on the right" width="880">
</p>

<table align="center">
  <tr>
    <td align="center"><img src="docs/store/windows/screenshots/en/02-organize.png" alt="Vitela on Windows: organizing pages in a thumbnail grid" width="280"><br><sub>Organize pages</sub></td>
    <td align="center"><img src="docs/store/windows/screenshots/en/03-sign.png" alt="Vitela on Windows: signing a PDF" width="280"><br><sub>Sign</sub></td>
    <td align="center"><img src="docs/store/windows/screenshots/en/04-protect.png" alt="Vitela on Windows: protecting a PDF with a password" width="280"><br><sub>Protect with a password</sub></td>
  </tr>
</table>

<table align="center">
  <tr>
    <td align="center"><img src="docs/store/play/screenshots/en/02-read.png" alt="Vitela on Android: reading a PDF" width="220"><br><sub>Read on Android</sub></td>
    <td align="center"><img src="docs/store/play/screenshots/en/04-organize.png" alt="Vitela on Android: organizing pages" width="220"><br><sub>Organize on Android</sub></td>
    <td align="center"><img src="docs/store/play/screenshots/en/05-sign.png" alt="Vitela on Android: signing a PDF" width="220"><br><sub>Sign on Android</sub></td>
  </tr>
</table>

<p align="center">
  <a href="#tools--features">Features</a> ·
  <a href="#platform-status">Platforms</a> ·
  <a href="#installing-on-windows">Install</a> ·
  <a href="#building">Build</a> ·
  <a href="#roadmap">Roadmap</a>
</p>

---

*Vitela* is Spanish for vellum — the finest parchment, a writing support made
to last centuries. That is how this editor treats your documents: annotations
from other tools are preserved, encryption is never silently stripped, and
existing signatures survive your edits.

**Status: pre-release, under active development.** The core engine (rendering,
page operations, annotations, encrypted save, FFI surface) is complete and
tested; the platform shells (Linux, macOS, Windows, Android, iOS) are in
progress. The only release so far is the Windows build on the
[Microsoft Store](https://apps.microsoft.com/detail/9n5cxsh1t5dm).

## Built with AI

Vitela is written with heavy AI assistance. Most of the code, the tests and this
documentation were produced by AI coding agents working from the architecture,
conventions and reviews of a human maintainer, who owns every change that lands.
The rules those agents follow are checked into the repository — see
[CONTRIBUTING.md](CONTRIBUTING.md) for the architecture rules and workflow, and
[CLAUDE.md](CLAUDE.md) for the short agent brief.

That is a statement about *how* the project is built, not an excuse for what it
does. Every change passes the same gates regardless of who or what wrote it:
`cargo fmt`, `clippy -D warnings`, the full workspace test suite, and the CI job
that runs the tests inside a network namespace with no routes. No capability is
marked `✅` in the tables below until its tests pass. If something is wrong, it
is an ordinary bug — please open an issue.

## Principles

- **Offline-first, zero telemetry.** No network calls, ever. CI enforces this
  by running the test suite inside a network namespace with no routes.
- **Your documents stay intact.** Annotations from other editors are preserved,
  encryption is re-applied on save by default (never silently stripped), and
  saves are incremental where possible — so existing digital signatures are
  not invalidated by editing.
- **Standards-compliant output.** Annotations are written as standard PDF
  objects that render correctly in Acrobat, Preview, and other spec-compliant
  viewers.
- **One core, native shells.** All document logic lives in Rust crates; each
  platform gets a thin native UI (GTK4, SwiftUI, WinUI3, Jetpack Compose) over
  the same UniFFI bindings.

## Architecture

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


## Tools & features

On Linux and Windows, hold **Ctrl** and turn the mouse wheel over the document
to zoom in (wheel up) or out (wheel down), using the toolbar's zoom steps and
limits. Zoom follows the pointer, keeping the same page point under the cursor
where the scroll limits allow. Without Ctrl, the wheel scrolls normally; side
panels keep their own scrolling.

On Linux and Windows, hold **Space** and drag with the left mouse button over the
document to pan it in both directions, or drag with the middle button without
Space. The pointer shows a hand while Space is held and changes while dragging
(a closed hand on Linux, a move cursor on Windows). Space still types into a
focused text field, and a left press without Space reaches the page tools as
before.

On Linux, press **Ctrl+K** to open the command palette: type part of a command's
name or a synonym, in English or in the interface language and with or without
accents, then press Enter to run it. Commands the open document does not allow
stay listed, dimmed, with the reason. Esc closes the palette without moving the page.

This is the full set of tools Vitela targets. The core engine (`pdf-manip`,
`pdf-save`, `pdf-annotate`, `pdf-render`) already implements the operations
marked **Core ready**; those become available in each platform shell as the
shells land. The rest are on the roadmap.

Legend: ✅ **Core ready** — engine implemented and tested · 🚧 **In progress /
next** — actively being built · 🔮 **Planned** — on the roadmap, not started.

| Tool | What it does | Crate | Status |
| ---- | ------------ | ----- | ------ |
| Merge PDF | Combine several PDFs into one | `pdf-manip` | ✅ Core ready |
| Split PDF | Split one PDF into multiple files | `pdf-manip` | ✅ Core ready |
| Organize pages | Reorder pages by drag-and-drop | `pdf-manip` | ✅ Core ready |
| Delete pages | Remove selected pages | `pdf-manip` | ✅ Core ready |
| Extract pages | Pull pages out into a new PDF | `pdf-manip` | ✅ Core ready |
| Rotate PDF | Rotate one or all pages | `pdf-manip` | ✅ Core ready |
| Protect PDF | Encrypt with a password (new protection is AES-128; RC4-128 is reproduced, never created) | `pdf-save` | ✅ Core ready |
| Unlock PDF | Remove a known password (decrypt-on-open) | `pdf-manip` | ✅ Core ready |
| PDF to images | Export pages as PNG / JPEG | `pdf-save` | ✅ Core ready |
| Sign PDF | Drawn signatures + PKCS#7/PAdES (offline, no TSA/OCSP) | `pdf-sign` | 🚧 In progress / next |
| Create PDF | Author a new PDF, including fillable forms | `pdf-form` *(planned)* | 🚧 In progress / next |
| Add watermark | Stamp a text or PNG/JPEG picture watermark on chosen pages, over or behind the page content, as one undoable edit | `pdf-edit` | ✅ Core ready (text + picture, over/behind) |
| Add page numbers | Overlay page numbering | `pdf-annotate` | 🚧 In progress / next |
| PDF overlay | Stamp one PDF on top of another | `pdf-annotate` | 🚧 In progress / next |
| Images to PDF | Build a PDF from image files | — | 🔮 Planned |
| Extract images | Pull embedded images out of a PDF | — | 🔮 Planned |
| Compress PDF | Reduce file size | `pdf-compress` | ✅ Core ready |
| Optimize for web | Linearize for fast web viewing | `pdf-save` | 🔮 Planned |
| Convert PDF | Convert to/from other document formats | — | 🔮 Planned |
| Compare PDF | Diff two PDFs side by side | — | 🔮 Planned |
| Edit PDF | Edit page body content (text / images), in-place, no reflow | `pdf-edit` *(planned)* | 🚧 In progress / next |
| Redact PDF | Black out and remove sensitive content | — | 🔮 Planned |
| PDF OCR | Make scanned PDFs searchable | — | 🔮 Planned |
| Edit metadata | Edit the PDF's Info Dictionary (title, author, subject, keywords, dates) | `pdf-document`/`pdf-save` | ✅ Core ready |

Note: rendering remote web pages to PDF is **deliberately excluded** — fetching
a URL would break the offline-first, zero-network guarantee.

### Fillable forms

Vitela treats forms as a first-class authoring feature, not just form-filling.
When you create a PDF, you can place **fillable fields** (text, checkbox,
choice, and more) directly on the page. Those fields are then surfaced as a
**form panel in a side rail**: fill an entry in the panel and the value is
written straight into the corresponding field on the PDF, live. The same panel
works for forms authored by other tools — Vitela reads existing AcroForm fields
and lets you fill them the same way. Output is standard AcroForm, so the filled
document renders correctly in Acrobat, Preview, and other spec-compliant
viewers.

## Platform status

Where each native shell stands today. The core engine is shared; these rows
track what each shell has actually wired up and shipped, not what the engine
can do. Linux (GTK4) links the core crates directly; the others consume the
generated UniFFI bindings.

Legend: ✅ done & tested · 🚧 in progress · — not yet.

| Capability | Linux (GTK4) | Windows (WinUI 3) | macOS (SwiftUI) | Android (Compose) | iOS (SwiftUI) |
| ---------- | :----------: | :---------------: | :-------------: | :---------------: | :-----------: |
| Open a PDF | ✅ | ✅ | 🚧 | ✅ | 🚧 |
| Built-in sample document | ✅ | ✅ | 🚧 | ✅ | 🚧 |
| Recent documents (removable) | ✅ | ✅ | 🚧 | ✅ | — |
| Password-protected PDF | ✅ | ✅ | 🚧 | ✅ | 🚧 |
| Multi-page view & scroll | ✅ | ✅ | 🚧 | ✅ | 🚧 |
| Fit-to-width rendering | ✅ | ✅ | 🚧 | ✅ | — |
| Text search & navigate | ✅ | ✅ | 🚧 | ✅ | — |
| Print | ✅ | ✅ | 🚧 | ✅ | — |
| Share to another device | — | ✅ | 🚧 | — | — |
| Annotate | ✅ | ✅ | 🚧 | ✅ | — |
| Edit page content | 🚧 | 🚧 | 🚧 | 🚧 | — |
| Edit metadata | ✅ | ✅ | 🚧 | ✅ | — |
| Organize & assemble pages | ✅ | ✅ | 🚧 | ✅ | — |
| Extract pages to a new PDF | ✅ | ✅ | 🚧 | ✅ | — |
| Split into several PDFs | ✅ | ✅ | 🚧 | ✅ | — |
| Save | ✅ | ✅ | 🚧 | ✅ | — |
| Protect with a password | ✅ | ✅ | 🚧 | ✅ | — |
| Export to images | ✅ | ✅ | 🚧 | ✅ | — |
| Compress to a smaller PDF | ✅ | ✅ | 🚧 | ✅ | — |
| Add a text watermark | ✅ | ✅ | 🚧 | ✅ | — |
| Add a picture watermark, over or behind the content | ✅ | ✅ | 🚧 | ✅ | — |
| Sign | ✅ | ✅ | 🚧 | ✅ | — |
| Draw a signature | ✅ | ✅ | 🚧 | ✅ | — |
| Fillable forms | ✅ | 🚧 | 🚧 | ✅ | — |
| Command palette (Ctrl+K) | 🚧 | — | — | — | — |

Both Apple shells are `🚧` rather than `✅` for a specific reason. GitHub
Actions provides development-only evidence: for macOS it builds the shell, runs
its Swift tests and verifies the bundle; for iOS (still marked experimental) it
builds the shell, runs its unit tests on a simulator, and fails closed on the
iOS 15 floor the produced binaries actually declare. That is real automated
evidence, but it is not the same as a validated product — no test has yet run
on a physical Mac or iPhone. Each release attaches an unsigned universal Mac
build to its GitHub Release; notarization, the Mac App Store and any iOS
distribution wait for a paid Apple Developer account
(see `scripts/package-macos.sh`). The two shells share their model layer (`apps/apple/Shared`); only the
app entry point, document picking and views are per-platform.

Android's `✅` cells were each exercised end to end on an Android emulator
(x86_64, 16-KB pages) running the debug build with the same pinned PDFium the
Play bundle ships (`scripts/fetch-android-pdfium.sh`), and the resulting files
were checked off-device — saved annotations, metadata, page order and rotation,
form values, the encryption, the compressed image DPI and the CMS signature —
on top of the unit-test gate. No physical phone has run that pass yet. Editing
page content stays `🚧` as it does on Linux and Windows, and Android only
receives shared files; it does not send them.

Windows no longer omits editing: its first vertical closed in B10 (password
prompt, annotations with undo/redo, save, print, shortcuts), and retyping a
text run on the page itself — the Linux shell's content-edit mode, reached
through the FFI instead of a direct crate link — is now wired up as well. The
image tools are still broader on Linux; Windows can move and resize existing content
images through a dialog on the visible page. Windows exports pages as PNG or
JPEG with the same page ranges and DPI range as Linux, and extracts a chosen
range of pages into a new PDF the same way, sharing the core's page-pruning
cut (`pdf_document::prune`) rather than a second implementation. Windows can
move, rotate and delete pages from a thumbnail grid or whole documents from the
Documents view, and adds other PDFs' pages through the FFI's two-phase batch
import — one undo step for the whole pick, matching Linux and Android. Windows can fill,
rename and delete existing fields, and place text fields, checkboxes, radio groups and
dropdowns by clicking or dragging on a page; font family and size can be
changed in Windows, as can text color and an existing field's X/Y position,
width and height in PDF points — typed, or by dragging the field and its corner
handles on the page.

> **Keeping this table honest (for humans and AI):** when a capability ships in
> a shell **and its tests pass**, flip its cell from `—` (or `🚧`) to `✅` in the
> same change. Never mark a cell `✅` before the feature is built and tested.
>
> CI backstops part of this: [`scripts/check_readme_tables.py`](scripts/check_readme_tables.py)
> (run in the `docs` workflow) fails the build if the *Tools & features* table
> names a crate that doesn't exist in `core/`, or if either table uses a status
> symbol outside its legend. It can't verify that a `✅` cell truly has passing
> tests — that part stays on you.

## Installing on Debian / Ubuntu (beta)

> **Not published yet.** The APT repository and GitHub Releases go live with
> the first tagged release; until then the commands below will fail.

The Linux build is published to a signed APT repository (x86_64). It is a
beta: expect rough edges. One line adds the repository and installs it:

```sh
curl -fsSL https://pablobaroparra.github.io/vitela/install.sh | sh
```

The script ([`scripts/install.sh`](scripts/install.sh)) only does what the
manual steps below do, so you can read it first or run them by hand:

```sh
sudo install -d -m 0755 /etc/apt/keyrings
curl -fsSL https://pablobaroparra.github.io/vitela/vitela-archive-keyring.gpg \
  | sudo tee /etc/apt/keyrings/vitela-archive-keyring.gpg >/dev/null
curl -fsSL https://pablobaroparra.github.io/vitela/vitela.sources \
  | sudo tee /etc/apt/sources.list.d/vitela.sources >/dev/null
sudo apt-get update
sudo apt-get install vitela
```

`apt upgrade` then follows new releases. Each release also attaches the
`.deb` and an `.AppImage` to its
[GitHub Release](https://github.com/PabloBaroParra/vitela/releases).

## Installing on Windows

Vitela is on the
[Microsoft Store](https://apps.microsoft.com/detail/9n5cxsh1t5dm). The Store
installs it and keeps it up to date.

### Releasing (maintainers)

Every platform ships the same version, and the release tag is its only
source of truth. To release, run one command from any checkout:

```sh
scripts/release.sh 0.2.0-beta.1
```

The script:

- tags the current `origin/main`, never your local checkout;
- refuses a version that is not newer than the last release;
- asks before pushing.

Versions are `MAJOR.MINOR.PATCH`, optionally followed by `-alpha.N`, `-beta.N`
or `-rc.N`. [`scripts/release-version.sh`](scripts/release-version.sh)
translates them into each platform's own format.

The pushed tag starts
[`.github/workflows/release.yml`](.github/workflows/release.yml), the only
workflow a tag triggers. It runs **every** platform's test suite on the tagged
commit, the same ones that gate pull requests. Only if all of them pass does it
publish to the APT repository, the GitHub Release, the Microsoft Store and
Google Play.
Nothing publishes around that gate, because the publish workflows have no
trigger of their own.

To rehearse a release, run `release.yml` by hand (*Run workflow*). It runs the
whole gate on any branch and publishes nothing.

Each target's one-time setup is listed in its workflow header:
[`linux-release.yml`](.github/workflows/linux-release.yml),
[`windows-store.yml`](.github/workflows/windows-store.yml) and
[`android-release.yml`](.github/workflows/android-release.yml).

## Building

Requires stable Rust (edition 2021).

```sh
cargo build --workspace
```

### Running tests

`pdf-render`'s tests need the prebuilt pdfium dynamic library, which is not
committed. Populate the local cache once (one `curl` + `tar`, ~5MB) following
[core/pdf-render/vendor/pdfium/README.md](core/pdf-render/vendor/pdfium/README.md),
then:

```sh
cargo test --workspace
```

Everything else — encrypted-PDF fixtures included — is generated or committed
and works on a fresh checkout.

### The built-in sample document

Every shell packages `assets/sample/vitela-sample.pdf` and exposes it behind an
**Open sample** button, so a fresh install has something to render without the
user supplying a PDF first. All three shells package the same file; regenerate
it (byte-reproducibly) with:

```sh
cargo run -p gen-sample
```

See [assets/README.md](assets/README.md) for how each shell packages and reads
it.

### Generating FFI bindings

```sh
cargo run -p pdf-ffi --features bindgen --bin uniffi-bindgen -- \
    generate --library target/debug/libpdf_ffi.so \
    --language swift --out-dir target/bindings/swift
```

(Swap the library extension per platform: `.dll` / `.dylib` / `.so`. C#
bindings use the external `uniffi-bindgen-cs` tool — see
[spikes/uniffi-cs/README.md](spikes/uniffi-cs/README.md) for the exact version
pinning, which matters.)

## Roadmap

Rendering, page operations, annotations, encrypted save, and the FFI surface
are done. In progress / upcoming: the five platform shells, drawn signatures,
PKCS#7/PAdES cryptographic signing (offline — no TSA/OCSP), fillable AcroForm
forms — create, style, and fill standard form fields, including forms authored
by other tools — and in-place
page-body editing: replacing an existing text run's content (same font, size
and position — no paragraph reflow) plus moving, resizing, replacing and
inserting images as real page content. Later, post-MVP:
OCR and redaction. See [Tools & features](#tools--features) for the full,
per-tool status. Rendering remote web pages to PDF stays out of scope — it
would break the offline-first, zero-network guarantee.

## License

Licensed under either of

- Apache License, Version 2.0 ([LICENSE-APACHE](LICENSE-APACHE))
- MIT license ([LICENSE-MIT](LICENSE-MIT))

at your option.

Unless you explicitly state otherwise, any contribution intentionally
submitted for inclusion in this work by you, as defined in the Apache-2.0
license, shall be dual licensed as above, without any additional terms or
conditions.

pdfium is used as a prebuilt binary from
[bblanchon/pdfium-binaries](https://github.com/bblanchon/pdfium-binaries)
under its own BSD/Apache-derivative license. iOS is the one exception: it uses
the same source revision rebuilt with `ios_deployment_target` pinned, because
the upstream iOS builds inherit the SDK default and would force Vitela's iOS
floor up to 26. See [apps/ios/README.md](apps/ios/README.md).
