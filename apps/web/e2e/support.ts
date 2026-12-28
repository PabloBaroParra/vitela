// Shared E2E steps. Fixtures come from the repo's tests/fixtures (or are
// built in memory by pdf.ts) and are handed to the file input or a drop
// event directly — never served over HTTP.

import { readFileSync } from 'node:fs';
import { basename, resolve } from 'node:path';
import { expect, type Locator, type Page } from '@playwright/test';

export const FIXTURES = resolve(import.meta.dirname, '../../../tests/fixtures');

/** Loads the app and waits until both WASM modules are up. */
export async function loadApp(page: Page): Promise<void> {
  await page.goto('/');
  await expect(page.locator('main.app')).toHaveAttribute('data-engine', 'ready', { timeout: 30_000 });
}

/**
 * The editor workspace on screen. With several documents open (T-274) the
 * other tabs' workspaces stay in the page, hidden: scope a count to this.
 */
export function activeWorkspace(page: Page): Locator {
  return page.locator('.workspace[data-active="true"]');
}

/** The document tab strip's tab named `name` (its accessible name). */
export function documentTab(page: Page, name: string): Locator {
  return page.getByRole('tablist', { name: 'Open documents' }).getByRole('tab', { name, exact: true });
}

/**
 * Closes every document tab but the one named `keep`, discarding unsaved
 * edits: a spec that reopens what it saved then has the page laid out as
 * with one document (no strip), as before tabs.
 */
export async function closeOtherTabs(page: Page, keep: string): Promise<void> {
  const strip = page.getByRole('tablist', { name: 'Open documents' });
  const discard = page.getByRole('dialog', { name: 'Discard changes?' }).getByRole('button', { name: 'Discard' });
  while ((await strip.count()) > 0) {
    const name = (await strip.locator('.tabs__label').allTextContents()).find((each) => each !== keep);
    if (name === undefined) return;
    const close = page.getByRole('button', { name: `Close ${name}`, exact: true });
    await close.click();
    await expect(async () => {
      if (await discard.isVisible()) await discard.click();
      await expect(close).toHaveCount(0, { timeout: 500 });
    }).toPass({ timeout: 10_000 });
  }
}

/** The slot of page `number` (1-based). */
export function pageSlot(page: Page, number: number): Locator {
  return page.locator(`.page-slot[data-page="${number}"]`);
}

/** Waits until page `number` shows a bitmap rendered at the current zoom. */
export async function expectPagePainted(page: Page, number: number): Promise<void> {
  const slot = pageSlot(page, number);
  await expect(slot).toHaveAttribute('data-state', 'rendered', { timeout: 30_000 });
  await expect(slot.locator('canvas.page-canvas')).toHaveAttribute('data-painted', 'true', { timeout: 30_000 });
}

/** Waits for `name` to be the open document and for its first page's pixels. */
export async function expectOpened(page: Page, name: string): Promise<void> {
  // Wait for THIS document first, so a previous document's canvas cannot
  // satisfy the painted check below.
  await expect(page.getByText(`${name} —`)).toBeVisible({ timeout: 30_000 });
  // A document opens in the mode on screen: Organize shows its thumbnails, every other mode its pages.
  const organize = modeLink(page, 'Organize');
  if ((await organize.count()) > 0 && (await organize.getAttribute('aria-current')) === 'page') {
    const cards = activeWorkspace(page).locator('.page-card');
    await expect(cards.first()).toBeVisible({ timeout: 30_000 });
    await expect(activeWorkspace(page).locator('.page-card:not([data-state="rendered"])')).toHaveCount(0, { timeout: 30_000 });
    return;
  }
  await expectPagePainted(page, 1);
}

/** Opens a fixture through the "Open PDF" picker and waits for page 1's pixels. */
export async function openFixture(page: Page, relativePath: string): Promise<void> {
  await page.getByLabel('Open PDF').setInputFiles(resolve(FIXTURES, relativePath));
  await expectOpened(page, basename(relativePath));
}

/** Opens in-memory bytes through the picker and waits for page 1's pixels. */
export async function openBytes(page: Page, name: string, buffer: Buffer): Promise<void> {
  await page.getByLabel('Open PDF').setInputFiles({ name, mimeType: 'application/pdf', buffer });
  await expectOpened(page, name);
}

/** The mode bar's link to `mode` (`Home`, `Edit`, `Annotate`, `Organize`, `Sign`, `Protect`). */
export function modeLink(page: Page, mode: string): Locator {
  return page.getByRole('navigation', { name: 'Modes' }).getByRole('link', { name: mode, exact: true });
}

/** Goes to `mode` from the mode bar (nothing happens if it is the current one). */
export async function goToMode(page: Page, mode: string): Promise<void> {
  await modeLink(page, mode).click();
  await expect(modeLink(page, mode)).toHaveAttribute('aria-current', 'page');
}

/** The mode whose tools panel holds each document tool. */
const TOOL_MODES: Readonly<Record<string, string>> = {
  Protect: 'Protect',
  'Remove password': 'Protect',
  Compress: 'Protect',
  'Flatten annotations': 'Protect',
  Watermark: 'Protect',
  'Export images': 'Protect',
  Print: 'Protect',
  'Document properties': 'Protect',
  'Draw signature': 'Sign',
  'Sign with certificate…': 'Sign',
  'Edit content': 'Edit',
};

/** The tools panel of the tab on screen. */
export function toolsPanel(page: Page): Locator {
  return page.locator('.workspace:not(.workspace--inactive) .tools-panel');
}

