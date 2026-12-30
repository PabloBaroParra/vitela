// Any colour for annotations, with the recent ones: the browser's own picker
// beside the palette, for what is drawn next and for the selected annotation
// (markup is made yellow, and recoloured). Measured on the screen's pixels,
// then in the saved file and, reopened, where pdfium paints it. The recent
// colours: their order, limit and repeats, over a reload and in another window,
// and with storage refused. `fill` sets the picker's value and sends the
// `input` and `change` it would; Chromium's own is also opened and driven
// from the keyboard, which goes to it while it is open.

import { expect, test, type Locator, type Page } from '@playwright/test';
import { saveAsDownload } from './organize';
import { subtypeDictionaries } from './pdfObjects';
import { buildPdf, lineBaseline, type PageSpec } from './pdf';
import { activeWorkspace, expectPagePainted, loadApp, markupButton, openBytes, pageSlot } from './support';

const PAGE: PageSpec = { widthPt: 612, heightPt: 792, lines: ['some words to mark', 'other words to mark', 'more words to mark'] };
/** CSS px per point at 100%. */
const SCALE = 96 / 72;
const KEY = 'vitela.recentColours.v1';

const marks = (page: Page, kind: string) => pageSlot(page, 1).locator(`.annotation-layer [data-kind="${kind}"]`);
const button = (page: Page, name: string) => activeWorkspace(page).getByRole('button', { name, exact: true });
const drawBar = (page: Page) => activeWorkspace(page).getByRole('toolbar', { name: 'Draw' });
const annotationBar = (page: Page) => activeWorkspace(page).getByRole('toolbar', { name: 'Annotation', exact: true });
const picker = (bar: Locator) => bar.getByLabel(/^Other colour/);
const recent = (bar: Locator) => bar.getByRole('group', { name: 'Recent colours' }).getByRole('button');

type Point = readonly [number, number];

/** Viewport coordinates of a point of page 1, in points as drawn. */
async function onPage(page: Page, [x, y]: Point) {
  const slot = (await pageSlot(page, 1).boundingBox())!;
  return { x: slot.x + x * SCALE, y: slot.y + y * SCALE };
}

async function drag(page: Page, from: Point, to: Point) {
  const [start, end] = [await onPage(page, from), await onPage(page, to)];
  await page.mouse.move(start.x, start.y);
  await page.mouse.down();
  await page.mouse.move((start.x + end.x) / 2, (start.y + end.y) / 2, { steps: 4 });
  await page.mouse.move(end.x, end.y, { steps: 4 });
  await page.mouse.up();
}

/** Picks `hex` for what is drawn next, and waits for the toolbar to show it as the colour in use. */
async function pickNext(page: Page, hex: string) {
  await picker(drawBar(page)).fill(hex);
  await expect(recent(drawBar(page)).first()).toHaveAccessibleName(hex.toUpperCase());
  await expect(recent(drawBar(page)).first()).toHaveAttribute('aria-pressed', 'true');
}

const rgb = (hex: string) => [1, 3, 5].map((at) => parseInt(hex.slice(at, at + 2), 16));

const rgbHex = (channels: string) => channels.split(' ').map((channel) => Number(channel).toString(16).padStart(2, '0')).join('');

/** How many pixels of the box between two points of page 1, as the screen shows it, are within 2 of `hex` in each channel. */
async function pixels(page: Page, [x0, y0]: Point, [x1, y1]: Point, hex: string): Promise<number> {
  const [from, to] = [await onPage(page, [x0, y0]), await onPage(page, [x1, y1])];
  const shot = await page.screenshot({ clip: { x: from.x, y: from.y, width: to.x - from.x, height: to.y - from.y } });
  return page.evaluate(
    async ({ bytes, want }) => {
      const image = await createImageBitmap(new Blob([new Uint8Array(bytes)], { type: 'image/png' }));
      const context = new OffscreenCanvas(image.width, image.height).getContext('2d')!;
      context.drawImage(image, 0, 0);
      const { data } = context.getImageData(0, 0, image.width, image.height);
      let count = 0;
      for (let i = 0; i < data.length; i += 4) if (want.every((channel, at) => Math.abs(data[i + at]! - channel) <= 2)) count++;
      return count;
    },
    { bytes: [...shot], want: rgb(hex) },
  );
}

