// Pasting a picture with Ctrl/⌘+V: a stamp in the middle of what is seen of
// the page, selected, one undo step, in the saved file; in "Edit content" a
// picture of the page. A turned page, text fields, a document that forbids
// it, two tabs, and which of two clipboards wins. The `paste` event is built
// in the page (`pasteFiles`); one test, in Chromium, goes through the real
// system clipboard.

import { expect, test, type Locator, type Page } from '@playwright/test';
import { saveAsDownload } from './organize';
import { annotationRects } from './pdfObjects';
import { buildPdf, lineBaseline, type PageSpec } from './pdf';
import { buildPng } from './png';
import { activeWorkspace, closeOtherTabs, documentTab, expectPagePainted, goToMode, loadApp, openBytes, pageSlot, pasteFiles } from './support';
import { enterMode, ready, SCALE, select, selected, status, undo } from './textLook';

const LETTER: PageSpec = { widthPt: 612, heightPt: 792 };
const CONTENT: PageSpec = { ...LETTER, lines: ['Copy me'], images: [[60, 660, 100, 50]] };
const LINE = [82, 792 - lineBaseline(CONTENT, 0) - 6] as const;
const PHOTO = [110, 792 - 685] as const;
/** A 2:1 red picture: 144 × 72 points on the page. */
const RED = { name: 'image.png', mimeType: 'image/png', buffer: buildPng(200, 100, [220, 30, 30]) };
const IMAGE_SELECTED = 'Image selected on page 1.';
const PASTED = 'Pasted on page 1. Drag it into place.';

const stamps = (page: Page) => activeWorkspace(page).locator('.annotation-layer [data-kind="stamp"]');
const annotationBar = (page: Page) => page.getByRole('toolbar', { name: 'Annotation', exact: true });
const scroller = (page: Page) => activeWorkspace(page).locator('.viewer__scroller');
const history = (page: Page, name: 'Undo' | 'Redo') => page.getByRole('toolbar', { name: 'History', exact: true }).getByRole('button', { name, exact: true });

/** The middle of what is seen of page 1, in points on it. */
async function middleSeen(page: Page) {
  const view = (await scroller(page).boundingBox())!;
  const slot = (await pageSlot(page, 1).boundingBox())!;
  const bottom = Math.min(slot.y + slot.height, view.y + view.height);
  return { x: slot.width / 2 / SCALE, y: ((Math.max(slot.y, view.y) + bottom) / 2 - slot.y) / SCALE };
}

/** The middle and the size of what `mark` draws, in points on page 1. */
async function drawn(page: Page, mark: Locator) {
  const slot = (await pageSlot(page, 1).boundingBox())!;
  const box = (await mark.boundingBox())!;
  return { x: (box.x + box.width / 2 - slot.x) / SCALE, y: (box.y + box.height / 2 - slot.y) / SCALE, width: box.width / SCALE, height: box.height / SCALE };
}

function near(actual: Record<string, number>, expected: Record<string, number>) {
  for (const [side, value] of Object.entries(expected)) expect(Math.abs(actual[side]! - value), side).toBeLessThan(3);
}

/** Waits until the page's own bitmap is red, or not, at (x, y) points. */
async function painted(page: Page, { x, y }: { x: number; y: number }, red: boolean) {
  const read = () =>
    pageSlot(page, 1).locator('canvas.page-canvas').evaluate((node, [x, y]) => {
      const canvas = node as HTMLCanvasElement;
      const scale = canvas.width / 612;
      const [r, g] = canvas.getContext('2d')!.getImageData(Math.round(x! * scale), Math.round(y! * scale), 1, 1).data;
      return r! > 180 && g! < 80;
    }, [x, y]);
  await expect.poll(read, { timeout: 30_000 }).toBe(red);
}

async function open(page: Page, name: string, bytes: Buffer) {
  await openBytes(page, name, bytes);
  await expectPagePainted(page, 1);
  await scroller(page).focus();
}

test('is a stamp in the middle of what is seen, selected, one undo step, and in the saved file', async ({ page }) => {
  await loadApp(page);
  await open(page, 'paste.pdf', buildPdf([LETTER]));
  const middle = await middleSeen(page);
  expect(await pasteFiles(page, RED)).toBe(true);
  await expect(stamps(page).locator('image')).toHaveAttribute('href', /^data:image\/png;base64,/);
  await expect(annotationBar(page)).toBeVisible();
  await expect(page.getByText('Image pasted on page 1.')).toBeAttached();
  await expect(scroller(page)).toBeFocused();
  near(await drawn(page, stamps(page).locator('image')), { ...middle, width: 144, height: 72 });

  await history(page, 'Undo').click();
  await expect(stamps(page)).toHaveCount(0);
  await expect(history(page, 'Undo')).toHaveAttribute('aria-disabled', 'true');
  await history(page, 'Redo').click();
  await expect(stamps(page)).toHaveCount(1);

  const { bytes } = await saveAsDownload(page);
  expect(annotationRects(bytes, 'Stamp')).toHaveLength(1);
  await open(page, 'saved.pdf', bytes);
  await closeOtherTabs(page, 'saved.pdf');
  await painted(page, middle, true);
});