/** Opens the tools panel where it starts closed (a drawer, or a phone's bottom sheet). */
export async function openToolsPanel(page: Page): Promise<void> {
  if (await toolsPanel(page).isVisible()) return;
  await activeWorkspace(page).getByRole('button', { name: 'Tools panel', exact: true }).click();
  await expect(toolsPanel(page)).toBeVisible();
}

/** The tools panel's button `tool`. */
export function toolButton(page: Page, tool: string): Locator {
  return toolsPanel(page).getByRole('button', { name: tool, exact: true });
}

/** Annotate's own `Highlight`, `Underline` or `Strikeout` (in the tools panel), not the selection's floating toolbar's. */
export function markupButton(page: Page, name: string): Locator {
  return page.getByRole('toolbar', { name: 'Mark up the selection' }).getByRole('button', { name, exact: true });
}

/** The toolbar floating by a finished text selection. */
export function selectionToolbar(page: Page): Locator {
  return page.getByRole('toolbar', { name: 'Selection actions' });
}

/** The right-click menu of the selected text. */
export function selectionMenu(page: Page): Locator {
  return page.getByRole('menu', { name: 'Selection actions' });
}

/** The Copy of the toolbar above the pages, not the floating one's. */
export function copyButton(page: Page): Locator {
  return page.getByRole('toolbar', { name: 'Text', exact: true }).getByRole('button', { name: 'Copy', exact: true });
}

/** The tool opened last on each page: its button is where the focus goes back to. */
const lastTool = new WeakMap<Page, string>();

/** The tools panel's button of the tool opened last (`openTool`): its dialog gives the focus back to it. */
export function toolsButton(page: Page): Locator {
  return toolButton(page, lastTool.get(page) ?? 'Protect');
}

/** Opens `tool` (`Compress`, `Watermark`…): goes to its mode, and presses it in the tools panel. */
export async function openTool(page: Page, tool: string): Promise<void> {
  const mode = TOOL_MODES[tool];
  if (!mode) throw new Error(`no mode holds ${tool}`);
  await goToMode(page, mode);
  lastTool.set(page, tool);
  await openToolsPanel(page);
  await toolButton(page, tool).click();
}

export function fixtureBytes(relativePath: string): Buffer {
  return readFileSync(resolve(FIXTURES, relativePath));
}

/** Drops a file onto the window the way a file manager drag does. */
export async function dropFile(page: Page, name: string, buffer: Buffer): Promise<void> {
  await page.evaluate(
    ({ name, bytes }) => {
      const transfer = new DataTransfer();
      transfer.items.add(new File([new Uint8Array(bytes)], name, { type: 'application/pdf' }));
      const target = document.querySelector('main.app')!;
      for (const type of ['dragenter', 'dragover', 'drop']) {
        target.dispatchEvent(new DragEvent(type, { bubbles: true, cancelable: true, dataTransfer: transfer }));
      }
    },
    { name, bytes: [...buffer] },
  );
}

/**
 * Drops a file at viewport point (`x`, `y`) the way a file manager drag does:
 * the events go to whatever element is there, with the point as their
 * client coordinates.
 */
export async function dropFileAt(
  page: Page,
  file: { readonly name: string; readonly mimeType: string; readonly buffer: Buffer },
  x: number,
  y: number,
): Promise<void> {
  await page.evaluate(
    ({ name, mimeType, bytes, x, y }) => {
      const transfer = new DataTransfer();
      transfer.items.add(new File([new Uint8Array(bytes)], name, { type: mimeType }));
      const target = document.elementFromPoint(x, y)!;
      for (const type of ['dragenter', 'dragover', 'drop']) {
        const init = { bubbles: true, cancelable: true, dataTransfer: transfer, clientX: x, clientY: y };
        target.dispatchEvent(new DragEvent(type, init));
      }
    },
    { name: file.name, mimeType: file.mimeType, bytes: [...file.buffer], x, y },
  );
}

/** Counts the canvas pixels of page `number` that are clearly not paper-white. */
export function inkedPixelCount(page: Page, number = 1): Promise<{ width: number; height: number; inked: number }> {
  return pageSlot(page, number)
    .locator('canvas.page-canvas')
    .evaluate((node) => {
      const canvas = node as HTMLCanvasElement;
      const { data } = canvas.getContext('2d')!.getImageData(0, 0, canvas.width, canvas.height);
      let inked = 0;
      for (let i = 0; i < data.length; i += 4) {
        if (data[i]! < 200 || data[i + 1]! < 200 || data[i + 2]! < 200) inked++;
      }
      return { width: canvas.width, height: canvas.height, inked };
    });
}

/**
 * Pastes `files` where the focus is, as a browser hands over a copied
 * picture or files. Built in the page, so it is the same in every browser;
 * one whose `ClipboardEvent` drops the data it is given gets it put back.
 * Answers whether the page took the paste.
 */
export function pasteFiles(page: Page, ...files: readonly { readonly name: string; readonly mimeType: string; readonly buffer: Buffer }[]): Promise<boolean> {
  return page.evaluate(
    (files) => {
      const clipboardData = new DataTransfer();
      for (const { name, type, bytes } of files) clipboardData.items.add(new File([new Uint8Array(bytes)], name, { type }));
      const event = new ClipboardEvent('paste', { bubbles: true, cancelable: true, clipboardData });
      if (event.clipboardData?.files.length !== files.length) Object.defineProperty(event, 'clipboardData', { value: clipboardData });
      return !(document.activeElement ?? document.body).dispatchEvent(event);
    },
    files.map(({ name, mimeType, buffer }) => ({ name, type: mimeType, bytes: [...buffer] })),
  );
}
