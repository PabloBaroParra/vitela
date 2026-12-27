// What the specs of the look of a page's text share: the "Edit content" mode,
// its card in the tools panel, and a save read back.

import { expect, type Page } from '@playwright/test';
import { saveAsDownload } from './organize';
import { closeOtherTabs, goToMode, openBytes, pageSlot, toolButton } from './support';

/** CSS px per point at 100%. */
export const SCALE = 96 / 72;

export const mode = (page: Page) => page.getByRole('group', { name: 'Edit content' });
export const status = (page: Page) => mode(page).getByRole('status');
export const layer = (page: Page) => pageSlot(page, 1).locator('.content-layer');
export const selected = (page: Page) => layer(page).locator('.content-outline[data-state="selected"]');
export const size = (page: Page) => page.getByRole('textbox', { name: 'Size of the selected text, in points' });
export const letters = (page: Page) => page.getByRole('textbox', { name: 'Letter spacing of the selected text, in points' });
export const colour = (page: Page, name: string) => page.getByRole('group', { name: `Colour of the selected text: ${name}` });
export const whole = (page: Page) => page.getByRole('checkbox', { name: 'Whole paragraph' });
export const undo = (page: Page) => page.getByRole('toolbar', { name: 'History', exact: true }).getByRole('button', { name: 'Undo', exact: true });
export const ready = (page: Page) => expect(layer(page)).toHaveAttribute('data-state', 'ready', { timeout: 30_000 });

export async function enterMode(page: Page): Promise<void> {
  await goToMode(page, 'Edit');
  await expect(toolButton(page, 'Edit content')).toHaveAttribute('aria-pressed', 'true', { timeout: 30_000 });
  await ready(page);
}

/** Clicks the drawn point until the status says `said`. */
export async function select(page: Page, [x, y]: readonly [number, number], said: string | RegExp): Promise<void> {
  await expect(async () => {
    const slot = (await pageSlot(page, 1).boundingBox())!;
    await page.mouse.click(slot.x + x * SCALE, slot.y + y * SCALE);
    await expect(status(page)).toHaveText(said, { timeout: 2_000 });
  }).toPass({ timeout: 30_000 });
}

/** The size and the colour the panel shows, once it may change them. */
export async function shows(page: Page, points: string, hex: string): Promise<void> {
  await expect(size(page)).toHaveValue(points, { timeout: 30_000 });
  await expect(size(page)).toBeEditable({ timeout: 30_000 });
  await expect(colour(page, hex)).toBeVisible({ timeout: 30_000 });
}

export async function reopen(page: Page): Promise<void> {
  const { bytes } = await saveAsDownload(page);
  await openBytes(page, 'saved.pdf', bytes);
  await closeOtherTabs(page, 'saved.pdf');
  await enterMode(page);
}