/** The colour of the only annotation of `subtype` the saved file holds, as `#rrggbb`. */
function savedColour(bytes: Buffer, subtype: string): string {
  const all = subtypeDictionaries(bytes, subtype);
  expect(all).toHaveLength(1);
  const channels = /\/C\s*\[([^\]]*)\]/.exec(all[0]!)![1]!.trim().split(/\s+/).map(Number);
  return `#${channels.map((channel) => Math.round(channel * 255).toString(16).padStart(2, '0')).join('')}`;
}

test('ink, a shape and each markup take any colour, and keep it in the file', async ({ page }) => {
  await loadApp(page);
  await openBytes(page, 'colours.pdf', buildPdf([PAGE]));

  await pickNext(page, '#12ab34');
  await button(page, 'Ink').click();
  await expect(pageSlot(page, 1).locator('.drawing-layer')).toBeVisible();
  await drawBar(page).getByLabel('Stroke width').selectOption('6 pt');
  await drag(page, [100, 200], [300, 200]);
  await expect(marks(page, 'ink')).toHaveAttribute('stroke', 'rgb(18 171 52)');
  await expect.poll(() => pixels(page, [120, 190], [280, 210], '#12ab34')).toBeGreaterThan(500);

  await pickNext(page, '#c04080');
  await button(page, 'Shape').click();
  await expect(button(page, 'Shape')).toHaveAttribute('aria-pressed', 'true');
  await drawBar(page).getByLabel('Stroke width').selectOption('6 pt');
  await drag(page, [100, 300], [300, 360]);
  await expect(marks(page, 'shape')).toHaveAttribute('stroke', 'rgb(192 64 128)');
  await expect.poll(() => pixels(page, [90, 290], [310, 370], '#c04080')).toBeGreaterThan(500);

  // The markup is made in its own colour, and takes another once selected.
  await button(page, 'Select').click();
  await expect(pageSlot(page, 1).locator('.drawing-layer')).toHaveCount(0);
  for (const [index, [kind, name, hex]] of ([
    ['underline', 'Underline', '#7030a0'],
    ['strikeout', 'Strikeout', '#008080'],
    ['highlight', 'Highlight', '#ff8800'],
  ] as const).entries()) {
    const line = PAGE.heightPt - lineBaseline(PAGE, index) - 6;
    await drag(page, [70, line], [230, line]);
    await expect(pageSlot(page, 1).locator('.text-selection')).toHaveCount(1);
    await markupButton(page, name).click();
    await expect(marks(page, kind)).toHaveCount(1);
    const middle = await onPage(page, [150, line]);
    await page.mouse.click(middle.x, middle.y);
    await expect(picker(annotationBar(page))).toHaveValue('#ffdc00');
    await picker(annotationBar(page)).fill(hex);
    await expect(picker(annotationBar(page))).toHaveAccessibleName(`Other colour: ${hex.toUpperCase()}`);
    const empty = await onPage(page, [450, 250]);
    await page.mouse.click(empty.x, empty.y);
    await expect(annotationBar(page)).toHaveCount(0);
    // A highlight is seen through; a line is not.
    if (kind !== 'highlight') await expect.poll(() => pixels(page, [70, line - 14], [230, line + 14], hex)).toBeGreaterThan(50);
  }

  const { bytes } = await saveAsDownload(page);
  expect(['Ink', 'Square', 'Underline', 'StrikeOut', 'Highlight'].map((subtype) => savedColour(bytes, subtype))).toEqual([
    '#12ab34',
    '#c04080',
    '#7030a0',
    '#008080',
    '#ff8800',
  ]);
  await openBytes(page, 'reopened.pdf', bytes);
  await expect(page.locator('.workspace[data-active="true"] .annotation-layer [data-annotation-id]')).toHaveCount(0);
  await expect.poll(() => pixels(page, [120, 190], [280, 210], '#12ab34')).toBeGreaterThan(500);
  await expect.poll(() => pixels(page, [90, 290], [310, 370], '#c04080')).toBeGreaterThan(500);
});

