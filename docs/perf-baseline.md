# Performance baseline — Linux GTK shell

Phase 0 of the UI improvement plan: measure before changing anything. The
GTK shell carries opt-in timing traces (`apps/linux-gtk/src/app/perf/`); this
page says how to switch them on, how to read them, and holds the baseline
they are meant to produce.

## Enabling the traces

Off by default. Set `VITELA_PERF` to `1` (`true`, `on` and `yes` also work)
in the environment the shell starts from:

```sh
VITELA_PERF=1 scripts/run-linux.sh 2> perf.log
```

The variable is read once, at the first measurement. Off, each trace point
costs one check of a cached flag: no clock is read and nothing is allocated.

## Line format

One line per measurement, on stderr:

```text
perf <name> <millis>ms [key=value ...]
```

- `<name>` — a span name from the table below.
- `<millis>` — elapsed wall-clock milliseconds, three decimals.
- `key=value` — optional fields, space-separated, in a fixed order per span.
  Values are integers, decimals (three places), `true`/`false`, or bare
  identifiers; never quoted, never containing spaces.

```sh
grep '^perf ' perf.log                              # every measurement
grep '^perf render\.page ' perf.log | awk '{print $3}'   # one span's timings
```

Lines from worker threads are written whole, so they never interleave
mid-line, but they are ordered by when each span *ended*.

## Spans

"First page" spans end when the first page bitmap for that document is set
on screen after the event that started them.