test('in "Edit content" is a picture of the page, selected there, one undo step, and in the saved file', async ({ page }) => {
  await loadApp(page);
  await open(page, 'paste-content.pdf', buildPdf([LETTER]));
  await enterMode(page);
  await scroller(page).focus();
  const middle = await middleSeen(page);
  expect(await pasteFiles(page, RED)).toBe(true);
  await expect(status(page)).toHaveText(IMAGE_SELECTED, { timeout: 30_000 });
  near(await drawn(page, selected(page)), { ...middle, width: 144, height: 72 });
  await painted(page, middle, true);

  await undo(page).click();
  await painted(page, middle, false);
  await expect(undo(page)).toHaveAttribute('aria-disabled', 'true');
  await history(page, 'Redo').click();
  await painted(page, middle, true);

  const { bytes } = await saveAsDownload(page);
  expect(annotationRects(bytes, 'Stamp')).toHaveLength(0);
  await open(page, 'saved.pdf', bytes);
  await closeOtherTabs(page, 'saved.pdf');
  await enterMode(page);
  await select(page, [middle.x, middle.y], IMAGE_SELECTED);
});

test('on a page turned 90° goes to the middle of what is seen, turned with the page as one dropped is', async ({ page }) => {
  await loadApp(page);
  await open(page, 'turned.pdf', buildPdf([{ ...LETTER, rotate: 90 }]));
  const middle = await middleSeen(page);
  await pasteFiles(page, RED);
  await expect(stamps(page)).toHaveAttribute('transform', /rotate\(90\)/);
  near(await drawn(page, stamps(page).locator('image')), { ...middle, width: 72, height: 144 });
});

test('does nothing in a text field, and says why a picture is refused', async ({ page }) => {
  await loadApp(page);
  await open(page, 'refused.pdf', buildPdf([LETTER]));
  await page.getByRole('searchbox').focus();
  expect(await pasteFiles(page, RED)).toBe(false);
  await scroller(page).focus();
  // Text alone is the browser's.
  expect(await pasteFiles(page)).toBe(false);
  await pasteFiles(page, { name: 'image.webp', mimeType: 'image/webp', buffer: Buffer.from('RIFF0000WEBP') });
  await expect(page.getByRole('alert')).toHaveText('Only PNG and JPEG images can be added to a page.');
  // It starts as a PNG does, and is cut short: the core's own words.
  await pasteFiles(page, { ...RED, buffer: RED.buffer.subarray(0, 60) });
  await expect(page.getByRole('alert')).not.toHaveText('Only PNG and JPEG images can be added to a page.');
  await expect(page.getByRole('alert')).toHaveText(/image/i);
  await expect(stamps(page)).toHaveCount(0);
  await expect(history(page, 'Undo')).toHaveAttribute('aria-disabled', 'true');
});

test('adds nothing to a document that forbids annotations', async ({ page }) => {
  await loadApp(page);
  const locked = buildPdf([LETTER], { encrypt: { permissions: -4 & ~(1 << 5), userPassword: 'reader' } });
  await page.getByLabel('Open PDF').setInputFiles({ name: 'locked.pdf', mimeType: 'application/pdf', buffer: locked });
  const dialog = page.getByRole('dialog');
  await dialog.getByLabel('Password').fill('reader');
  // Pasted over a dialog, it is not the page's.
  expect(await pasteFiles(page, RED)).toBe(false);
  await dialog.getByRole('button', { name: 'Open' }).click();
  await expectPagePainted(page, 1);
  await scroller(page).focus();
  await pasteFiles(page, RED);
  await expect(page.getByRole('alert')).toHaveText('This PDF does not allow annotations, so the image was not added.');
  await expect(stamps(page)).toHaveCount(0);
});

