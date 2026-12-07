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

/** The workspace bar's Tools menu button, the one way into the document tools. */
export function toolsButton(page: Page): Locator {
  return page.locator('.workspace__bar').getByRole('button', { name: 'Tools', exact: true });
}

/** Opens `tool` (`Compress`, `Watermark`…) from the Tools menu. */
export async function openTool(page: Page, tool: string): Promise<void> {
  await toolsButton(page).click();
  await page.getByRole('menu', { name: 'Tools' }).getByRole('menuitem', { name: tool, exact: true }).click();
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