| Span | Measures | Fields |
| --- | --- | --- |
| `open.worker` | An open's turn starting → the background open returning. Time an open spends queued behind another is not included. | `pages` |
| `open.pdfium` | pdfium opening the document (open worker). | |
| `open.permissions` | The permissions probe (open worker). | |
| `open.lopdf` | The decrypting lopdf load for the editable model (open worker). | |
| `open.read` | Reading the file's bytes for the save backing (file opens only). | `bytes` |
| `open.model` | Building the editable model from the lopdf document. | `pages` |
| `open.geometry` | The batched page-geometry round-trip. | |
| `open.first_page` | An open's turn starting → first page visible. Not reported for a document opened into a background tab, nor for one that needed a password. | `page` |
| `pages.build` | Laying the page widgets out (`document::page_column`): on open, on a rebuild after save or a layout-changing preview refresh (reusing the widgets on screen position by position), and on a tab switch (putting the parked tab's widgets back, or building them for a tab opened in the background). Only the first 100 navigation buttons are built inside it; the rest are added on idle. | `pages`, `reused`, `built` |
| `session.install` | Installing a session: control updates plus the first viewport pass. | `pages` |
| `preview.save` | The in-memory preview save (refresh worker). | `bytes` |
| `preview.reopen` | pdfium reopening the preview bytes, with page geometry (refresh worker). | |
| `preview.worker` | A preview refresh being started → its worker returning. | `ok` |
| `preview.install` | Main thread: swapping the new handle in, or rebuilding when the layout changed. | `pages`, `in_place` |
| `preview.refresh` | A preview refresh being started → the new handle installed. | `pages`, `in_place` |
| `preview.first_page` | A preview refresh being started → first page re-rendered from the new handle. | `page` |
| `save.worker` | A write (save, sign, protect) being dispatched → its worker returning. | `ok` |
| `save.rebuild` | Main thread: installing the reopened document after the write. | `pages` |
| `save.total` | Write dispatched → reopened document installed. | `pages` |
| `layout.refresh` | One `refresh_layout` that actually refitted: a zoom step, a resize, a scale change. | `pages`, `zoom` (percent) |
| `zoom.first_page` | A refit → first page rendered at the new size. | `page` |
| `zoom.first_tiles` | A refit → first batch of deep-zoom tiles placed (only at zooms that use tiles). | `page` |
| `viewport.update` | One `update_viewport` (every scroll tick). **Only reported at 2 ms or more.** | `renders`, `tile_batches` (jobs dispatched) |
| `tab.switch` | Parking the active tab and putting the other on screen. | `pages` |
| `tab.first_page` | A tab switch → first page visible in the new tab. | `page` |
| `organize.show` | Showing an Organize view (entering the screen, or switching Documents/Pages), including building the cards it builds before returning. | `view` |
| `organize.grid` | Building the Pages grid from scratch (`grid::build::populate_grid`) — the part that blocks: the first `built` cards. The rest are built on idle (`organize.cards`). Not reported when the grid's cards are kept, which is every visit and every edit after the first for a document. | `pages`, `built` |
| `organize.cards` | A Pages grid build starting → its last card built, on idle or by an edit that needed the whole grid first. Only reported when cards were left for idle. | `pages` |
| `organize.thumbnails` | Showing an Organize view → the last thumbnail it dispatched landing. On the Pages view only the cards near the viewport are dispatched; a first visit dispatches the first `4 × CARDS_PER_ROW` (20) before the grid is laid out, and the pass after the layout (and any after a scroll) is not counted. Not reported when every card came from the cache. | `count` |
| `search.first_match` | A search being dispatched → the first chunk with matches applied to the window. Not reported for a search that finds nothing or is stopped first. | `page` (of the first match), `query_chars` |
| `search.results` | A search being dispatched → its last chunk applied to the window. Not reported for a search that was replaced or stopped. | `matches`, `query_chars` |
| `search.cancel` | A running search being dropped (a new query, Find closed, the document replaced) → its loop seeing that, when the chunk it was waiting for comes back. | `page` (first page of that chunk) |
| `render.page` | One page render as the shell sees it: dispatched → bitmap back on the main thread, queueing included. | `page`, `dpi`, `visible`, `ok` |
| `render.tiles` | One deep-zoom tile batch, likewise. | `page`, `dpi`, `tiles`, `ok` |

Notes for reading them:

- A refit also happens right after an open and after a tab switch, so those
  report `layout.refresh` and `zoom.first_page` alongside their own spans.
- A preview refresh requested while another is running is replayed when that
  one ends; its clock starts at the replay.
- `open.*` sub-steps are reported by everything that opens a document
  through the shell's open path (recovery restore, the reopen after a save),
  not only by a user's open.
- `render.page` with `ok=false` is usually a cancelled render (scrolled
  away, refitted), not a failure.

## Reference PDF

A text-heavy document — a heading and 44 lines of text on every page — so
search and content editing have work to do. It is generated, not committed;
the default output directory (`tests/fixtures/large/`) is git-ignored. The
same page count always yields the same bytes.

```sh
cargo run --release -p gen-fixtures --example perf_reference                 # 1600 pages
cargo run --release -p gen-fixtures --example perf_reference -- 400          # another page count
cargo run --release -p gen-fixtures --example perf_reference -- 400 out.pdf  # another destination
```

Default output: `tests/fixtures/large/perf_reference_<pages>pg.pdf`. Every
heading reads `Reference page N of M` (one match per query); body words such
as `vellum` match on nearly every page.

The image-heavy sibling for raster throughput is the existing
`tests/fixtures/large/perf_200pg.pdf` (see `tests/fixtures/README.md`).

## Baseline

Recorded 2026-11-27. Numbers are `median (min–max, n)` in milliseconds.

- Machine: WSL2 (Ubuntu) on Windows 11, 8 logical cores, WSLg Xwayland
  (`GDK_BACKEND=x11`), **no GPU — llvmpipe software rendering**. Treat the
  absolute numbers as pessimistic; compare runs on the same box only.
- Build: `cargo build --release -p linux-gtk`.
- Commit: `0861120` + uncommitted instrumentation
  (`feat/linux-perf-instrumentation`).
- Display scale / window size: default window, 1000x720, fit zoom 74 %.
- Input: driven with xdotool (XTest). File cache warm; "cold" below means a
  fresh process, not a cold disk.
- Reference: `perf_reference_1600pg.pdf` (1600 pages, 1 848 064 bytes).
  Contrast: `tests/fixtures/large/edit_reopen_10pg.pdf` (10 pages).

| Scenario | Span | 1600 pages | Notes |
| --- | --- | --- | --- |
| Open (fresh process, n=5) | `open.first_page` | 2512 (1941–2808) | 10 pages: 397 (367–417) |
| | `open.worker` | 1330 (1278–1651) | 10 pages: 187 (168–198) |
| | `open.pdfium` | 25.0 (23.9–28.9) | 10 pages: 19.1 |
| | `open.permissions` | 17.3 (14.0–89.0) | 10 pages: 3.4 |
| | `open.lopdf` | 13.4 (12.6–18.5) | 10 pages: 3.5 |
| | `open.read` | 7.5 (7.1–29.9) | 10 pages: 2.1 |
| | `open.model` | 1.3 (1.0–2.9) | 10 pages: 0.0 |
| | `open.geometry` | 1263 (1212–1478) | 10 pages: 12.9. **189 (186–242, n=3) for the same 1600 pages after the app re-saved them** — see findings |
| | `pages.build` | 781 (545–816) | 10 pages: 3.4 |
| | `session.install` | 5.6 (4.8–8.0) | 10 pages: 2.3 |
| | first `render.page` | 355 (55–360) | 10 pages: 181. Page 0 is rendered twice on open (24 dpi, then 52 dpi) |
| Rotate all pages in Organize (n=5) | `preview.refresh` | 1459 (1061–1487) | `in_place=false` |
| | `preview.first_page` | 1550 (1094–1582) | |
| | `preview.save` | 10.1 (6.9–24.7) | |
| | `preview.reopen` | 175 (161–183) | |
| | `preview.worker` | 484 (195–561) | two clusters: ~200 and ~480–560 |
| | `preview.install` | 898 (866–978) | of which `pages.build` 806 (767–857) |
| Save via chooser (n=4) | `save.total` | 1157 (1090–1263) | |
| | `save.worker` | 280 (255–286) | reopen inside it: `open.geometry` 179 |
| | `save.rebuild` | 874 (836–983) | of which `pages.build` 793 (759–867) |
| Zoom one step, Ctrl+wheel 50–600 % (n=48) | `layout.refresh` | 4.2 (3.3–6.8) | flat across zoom levels |
| | `zoom.first_page` | 30.8 (5.0–105.8) | worst at 400 % |
| | `zoom.first_tiles` | 38.8 (33.3–47.4, n=3) | fired only at 600 % |
| | `render.tiles` | 24.1 (17.5–32.1, n=6) | |
| Wheel scroll, 7 bursts of 150 ticks (~17 pages each) | `viewport.update` ≥ 2 ms | 12–21 per burst, worst 3.6 | median 2.6 (n=114) |
| | `render.page` | 11.0 (1.3–43.2, n=117) | all `visible=false` (rendered ahead), none cancelled |
| Switch tab to the 1600-page doc (n=5) | `tab.switch` | 854 (819–884) | of which `pages.build` 798 (785–849) |
| | `tab.first_page` | 944 (928–976) | |
| Switch tab to the 10-page doc (n=5) | `tab.switch` | 47.0 (34.4–57.6) | `pages.build` 5.9 |
| | `tab.first_page` | 64.6 (51.9–77.2) | |
| Enter Organize (Documents view, n=5) | `organize.show` | 38.7 (12.8–53.8) | |
| | `organize.thumbnails` | 155 (74–218) | `count=1` |
| Organize → Pages, first time (n=3) | `organize.grid` | 2364 (2316–2535) | |
| | `organize.show` | 2365 (2317–2536) | |
| | `organize.thumbnails` | 4589 (4573–4681) | `count=1600` |
| Organize → Pages again (n=3) | `organize.show` | 19.3 (18.7–19.8) | cards reused; back to Documents: 3.7 |
| Search `Reference` (1600 matches, n=3) | `search.worker` | 1727 (1717–1757) | |
| | `search.results` | 1729 (1721–1761) | |
| Search a body word (~22 000 matches, n=11) | `search.worker` | 1554 (1488–1797) | `vellum`, `meadow`, `harbor`, `quartz`, `ledger` |
| | `search.results` | 1558 (1490–1801) | |

### Findings

- `pages.build` costs ~0.5 ms per page (~800 ms at 1600 pages) and is paid
  on every open, tab switch, preview rebuild and save.
- The three parses on open (`open.pdfium` + `open.permissions` +
  `open.lopdf` + `open.read`) total ~63 ms; `open.geometry` and
  `pages.build` are what the first paint waits for.
- `open.geometry` depends on the file, not only the page count: 1263 ms on
  the generated reference, 189 ms on the app's own re-save of it
  (`open.first_page` 1514 ms, n=3). Part of the reference open cost is the
  fixture's structure.
- `layout.refresh` covers only the synchronous refit call. GTK's deferred
  allocation of 1600 page widgets is not inside any span.
- `open.worker` on the 10-page file is ~145 ms longer than its sub-steps
  add up to; on the 1600-page file the two agree.

### Not measured

- **Retype one text run** (`preview.*` with `in_place=true`): not
  attempted; the preview numbers above come from a whole-document rotate,
  which takes the rebuild path.
- **Scrolling the whole document**: wheel bursts covered about 50 pages;
  PageDown/End sent to the window did not scroll the canvas.
- **Rendering while a search runs**: Ctrl+wheel did not zoom while the Find
  entry had focus, and one page jump issued during a search completed no
  render until the search returned. Consistent with search blocking
  rendering, but a single probe.
- **Cold disk cache** and **a real GPU**.

## Phase 2: page widgets kept and reused

Recorded 2026-11-29, same machine and settings as the baseline, release
build, driven through the window's D-Bus actions (`gdbus call ...
org.gtk.Actions.Activate next-tab` / `save`) instead of xdotool. Before is
`main` at `82bf2dd` measured in the same session with the same driver; the
1600-page fixture opens much faster on this box today than in the baseline
above (`open.geometry` ~170 ms, not ~1260 ms), so compare the two columns
here, not with the table above.

What changed: a session's page widgets live in a `PageColumn` of their own
(`document/page_column.rs`). A tab switch takes the column off the window
and puts the other tab's back (a parked tab keeps its widgets but drops
their bitmaps and tiles); a save's reopen, a reload and a
layout-changing preview refresh lay the new document out over the widgets
already on screen; and only the first 100 navigation buttons are built
before the first paint — in one instrumented release run at 1600 pages
they took ~375 ms of a ~440 ms `pages.build` (458 ms median uninstrumented,
table below).

| Span (1600 pages) | Before | After |
| --- | --- | --- |
| `pages.build` on open | 458 (452–466, n=6) | 69 (63–79, n=6), `built=1600` |
| `open.first_page` | 994 (706–1014, n=6) | 562 (270–666, n=6) |
| `tab.switch` | 449 (445–452, n=5) | 12.2 (11.6–12.6, n=5), `pages.build` 8.7 with `reused=1600` |
| `tab.first_page` | 530 (526–535, n=5) | 59 (58.5–60.5, n=5) |
| `tab.switch` to the 10-page doc | 32 (29–33, n=5) | 11.3 (10.8–14.2, n=5; the 14.2 is the tab's first showing, which builds) |
| `save.rebuild` | 471 (462–517, n=5) | 4.2 (3.9–4.3, n=5), `pages.build` 1.45 with `reused=1600` |
| `save.total` | 630 (615–666, n=5) | 167 (156–182, n=5) |

The tab rows were measured after parked tabs started dropping their page
bitmaps and tiles (`page_column::release_pixels`); the other After rows
come from the run just before that change, which does not touch them.

Not measured: `preview.install` with `in_place=false` (a page op that
changes the layout). No window action rotates or deletes pages, and the
Organize screen could not be driven by pointer this session. That path goes
through the same `show_document` → `lay_out_pages` as the save reopen.

## Phase 2: the Organize Pages view

Recorded 2026-11-30, same machine and settings, release build, 1600-page
reference, window 1000x720 (the Pages grid is 968 px wide). Before is
`937a87b`; after is the working tree on top of it. Both were driven by the
same temporary window actions (`organize::show`, the Pages/Documents
toggles, a card's own Rotate button via `emit_clicked`, and the drop
handler's `move_page` + card reorder, activated over D-Bus with `gdbus ...
org.gtk.Actions.Activate`), not committed. n=3 fresh processes each.

### Where the time went

Measured inside `populate_grid` with temporary timers, release build:

- Building the cards was 1152 ms of the 1205 ms `organize.grid`; appending
  them to the `FlowBox` 46 ms; dispatching 1600 thumbnail futures 8 ms.
- Inside a card, `set_tooltip_text` on the three footer buttons was 915 ms:
  on a visible widget it re-runs the tooltip query at the pointer, a
  synchronous X server round trip (~0.19 ms) each. Set while the button is
  hidden it costs nothing (whole build: 143 ms). The GTK tests never showed
  it — under them the build was 125 ms in total.
- Every page op in Organize rebuilt the whole grid and re-rendered every
  thumbnail: a preview refresh reinstalls the session through the same
  path as an open, which called `organize::document_changed` — cache
  emptied, grid rebuilt (~1200 ms inside `preview.install`), 1600 renders
  queued. The GTK tests never ran that path (their sessions have no
  `save_backing`).
- Thumbnails were rendered at 3x the card's logical size, and because the
  `FlowBox` is homogeneous and flows at its children's *natural* width — a
  `Picture`'s natural width is its texture's — the 3x textures also set
  the layout: 2 columns of 448 px cards at this window.

### What changed

- Footer tooltips are set while the button is hidden
  (`grid/card.rs::footer_button`).
- The first 60 cards are built before the view shows; the rest in batches
  of 100 on idle (`grid/build.rs`). Picking a card up to drag it finishes
  the build first (the card's drag source `prepare`), so a drop is always
  resolved against the whole grid; a delete does the same, and
  `handle_drop`'s own call is only a fallback.
- Only cards near the viewport are rendered — the rows on screen, then a
  screen below, then a screen above — on every scroll and relayout, at the
  width the picture is drawn at times the scale factor
  (`grid/viewport.rs`); before the first layout, the first
  `4 × CARDS_PER_ROW` (20) at the
  card's logical width. A card remembers the width it was asked for, so a
  pass never asks twice.
- A preview refresh reinstalls the same document under
  `organize::SameDocument`, so the grid keeps its cards and its cache; it
  says whether pages may have been repainted (`write::PreviewChange`) and
  only a content edit (or a form field) empties the pictures. An edit that
  changed the page list behind the grid (undo, redo, import) reorders, adds
  and removes cards by `PageId` instead of rebuilding (`build::reconcile`).

| Span (1600 pages) | Before | After |
| --- | --- | --- |
| Organize → Pages, first time: `organize.grid` | 1206 (1197–1209) | 4.5 (4.3–4.6), `built=60` |
| `organize.show` | 1206 (1198–1209) | 4.6 (4.5–4.7) |
| `organize.thumbnails` | 3009 (2994–3018), `count=1600` | 28.2 (27.8–28.4), `count=20` |
| `organize.cards` (on idle, not blocking) | — | 664 (641–736) |
| Organize → Pages again: `organize.show` | 11.2 (11.1–11.3) | 11.2 (11.0–11.8) |
| Rotate one page in Pages: `preview.install` | 1235 (1230–1251), of which `organize.grid` ~1180 | 32.0 (31.3–32.1) |
| `preview.refresh` | 1391 (1373–1395) | 181 (174–185) |
| `preview.first_page` | 1556 (1535–1559) | 250 (240–251) |
| Move one page (0 → 7): `preview.install` | 1236 (1231–1267) | 33.8 (32.7–34.3) |
| `preview.refresh` | 1395 (1385–1421) | 190 (187–192) |
| `preview.first_page` | 1556 (1548–1589) | 255 (253–257) |

After, the rotate re-rendered one thumbnail and the move none (counted with
a temporary trace in the render pass); before, both re-rendered all 1600,
which no span reports. A jump to the middle of the grid rendered 24.

`organize.thumbnails` after counts the first pass only: the first
`4 × CARDS_PER_ROW` (20) cards
at the card's logical 140 px, before any layout. Their textures widen the
cards' natural width enough to reflow the grid from 5 to 4 columns (202 px
pictures), and the pass after the layout renders the 16 cards near the
viewport at that width (seen with a temporary trace in an earlier build of
this change; waiting a frame for the layout before the first pass did not
avoid it, because the reflow comes from the first textures themselves).
The grid is stable from there.

**Visible change:** the Pages grid at this window size now shows 4 columns
of ~200 px cards instead of 2 of ~450 px. The column count was never set
by the card size constants (`CARD_WIDTH_PX`, `CARDS_PER_ROW`): it fell out
of the texture size. Not checked on a HiDPI display, where the textures are
twice as wide again.

## Phase 2: scrolling the Organize Pages view

Recorded 2026-12-01, release build, under Xvfb (1280x800x24, no GPU; GTK
on X11 with software rendering), window 1000x720 (4 columns), 1600-page
reference. Driven with xdotool: Organize from the command palette, the
Pages toggle, then 2000 wheel clicks (button 5) 16 ms apart, top of the
grid to the bottom in ~33 s. Before is `286b448` with the spans below added;
after is the working tree. n=2 runs each (a third "before" run was
discarded: a compile ran beside it).

New spans, all `VITELA_PERF` only:

| Span | Measures | Fields |
| --- | --- | --- |
| `organize.frame` | One frame of the window while the Pages view is on show: the interval since the previous frame. Read off the frame clock (`perf/frames.rs`). | `layout`, `paint` (snapshot + render), `busy` (whole frame), ms |
| `organize.pass` | One render pass (`grid/viewport.rs`). | `cards`, `at` (ms since the first trace), `asked`, `taken_back`, `forgotten`, `painted` (cards holding a texture) |
| `organize.land` | Putting one thumbnail on its card (cache insert + `set_pixbuf`). | `page`, `at`, `wait` (asked → landed, ms) |
| `organize.batch` | One idle batch of the background card build. | `built`, `cards` |

| Measure (1600 pages, whole scroll) | Before | After |
| --- | --- | --- |
| Frame interval, median / p90 / p99 | 16.7 / 17.5–17.7 / 33.7–33.9 | 16.7 / 17.5 / 27.8–31.0 |
| `layout`, median / p99 | 0.54 / 5.8–7.0 | 0.61 / 4.9–5.4 |
| `paint` median, first → last quarter of the scroll | 3.7–3.8 → 3.9–4.3 | 3.8–4.0 → 3.9–4.1 |
| `organize.pass` median | 0.12 | 0.10–0.11 |
| `organize.land` `wait`, median / p99 | 2.9–3.3 / 20.8–22.9 | 1.9–2.1 / 15.0–21.1 |
| Cards holding a texture at the bottom | 1600 | 32 |
| RSS at the start → end of the scroll | ~500 MB → ~1146 MB, linear | ~498 MB → ~606 MB, flat after ~10 s |

On the 200-page image fixture (`perf_200pg.pdf`), 300 clicks 4 ms apart,
3 queued renders were taken back; on this machine pdfium keeps up with the
scroll, so the queue rarely holds stale work.

What the numbers say:

- **Textures never left the pictures**: confirmed. Every card scrolled past
  kept its texture (~400 KB per page). Cards more than three screens from
  the viewport now go back to the placeholder (`grid/renders.rs`,
  `viewport/rows.rs::kept`); the thumbnail cache refills them on the way back.
- **A landing re-lays the whole grid**: only while textures change the cells'
  natural size. The first landings reflow the grid (layout 22–38 ms for
  ~10 frames after the Pages view opens); after that a landing costs ~0.6 ms
  of layout with 1600 children.
- **The idle card build competes with scrolling**: for the ~0.7 s it runs.
  Each batch of 100 is 6–15 ms (growing with the grid) plus a ~7 ms relayout,
  so frames are 44–62 ms apart while it runs. Not changed.
- **Snapshot walks every child**: not measurable here — `paint` grows ~5 %
  from the first quarter of the scroll to the last.
- **The pass clones the card list**: 0.1 ms per pass. Not a cost.
- Frame time on this machine does not grow with scroll distance, before or
  after; the growth was memory. Not measured: a real GPU (WSLg or native),
  where 1600 live textures also cost GPU memory, and a document whose pages
  render slowly enough for the take-back and requeue to matter.

Also changed, from reading the code: a thumbnail is one actor job (its DPI
from the page width the session already has) handed back through
`PdfiumRenderer::render_page_then` instead of a pool thread blocked on
`page_size` and then `render_page`; queued renders of cards the pass no
longer wants are taken back (`CancellationHandle::try_cancel`); and a render
an earlier pass queued behind this pass's nearest cards is sent again in its
place (`viewport/order.rs`).

## Phase 2: search in chunks

Recorded 2026-12-01, same machine and settings, release build, 1600-page
reference, 1280x800 Xvfb screen. Before is `8512227`; after is the working
tree on top of it. Both were driven in one fresh process each by the same
temporary window actions (`perf-search <query>` setting the Find entry and
running the search, `perf-goto <page>` scrolling a page to the top,
`perf-stop` closing Find's search), activated over D-Bus with `gdbus ...
org.gtk.Actions.Activate`, not committed. `search.worker` is gone: a search
is no longer one worker job.

### Where the time went

One search was one pdfium actor job looping over every page. The actor
runs one job at a time, so every render dispatched meanwhile — a page
scrolled to included — waited for the whole search; that is what the
baseline's "Not measured" probe saw. Measured inside that loop with
temporary timers (release, `vellum`, n=1): loading the 1600 pages 195 ms,
pdfium's text page (`FPDFText_LoadPage`) 608 ms, building text runs —
font name, size and bounds for each of 4.58 M characters — 609 ms,
matching 25 ms. Reading only each character's code point costs 42 ms.

### What changed

- Core (`pdf-render`): `PdfiumRenderer::search_pages(doc, query, pages,
  priority)`, one actor job for a page range (clamped to the document). It
  matches on the characters' code points and reads bounds only for matched
  characters (`text::find_page_matches`), with the same matcher and the
  same results as `search` (pinned by a page-for-page comparison test).
  `search` itself is unchanged.
- Shell (`search/job.rs`): a search is 16-page chunks at
  `Priority::Thumbnail`, all queued when the search starts, waited for in
  order by a thread of the search's own (see below). Matches land and are
  highlighted as each chunk ends; the first one scrolls into view; Next and
  F3 step through what has landed. A new query, closing Find, or anything
  that drops the search state (document replaced, tab parked) cancels the
  queued chunks; a stopped search's matches stay, and the same query again
  searches anew.

| Scenario (1600 pages, n=3 each) | Before | After |
| --- | --- | --- |
| `Reference` (1600 matches): first match on screen | 1298 (1286–1314) | 10.2 (10.0–16.4) `search.first_match` |
| all matches, `search.results` | 1298 (1286–1314) | 776 (765–809) |
| `vellum` (21 978 matches): first match on screen | 1274 (1260–1275) | 9.7 (9.4–9.9) |
| all matches, `search.results` | 1274 (1260–1275) | 795 (774–832) |
| A page scrolled to 300 ms into a search: its `render.page` | 1003 (1002–1046) | 7.7 (2.4–16.1) |
| A new query 300 ms into another: its first match | 2265 (2253–2279) | 15.3 (14.9–20.4) |
| its `search.results` | 2265 (2253–2279) | 812 (811–831) |
| the replaced search stopping, `search.cancel` | — (ran to the end) | 9.9 (4.0–14.4) |
| Find closed 300 ms into a search, `search.cancel` | — (ran to the end, 1283 (1278–1296)) | 3.8 (3.4–12.7) |

Before, the first match and all matches are the same instant. The pages
scrolled to were 400, 800 and 1200 (`visible=true`), during `harbor`,
`quartz` and `ledger`; the replacing queries were `Reference`, `of 1600`
and `Reference page`, each after a body word.

Why the chunks are not waited for on GIO's blocking pool: the first
version awaited each chunk with `gio::spawn_blocking`. Alone it measured
like the table, but in the full `linux-gtk` suite three of the new cases
stalled at ~100 of 300 pages for 20 s: earlier cases leave waiters holding
the shared pool, which then grows a thread only every few seconds. With 64
waiters parked on the pool, one search in a window took 13.8 s that way;
so every chunk answer is now received on a waiter thread of the search's
own, never on the pool
(`search::job::tests::gtk_ui_chunk_answers_are_received_on_the_searchs_own_thread`
checks that each answer arrives on the `search-waiter` thread).
Queuing every chunk at once also keeps the actor from idling while the
main loop applies the last answer; the cost is that other `Thumbnail` work
queued during a search (Organize thumbnails, Home previews) waits for it.

Measured on `8512227`; the change was then carried onto `697bc66`
(Organize scrolling, #697) and the gate rerun there, but the table was not
re-measured on that base.

Not measured: a search and the Organize thumbnails at the same time. Since
#697 the thumbnails are actor jobs at `Priority::Thumbnail` too, and the
tier is first come, first served: a thumbnail batch queued during a search
waits for the chunks queued before it (at most the rest of the search,
~0.8 s at 1600 pages), and a search started behind a batch waits for that
batch. Neither starves the other for longer than one full search or one
batch, but the delay was not measured.

## Phase 2: Ctrl+wheel zoom bursts

Recorded 2026-12-02, release build, under Xvfb (1280x800, llvmpipe),
driven by xdotool Ctrl+wheel: 10 steps in and 10 steps out, deep into the
document (300 wheel clicks into the 1600-page reference, about page 396;
30 clicks into a 10-page file), with 1 ms and 25 ms between clicks. n=3 processes per row, so
6 bursts; counts are totals over them.

A debounce was considered and dropped. One refit (`layout.refresh`) is
1–2 ms on 1600 pages, and GTK reallocates the page widgets once per frame
however many steps arrive, so a fast burst already collapses into one
frame. The frame layout phase is ~6.7 ms at 1600 pages against ~1.8 ms at
10; that cost is per frame and a debounce would not touch it.

What was wrong was the order. `refresh_layout` ran `update_viewport` with
the new page heights but the old scroll value; the pointer anchor restores
the scroll only on the next frame-clock layout. That first pass queued
renders for pages far above the pointer and cleared bitmaps outside
±`CACHE_PAGES`, including the page under the pointer, which then painted
blank for one or two frames. A wheel step now defers the viewport pass
(`ViewerState.viewport_deferred`) and exactly one pass is released: after
the anchor restores the scroll, when it is discarded, on unmap, or at once
when the step leaves no anchor (Ctrl released, step refused)
(`wheel_zoom/anchor.rs`, `wheel_zoom.rs`). Toolbar and keyboard zoom have no anchor and are
unchanged.

| Case | Renders started | Wrong-page | Thrown away | Cancelled | Bursts with a visible page blanked |
| --- | --- | --- | --- | --- | --- |
| 1600 pages, 25 ms, before | 196 | 94 | 122 | 31 | 6/6 |
| 1600 pages, 25 ms, after | 82 | 0 | 61 | 3 | 0/6 |
| 1600 pages, 1 ms, before | 87 | 72 | 27 | 45 | 6/6 |
| 1600 pages, 1 ms, after | 20 | 0 | 7 | 0 | 0/6 |
| 10 pages, 25 ms, before | 145 | 36 | 53 | 32 | 0/6 |
| 10 pages, 25 ms, after | 86 | 0 | 33 | 7 | 0/6 |

- First wheel to the final page painted is unchanged at the 25 ms cadence
  (258 → 259 ms on 1600 pages); it is mostly the wheel cadence itself. The
  1 ms rows vary with how many frames xdotool's clicks span and are not
  comparable run to run.
- Frame gaps are unchanged within noise (1600 pages, 25 ms: 29 of 55 over
  17.5 ms before, 26 of 57 after).
- The renders still thrown away are the right pages at an in-between zoom,
  replaced by the next step. Only a render debounce would remove them.
- Not measured: toolbar zoom, a real GPU, HiDPI.
