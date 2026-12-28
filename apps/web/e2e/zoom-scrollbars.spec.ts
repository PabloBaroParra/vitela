// The fits beside classic scrollbars, which take room from the pages (Windows,
// most Linux desktops): choosing Fit page removes the horizontal one, and the
// room it leaves must not lose the page. Playwright hides Chromium's scrollbars;
// here they show, which needs a browser of its own, so a file of its own.

import { expect, test, type Page } from '@playwright/test';
import { buildPdf } from './pdf';
import { expectPagePainted, loadApp, openBytes, pageSlot } from './support';

test.use({ launchOptions: { ignoreDefaultArgs: ['--hide-scrollbars'] } });
test.skip(({ browserName }) => browserName !== 'chromium', 'only Chromium can be told to show its scrollbars');

const scroller = (page: Page) => page.locator('.viewer__scroller');
const level = (page: Page) => page.getByRole('button', { name: /^Zoom level/ });

async function choose(page: Page, name: string) {
  await level(page).click();
  await page.getByRole('menuitemradio', { name, exact: true }).click();
  await expect(page.getByRole('menu')).toHaveCount(0);
}

/** The room each scrollbar takes: down the side, and along the foot. */
const bars = (page: Page) =>
  scroller(page).evaluate((element: HTMLElement) => ({
    side: element.offsetWidth - element.clientWidth,
    foot: element.offsetHeight - element.clientHeight,
  }));

for (const from of ['200%', '400%']) {
  test(`Fit page and Fit width from ${from} keep the page in view`, async ({ page }) => {
    await page.setViewportSize({ width: 1300, height: 760 });
    await loadApp(page);
    await openBytes(page, 'ten.pdf', buildPdf(Array(10).fill({ widthPt: 612, heightPt: 792 })));
    const field = page.getByRole('textbox', { name: 'Go to page' });
    const start = async () => {
      await choose(page, from);
      await expect(level(page)).toHaveText(from);
      await field.fill('3');
      await field.press('Enter');
      await expectPagePainted(page, 3);
      await expect(field).toHaveValue('3');
      const { side, foot } = await bars(page);
      expect(Math.min(side, foot)).toBeGreaterThan(5);
    };

    await start();
    await choose(page, 'Fit page');
    await expect(async () => {
      const slot = (await pageSlot(page, 3).boundingBox({ timeout: 500 }))!;
      const view = (await scroller(page).boundingBox())!;
      expect(Math.abs(slot.height - (view.height - 32))).toBeLessThanOrEqual(2);
      expect(Math.abs(slot.y - view.y - 16)).toBeLessThanOrEqual(2);
    }).toPass({ timeout: 10_000 });
    expect((await bars(page)).foot).toBe(0);
    await expect(field).toHaveValue('3');

    await start();
    await choose(page, 'Fit width');
    await expect(async () => {
      const slot = (await pageSlot(page, 3).boundingBox({ timeout: 500 }))!;
      const width = await scroller(page).evaluate((element) => element.clientWidth);
      expect(Math.abs(slot.width - (width - 32))).toBeLessThanOrEqual(2);
    }).toPass({ timeout: 10_000 });
    expect((await bars(page)).foot).toBe(0);
    await expect(field).toHaveValue('3');
  });
}

for (const count of [2, 3]) {
  test(`Fit page on ${count} pages that needed no scrollbar uses the whole height`, async ({ page }) => {
    await page.setViewportSize({ width: 1300, height: 1050 });
    await loadApp(page);
    await openBytes(page, 'few.pdf', buildPdf(Array(count).fill({ widthPt: 612, heightPt: 792 })));
    await choose(page, '50%');
    const zoomOut = page.getByRole('button', { name: 'Zoom out', exact: true });
    for (const shown of ['33%', '25%']) {
      await zoomOut.click();
      await expect(level(page)).toHaveText(shown);
    }
    expect(await bars(page)).toEqual({ side: 0, foot: 0 });
    await choose(page, 'Fit page');
    await expect(async () => {
      const slot = (await pageSlot(page, 1).boundingBox({ timeout: 500 }))!;
      const view = (await scroller(page).boundingBox())!;
      expect(Math.abs(slot.height - (view.height - 32))).toBeLessThanOrEqual(2);
    }).toPass({ timeout: 5_000 });
  });
}