test('a selected shape is recoloured in one step however the picker says it, and closing it changes nothing', async ({ page }) => {
  await loadApp(page);
  await openBytes(page, 'one.pdf', buildPdf([PAGE]));
  await button(page, 'Shape').click();
  await expect(pageSlot(page, 1).locator('.drawing-layer')).toBeVisible();
  await drag(page, [100, 300], [300, 360]);
  await expect(marks(page, 'shape')).toHaveCount(1);
  await button(page, 'Select').click();
  await expect(pageSlot(page, 1).locator('.drawing-layer')).toHaveCount(0);
  const middle = await onPage(page, [200, 330]);
  await page.mouse.click(middle.x, middle.y);
  const colour = picker(annotationBar(page));
  await expect(colour).toHaveAccessibleName('Other colour: #FFDC00');

  /** What a picker sends while a colour is dragged about in it, and, `chosen`, as it is let go. */
  const send = (hexes: readonly string[], chosen: boolean) =>
    colour.evaluate(
      (node, { hexes, chosen }) => {
        const input = node as HTMLInputElement;
        for (const hex of hexes) {
          input.value = hex;
          input.dispatchEvent(new Event('input', { bubbles: true }));
          if (chosen) input.dispatchEvent(new Event('change', { bubbles: true }));
        }
      },
      { hexes, chosen },
    );
  const shape = marks(page, 'shape');
  await send(['#111111', '#222222', '#ffdc00'], false);
  await colour.focus();
  await page.keyboard.press('Shift+Tab');
  await expect(colour).not.toBeFocused();
  await expect(shape).toHaveAttribute('stroke', 'rgb(255 220 0)');

  await send(['#404040', '#808080', '#fffff0'], true);
  await expect(shape).toHaveAttribute('stroke', 'rgb(255 255 240)');
  await expect(recent(annotationBar(page))).toHaveCount(1);
  await expect(recent(annotationBar(page))).toHaveAccessibleName('#FFFFF0');
  // As light as the page, its swatch still has an edge.
  await expect(recent(annotationBar(page))).toHaveCSS('border-top-color', 'rgb(98, 91, 114)');
  // The pointer over a swatch does not hide its colour.
  await recent(annotationBar(page)).hover();
  await expect(recent(annotationBar(page))).toHaveCSS('background-color', 'rgb(255, 255, 240)');

  // One undo takes the whole choice back; the next one, the shape.
  await button(page, 'Undo').click();
  await expect(shape).toHaveAttribute('stroke', 'rgb(255 220 0)');
  await expect(colour).toHaveValue('#ffdc00');
  await button(page, 'Undo').click();
  await expect(shape).toHaveCount(0);
});

test.describe("in Chromium's own picker", () => {
  test.skip(({ browserName }) => browserName !== 'chromium', 'only its picker takes the keys Playwright sends');

  /** Opens `colour` and moves in it with the arrows; answers the colour it shows, not yet chosen. */
  async function move(page: Page, colour: Locator): Promise<string> {
    const before = await colour.inputValue();
    await colour.click();
    // Keys pressed before the picker is up are lost.
    await expect(async () => {
      await page.keyboard.press('ArrowLeft');
      await expect(colour).not.toHaveValue(before, { timeout: 200 });
    }).toPass({ timeout: 5_000 });
    // The last key may still be on its way.
    await page.waitForTimeout(200);
    return colour.inputValue();
  }

  test('the press on the page that closes it takes its colour, and a stroke begun by it has it', async ({ page }) => {
    await loadApp(page);
    await openBytes(page, 'picker.pdf', buildPdf([PAGE]));
    await button(page, 'Shape').click();
    await expect(pageSlot(page, 1).locator('.drawing-layer')).toBeVisible();
    const drawn = rgb(await move(page, picker(drawBar(page)))).join(' ');
    expect(drawn).not.toBe('255 220 0');
    await drag(page, [100, 300], [300, 360]);
    const shape = marks(page, 'shape');
    await expect(shape).toHaveAttribute('stroke', `rgb(${drawn})`);

    await button(page, 'Select').click();
    await expect(pageSlot(page, 1).locator('.drawing-layer')).toHaveCount(0);
    const middle = await onPage(page, [200, 330]);
    await page.mouse.click(middle.x, middle.y);
    await expect(annotationBar(page)).toBeVisible();
    const colour = picker(annotationBar(page));
    // Escape puts back the colour it had.
    await move(page, colour);
    await page.keyboard.press('Escape');
    await expect(colour).toHaveValue(`#${rgbHex(drawn)}`);

    const empty = await onPage(page, [450, 250]);
    const changed = rgb(await move(page, colour)).join(' ');
    expect(changed).not.toBe(drawn);
    await page.mouse.click(empty.x, empty.y);
    await expect(annotationBar(page)).toHaveCount(0);
    await expect(shape).toHaveAttribute('stroke', `rgb(${changed})`);
    // One step each: the colour, then the shape.
    await button(page, 'Undo').click();
    await expect(shape).toHaveAttribute('stroke', `rgb(${drawn})`);
    await button(page, 'Undo').click();
    await expect(shape).toHaveCount(0);
  });
});