for (const editing of [false, true]) {
  test(`is a step from the key on: undone, left for Organize or saved at once (Edit content: ${editing})`, async ({ page }) => {
    await loadApp(page);
    await open(page, 'at-once.pdf', buildPdf([LETTER]));
    if (editing) await enterMode(page);
    await scroller(page).focus();
    const middle = await middleSeen(page);
    /** Pastes, and in the same turn of the page does `then`. */
    const pasteAnd = (then: 'undo' | 'Organize') =>
      page.evaluate(
        ({ bytes, then }) => {
          const clipboardData = new DataTransfer();
          clipboardData.items.add(new File([new Uint8Array(bytes)], 'image.png', { type: 'image/png' }));
          const event = new ClipboardEvent('paste', { bubbles: true, cancelable: true, clipboardData });
          if (event.clipboardData?.files.length !== 1) Object.defineProperty(event, 'clipboardData', { value: clipboardData });
          document.activeElement!.dispatchEvent(event);
          if (then === 'undo') document.activeElement!.dispatchEvent(new KeyboardEvent('keydown', { key: 'z', ctrlKey: true, bubbles: true, cancelable: true }));
          else [...document.querySelectorAll<HTMLElement>('a, button')].find((each) => each.textContent!.trim() === then)!.click();
        },
        { bytes: [...RED.buffer], then },
      );
    await pasteAnd('undo');
    await expect(history(page, 'Redo')).not.toHaveAttribute('aria-disabled', 'true', { timeout: 30_000 });
    await expect(history(page, 'Undo')).toHaveAttribute('aria-disabled', 'true');
    await expect(stamps(page)).toHaveCount(0);

    await expectPagePainted(page, 1);
    if (editing) await ready(page);
    await scroller(page).focus();
    await pasteAnd('Organize');
    await expect(page.locator('.page-card')).toHaveCount(1);
    const { bytes } = await saveAsDownload(page);
    expect(annotationRects(bytes, 'Stamp')).toHaveLength(editing ? 0 : 1);
    await goToMode(page, 'Annotate');
    await open(page, 'saved.pdf', bytes);
    await closeOtherTabs(page, 'saved.pdf');
    await painted(page, middle, true);
  });
}

test('goes into the document of the tab on screen only', async ({ page }) => {
  await loadApp(page);
  await open(page, 'first.pdf', buildPdf([LETTER]));
  await open(page, 'second.pdf', buildPdf([LETTER]));
  await pasteFiles(page, RED);
  await expect(stamps(page)).toHaveCount(1);
  await documentTab(page, 'first.pdf').click();
  await expectPagePainted(page, 1);
  await expect(stamps(page)).toHaveCount(0);
  await expect(history(page, 'Undo')).toHaveAttribute('aria-disabled', 'true');
});

test('the clip copied last wins over a picture that was there, until the window was left', async ({ page }) => {
  await loadApp(page);
  await open(page, 'two-clipboards.pdf', buildPdf([CONTENT]));
  await enterMode(page);
  await select(page, PHOTO, IMAGE_SELECTED);
  // An image alone puts no text on the system clipboard: a picture there stays.
  await page.keyboard.press('ControlOrMeta+C');
  await expect(status(page)).toHaveText('Copied 1 item.', { timeout: 30_000 });
  expect(await pasteFiles(page, RED)).toBe(false);
  await page.keyboard.press('ControlOrMeta+V');
  await expect(status(page)).toHaveText(PASTED, { timeout: 30_000 });
  await ready(page);

  // Back from taking a screenshot.
  await page.evaluate(() => window.dispatchEvent(new Event('blur')));
  const middle = await middleSeen(page);
  expect(await pasteFiles(page, RED)).toBe(true);
  await painted(page, middle, true);
  await expect(status(page)).toHaveText(IMAGE_SELECTED, { timeout: 30_000 });
});

test('through the system clipboard, the latest of a picture and a clip is pasted', async ({ page, context, browserName }) => {
  test.skip(browserName !== 'chromium', 'only Chromium can grant clipboard-read and clipboard-write to a test');
  await context.grantPermissions(['clipboard-read', 'clipboard-write']);
  const copyPicture = () =>
    page.evaluate((bytes) => navigator.clipboard.write([new ClipboardItem({ 'image/png': new Blob([new Uint8Array(bytes)], { type: 'image/png' }) })]), [...RED.buffer]);
  const copyLine = async () => {
    await select(page, LINE, 'Text “Copy me” selected on page 1.');
    await page.keyboard.press('ControlOrMeta+C');
    await expect(status(page)).toHaveText('Copied 1 item.', { timeout: 30_000 });
    await expect.poll(() => page.evaluate(() => navigator.clipboard.readText().catch(() => ''))).toBe('Copy me');
  };
  await loadApp(page);
  await open(page, 'system-clipboard.pdf', buildPdf([CONTENT]));
  await enterMode(page);

  await copyPicture();
  await copyLine();
  await page.mouse.move(0, 0);
  await page.keyboard.press('ControlOrMeta+V');
  await expect(status(page)).toHaveText(PASTED, { timeout: 30_000 });
  await undo(page).click();
  await expect(undo(page)).toHaveAttribute('aria-disabled', 'true');
  await ready(page);

  await copyLine();
  await copyPicture();
  const middle = await middleSeen(page);
  await page.keyboard.press('ControlOrMeta+V');
  await expect(status(page)).toHaveText(IMAGE_SELECTED, { timeout: 30_000 });
  await painted(page, middle, true);
  await undo(page).click();
  await expect(undo(page)).toHaveAttribute('aria-disabled', 'true');
});