test('the recent colours: newest first, once each, six, kept for the next visit and shared by the windows', async ({ page }) => {
  await loadApp(page);
  await openBytes(page, 'recent.pdf', buildPdf([PAGE]));
  await expect(drawBar(page).getByRole('group', { name: 'Recent colours' })).toHaveCount(0);
  const names = () => recent(drawBar(page)).evaluateAll((nodes) => nodes.map((node) => node.getAttribute('aria-label')));
  for (const level of [1, 2, 3, 4, 5, 6, 7]) await pickNext(page, `#0${level}0${level}0${level}`);
  expect(await names()).toEqual(['#070707', '#060606', '#050505', '#040404', '#030303', '#020202']);

  // One of the palette is no recent one; a recent one chosen again goes first.
  await drawBar(page).getByRole('button', { name: 'Blue', exact: true }).click();
  await expect(drawBar(page).getByRole('button', { name: 'Blue', exact: true })).toHaveAttribute('aria-pressed', 'true');
  await drawBar(page).getByRole('button', { name: '#040404', exact: true }).click();
  await expect(recent(drawBar(page)).first()).toHaveAccessibleName('#040404');
  const kept = ['#040404', '#070707', '#060606', '#050505', '#030303', '#020202'];
  expect(await names()).toEqual(kept);

  await page.reload();
  await loadApp(page);
  await openBytes(page, 'again.pdf', buildPdf([PAGE]));
  expect(await names()).toEqual(kept);

  // Another window of the app adds one; this one, open all along, has both.
  const other = await page.context().newPage();
  await loadApp(other);
  await openBytes(other, 'other.pdf', buildPdf([PAGE]));
  await pickNext(other, '#ababab');
  await expect(recent(drawBar(page)).first()).toHaveAccessibleName('#ABABAB');
  await pickNext(page, '#cdcdcd');
  expect(await names()).toEqual(['#CDCDCD', '#ABABAB', ...kept.slice(0, 4)]);
});

for (const [storage, setUp] of [
  [
    'refused',
    () => {
      Object.defineProperty(window, 'localStorage', {
        get: () => {
          throw new DOMException('denied', 'SecurityError');
        },
      });
    },
  ],
  [
    'full, and holding rubbish',
    () => {
      localStorage.setItem('vitela.recentColours.v1', '{"not":["a list"');
      Storage.prototype.setItem = () => {
        throw new DOMException('full', 'QuotaExceededError');
      };
    },
  ],
] as const) {
  test(`with storage ${storage}, the recent colours last the visit`, async ({ page }) => {
    const errors: Error[] = [];
    page.on('pageerror', (error) => errors.push(error));
    await page.addInitScript(setUp);
    await loadApp(page);
    await openBytes(page, 'no-storage.pdf', buildPdf([PAGE]));
    await pickNext(page, '#12ab34');
    await pickNext(page, '#c04080');
    await expect(recent(drawBar(page))).toHaveCount(2);
    expect(errors).toEqual([]);
  });
}

/** Delete is whole inside the toolbar, with nothing over it and no control showing past it. */
async function expectInView(bar: Locator, name: string) {
  await expect(async () => {
    const seen = await bar.getByRole('button', { name, exact: true }).evaluate((node) => {
      const [own, outer] = [node.getBoundingClientRect(), node.closest('[role="toolbar"]')!.getBoundingClientRect()];
      const at = (x: number) => document.elementFromPoint(x, own.top + own.height / 2);
      const past = at(outer.right - 3);
      return { left: own.left - outer.left, right: outer.right - own.right, top: at(own.left + own.width / 2) === node, clear: past === node || !past?.closest('button, select, input') };
    });
    expect(seen.left).toBeGreaterThanOrEqual(-1);
    expect(seen.right).toBeGreaterThanOrEqual(-1);
    expect(seen.top && seen.clear).toBe(true);
  }).toPass({ timeout: 5_000 });
}

/** Tab goes through the toolbar, and what it reaches is never under Delete or out of the toolbar. */
async function expectFocusInView(page: Page, bar: Locator, last: string) {
  await bar.getByRole('button').first().focus();
  for (let left = 25; ; left--) {
    expect(left).toBeGreaterThan(0);
    const focused = await bar.evaluate((node, name) => {
      const control = document.activeElement!;
      const remove = [...node.querySelectorAll('button')].find((button) => button.textContent === name)!;
      const [own, outer, over] = [control, node, remove].map((element) => element.getBoundingClientRect()) as [DOMRect, DOMRect, DOMRect];
      // To the pixel: engines round what they scroll.
      const covered = own.right > over.left + 1 && own.left < over.right - 1 && own.bottom > over.top && own.top < over.bottom;
      return { last: control === remove, inside: node.contains(control), ok: control === remove || (!covered && own.left >= outer.left - 1 && own.right <= outer.right + 1) };
    }, last);
    expect(focused).toMatchObject({ inside: true, ok: true });
    if (focused.last) return;
    await page.keyboard.press('Tab');
  }
}

const WORDS = {
  'en-US': { panel: 'Tools panel', close: 'Close panel', shape: 'Shape', select: 'Select', remove: 'Delete', draw: 'Draw', bar: 'Annotation', other: /^Other colour/, recent: 'Recent colours' },
  'es-ES': { panel: 'Panel de herramientas', close: 'Cerrar el panel', shape: 'Forma', select: 'Seleccionar', remove: 'Eliminar', draw: 'Dibujar', bar: 'Anotación', other: /^Otro color/, recent: 'Colores recientes' },
} as const;

for (const locale of ['en-US', 'es-ES'] as const) {
  const words = WORDS[locale];
  test.describe(`with a finger, in ${locale}`, () => {
    test.use({ locale, viewport: { width: 360, height: 740 }, hasTouch: true });

    test('every colour is in reach on a 360 px screen, drawn next or selected', async ({ page }) => {
      await page.addInitScript(([key, kept]) => localStorage.setItem(key!, kept!), [KEY, JSON.stringify(['#fffff0', '#12ab34', '#c04080', '#7030a0', '#008080', '#ff8800'])]);
      await loadApp(page);
      await page.locator('.file-picker input[type="file"]').first().setInputFiles({ name: 'phone.pdf', mimeType: 'application/pdf', buffer: buildPdf([PAGE]) });
      await expectPagePainted(page, 1);
      const workspace = activeWorkspace(page);
      /** Taps `target` once it is where a finger can press it. */
      const tap = async (target: Locator) => {
        await target.scrollIntoViewIfNeeded();
        await target.tap();
      };
      /** Each of the twelve is 44 px each way and, scrolled to, all on the screen. */
      const inReach = async (bar: Locator) => {
        const controls = [...(await bar.locator('.draw-color').all()), bar.locator('.draw-picker')];
        expect(controls).toHaveLength(12);
        for (const control of controls) {
          await control.scrollIntoViewIfNeeded();
          const box = (await control.boundingBox())!;
          expect(Math.min(box.width, box.height)).toBeGreaterThanOrEqual(43.9);
          expect(box.x).toBeGreaterThanOrEqual(0);
          expect(box.x + box.width).toBeLessThanOrEqual(360);
        }
        expect(await page.evaluate(() => document.documentElement.scrollWidth)).toBeLessThanOrEqual(360);
      };

      await workspace.getByRole('button', { name: words.panel, exact: true }).tap();
      const draw = workspace.getByRole('toolbar', { name: words.draw });
      await expect(draw).toBeVisible();
      await inReach(draw);
      await expect(draw.getByText(words.recent)).toBeVisible();
      const green = draw.getByRole('group', { name: words.recent }).getByRole('button', { name: '#12AB34' });
      await tap(green);
      await expect(green).toHaveAttribute('aria-pressed', 'true');
      await tap(draw.getByRole('button', { name: words.shape, exact: true }));
      await expect(pageSlot(page, 1).locator('.drawing-layer')).toHaveCount(1);
      await workspace.getByRole('button', { name: words.close, exact: true }).tap();
      await expect(draw).toBeHidden();
      const slot = (await pageSlot(page, 1).boundingBox())!;
      const spot = { x: slot.x + slot.width / 2, y: slot.y + slot.height / 3 };
      await page.touchscreen.tap(spot.x, spot.y);
      await expect(marks(page, 'shape')).toHaveAttribute('stroke', 'rgb(18 171 52)');

      await workspace.getByRole('button', { name: words.panel, exact: true }).tap();
      await tap(draw.getByRole('button', { name: words.select, exact: true }));
      await expect(pageSlot(page, 1).locator('.drawing-layer')).toHaveCount(0);
      await workspace.getByRole('button', { name: words.close, exact: true }).tap();
      await expect(draw).toBeHidden();
      await page.locator('.annotation-target').tap();
      const bar = workspace.getByRole('toolbar', { name: words.bar, exact: true });
      await expect(bar).toBeVisible();
      await expectInView(bar, words.remove);
      await inReach(bar);
      await expectFocusInView(page, bar, words.remove);
      const pink = bar.getByRole('group', { name: words.recent }).getByRole('button', { name: '#C04080' });
      await tap(pink);
      await expect(marks(page, 'shape')).toHaveAttribute('stroke', 'rgb(192 64 128)');
      await expect(pink).toHaveAttribute('aria-pressed', 'true');
      await bar.getByLabel(words.other).fill('#304050');
      await expect(marks(page, 'shape')).toHaveAttribute('stroke', 'rgb(48 64 80)');
    });

  });
}

for (const { locale, hasTouch } of [
  { locale: 'en-US', hasTouch: true },
  { locale: 'es-ES', hasTouch: true },
  { locale: 'en-US', hasTouch: false },
  { locale: 'es-ES', hasTouch: false },
] as const) {
  const words = WORDS[locale];
  test.describe(`${hasTouch ? 'with a finger' : 'with a mouse'}, in ${locale}, on wider screens`, () => {
    test.use({ locale, hasTouch });

    for (const kept of [[], ['#fffff0', '#12ab34', '#c04080', '#7030a0', '#008080', '#ff8800']]) {
      test(`with ${kept.length} recent colours the toolbar keeps to its room, Delete in view`, async ({ page }) => {
        await page.setViewportSize({ width: 1280, height: 720 });
        await page.addInitScript(([key, kept]) => localStorage.setItem(key!, kept!), [KEY, JSON.stringify(kept)]);
        await loadApp(page);
        await page.locator('.file-picker input[type="file"]').first().setInputFiles({ name: 'wide.pdf', mimeType: 'application/pdf', buffer: buildPdf([PAGE]) });
        await expectPagePainted(page, 1);
        await button(page, words.shape).click();
        await expect(pageSlot(page, 1).locator('.drawing-layer')).toBeVisible();
        await drag(page, [60, 160], [140, 220]);
        await expect(marks(page, 'shape')).toHaveCount(1);
        await button(page, words.select).click();
        await expect(pageSlot(page, 1).locator('.drawing-layer')).toHaveCount(0);
        await page.locator('.annotation-target').click();
        const bar = activeWorkspace(page).getByRole('toolbar', { name: words.bar, exact: true });
        await expect(bar.getByRole('group', { name: words.recent })).toHaveCount(kept.length > 0 ? 1 : 0);
        // The room kept for it under the last page (ANNOTATION_TOOLBAR_ROOM), on a tablet's screen too.
        expect((await bar.boundingBox())!.height).toBeLessThanOrEqual(112);
        // Retried: the side columns take their places a moment after the window narrows.
        const fits = () => expect.poll(async () => (await bar.boundingBox())!.height).toBeLessThanOrEqual(112);
        for (const width of [1180, 1100, 1024, 900, 861]) {
          await page.setViewportSize({ width, height: 768 });
          await expect.poll(async () => (await bar.boundingBox())!.width).toBeLessThanOrEqual(width - 380);
          await expect(activeWorkspace(page).locator('.tools-panel')).toBeVisible();
          await fits();
          await expectInView(bar, words.remove);
          await expectFocusInView(page, bar, words.remove);
        }
        await page.setViewportSize({ width: 768, height: 1024 });
        await fits();
        await expectInView(bar, words.remove);
        await expectFocusInView(page, bar, words.remove);
      });
    }
  });
}
