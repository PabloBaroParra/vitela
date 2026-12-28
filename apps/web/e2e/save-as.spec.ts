// Save as: the open document under another name or in another place.
//
// Where the browser has a "save as" picker (Chromium) the document becomes
// the file chosen there. Playwright cannot drive that picker, so a fake one
// hands the app real FileSystemFileHandles from the origin-private file
// system, emptied as Chromium empties the file it hands back. Everywhere else
// (here: every browser, the picker taken away) the app asks for a name and
// downloads a copy.

import { readFileSync } from 'node:fs';
import { expect, test, type Download, type Locator, type Page } from '@playwright/test';
import { openForms, signedForm } from './forms';
import { cards, openOrganize, tool } from './organize';
import { buildPdf } from './pdf';
import { activeWorkspace, documentTab, expectOpened, fixtureBytes, loadApp, modeLink, openBytes } from './support';

const LETTER = { widthPt: 612, heightPt: 792 };
const THREE = buildPdf([LETTER, LETTER, LETTER]);
const SIGNED = 'signed/rsa2048_sha256.pdf';
const ENCRYPTED = 'encrypted/aes_128_user_and_owner.pdf';

const more = (page: Page) => activeWorkspace(page).getByRole('button', { name: 'More ways to save', exact: true });
const save = (page: Page) => activeWorkspace(page).getByRole('button', { name: 'Save', exact: true });
const said = (page: Page, text: string) => activeWorkspace(page).getByText(text, { exact: true });
const nameDialog = (page: Page) => page.getByRole('dialog', { name: 'Save as' });

async function chooseSaveAs(page: Page): Promise<void> {
  await more(page).click();
  const item = page.getByRole('menuitem', { name: 'Save as…' });
  await expect(item).toBeVisible();
  await item.click();
}

/** Deletes the first page in Organize: one edit, unsaved. */
async function deleteFirstPage(page: Page, left: number): Promise<void> {
  await openOrganize(page);
  await cards(page).first().click();
  await expect(tool(page, 'Delete')).toBeEnabled();
  await tool(page, 'Delete').click();
  await expect(cards(page)).toHaveCount(left);
  await expect(said(page, 'Unsaved changes.')).toBeVisible();
}

/** Types `name` in the dialog and returns the download. */
async function downloadAs(page: Page, name: string): Promise<{ download: Download; bytes: Buffer }> {
  await expect(nameDialog(page)).toBeVisible();
  await nameDialog(page).getByLabel('File name').fill(name);
  const [download] = await Promise.all([
    page.waitForEvent('download'),
    nameDialog(page).getByRole('button', { name: 'Download copy' }).click(),
  ]);
  return { download, bytes: readFileSync(await download.path()) };
}

test.describe('without a picker', () => {
  test.beforeEach(({ page }) =>
    page.addInitScript(() => Object.defineProperty(window, 'showSaveFilePicker', { value: undefined, configurable: true })),
  );

  test('downloads a copy under the name typed, edits in; the open document stays what it was, unsaved', async ({ page }) => {
    await loadApp(page);
    await openBytes(page, 'report.pdf', THREE);
    await deleteFirstPage(page, 2);

    await chooseSaveAs(page);
    await expect(nameDialog(page).getByLabel('File name')).toHaveValue('report.pdf');
    await expect(nameDialog(page).getByLabel('File name')).toBeFocused();
    await expect(nameDialog(page)).toContainText('It goes to your downloads folder, as a copy');
    const { download, bytes } = await downloadAs(page, 'Informe año.pdf');
    // WebKit on Linux reports the name it suggests with "_" for some letters.
    expect(download.suggestedFilename()).toMatch(/^Informe[ _]a(ñ|_+)o\.pdf$/);
    await expect(
      said(page, 'Downloaded a copy as Informe año.pdf. The opened file was not changed and still has unsaved changes.'),
    ).toBeVisible();
    await expect(more(page)).toBeFocused();
    await expect(page.getByText('report.pdf — 2 pages')).toBeVisible();

    await openBytes(page, 'again.pdf', bytes);
    await expect(page.getByText('again.pdf — 2 pages')).toBeVisible();
  });

  test('Ctrl+Shift+S asks too; no name is not taken, and Escape leaves everything as it was', async ({ page }) => {
    let downloads = 0;
    page.on('download', () => downloads++);
    await loadApp(page);
    await openBytes(page, 'report.pdf', THREE);
    await page.keyboard.press('ControlOrMeta+Shift+S');
    await expect(nameDialog(page)).toBeVisible();
    await nameDialog(page).getByLabel('File name').fill(' .pdf');
    await page.keyboard.press('Enter');
    await expect(nameDialog(page).getByRole('alert')).toHaveText('Type a name for the file.');
    await page.keyboard.press('Escape');
    await expect(nameDialog(page)).toHaveCount(0);
    await expect(more(page)).toBeFocused();
    await expect(said(page, 'Unsaved changes.')).toHaveCount(0);
    expect(downloads).toBe(0);
  });

  test('a protected document stays protected in the copy', async ({ page }) => {
    await loadApp(page);
    const prompt = page.getByRole('dialog', { name: 'Password required' });
    const unlock = async (name: string, buffer: Buffer) => {
      await page.getByLabel('Open PDF').setInputFiles({ name, mimeType: 'application/pdf', buffer });
      await expect(prompt).toBeVisible({ timeout: 30_000 });
      await prompt.getByLabel('Password').fill('user-aes-pass');
      await prompt.getByLabel('Password').press('Enter');
      await expectOpened(page, name);
    };
    await unlock('locked.pdf', fixtureBytes(ENCRYPTED));
    await chooseSaveAs(page);
    const { bytes } = await downloadAs(page, 'still locked');
    expect(bytes.toString('latin1')).toContain('/Encrypt');
    await unlock('reopened.pdf', bytes);
  });

  test('an edited signed document asks about its signature first', async ({ page }) => {
    await loadApp(page);
    await openBytes(page, 'signed.pdf', fixtureBytes(SIGNED));
    await openOrganize(page);
    // A blank page: the fixture has one page, which cannot be the only one deleted.
    await page.getByRole('button', { name: 'Add blank page' }).click();
    const place = page.getByRole('menuitem').first();
    await expect(place).toBeVisible();
    await place.click();
    await expect(said(page, 'Unsaved changes.')).toBeVisible();
    await chooseSaveAs(page);
    const question = page.getByRole('dialog', { name: "Saving will break this document's signature" });
    await expect(question).toBeVisible();
    await expect(question).toContainText('If you choose the original itself, its signature is broken too.');
    await question.getByRole('button', { name: 'Save as anyway' }).click();
    const { download } = await downloadAs(page, 'unsigned');
    expect(download.suggestedFilename()).toBe('unsigned.pdf');
  });

  test('a form field still being typed in is in the file, its signed bytes whole', async ({ page }) => {
    const { bytes: signed } = signedForm();
    await loadApp(page);
    await openBytes(page, 'note.pdf', signed);
    const note = (await openForms(page)).getByLabel('signer_note');
    await expect(note).toHaveValue('Pending');
    await note.fill('Reviewed');
    // The focus is in the field: nothing has been filled in yet.
    await page.keyboard.press('ControlOrMeta+Shift+S');
    const { bytes } = await downloadAs(page, 'reviewed');
    expect(bytes.subarray(0, signed.length).equals(signed)).toBe(true);
    await openBytes(page, 'again.pdf', bytes);
    const again = activeWorkspace(page).getByRole('complementary', { name: 'Form fields' });
    await openForms(page);
    await expect(again.getByLabel('signer_note')).toHaveValue('Reviewed');
  });
});

for (const { locale, button, item, title } of [
  { locale: 'en-US', button: 'More ways to save', item: 'Save as…', title: 'Save as' },
  { locale: 'es-ES', button: 'Más formas de guardar', item: 'Guardar como…', title: 'Guardar como' },
]) {
  test.describe(`on a 360 px touch screen (${locale})`, () => {
    test.use({ locale, viewport: { width: 360, height: 740 }, hasTouch: true });

    /** Whole on the screen, and at least 44 px to the finger where the browser says it is one. */
    async function expectTouchable(page: Page, target: Locator): Promise<void> {
      const box = (await target.boundingBox())!;
      expect(box.x).toBeGreaterThanOrEqual(0);
      expect(box.x + box.width).toBeLessThanOrEqual(361);
      if (!(await page.evaluate(() => matchMedia('(pointer: coarse)').matches))) return;
      // Pressed anywhere in 44 px around its middle, it is what is hit.
      const hit = await target.evaluate((node) => {
        const { left, top, width, height } = node.getBoundingClientRect();
        const reach = [-21.5, 21.5];
        return reach.every((dx) =>
          reach.every((dy) => node.contains(document.elementFromPoint(left + width / 2 + dx, top + height / 2 + dy))),
        );
      });
      expect(hit).toBe(true);
    }

    test('the menu, its item and the name dialog fit and are easy to hit', async ({ page }) => {
      await page.addInitScript(() => Object.defineProperty(window, 'showSaveFilePicker', { value: undefined, configurable: true }));
      await loadApp(page);
      await page.locator('.file-picker input').setInputFiles({ name: 'a.pdf', mimeType: 'application/pdf', buffer: THREE });
      await expectOpened(page, 'a.pdf');
      const menu = page.getByRole('button', { name: button, exact: true });
      await expectTouchable(page, menu);
      await menu.tap();
      const choice = page.getByRole('menuitem', { name: item });
      await expect(choice).toBeVisible();
      await expectTouchable(page, choice);
      await choice.tap();
      const dialog = page.getByRole('dialog', { name: title, exact: true });
      await expect(dialog).toBeVisible();
      for (const control of [dialog.getByRole('textbox'), ...(await dialog.getByRole('button').all())]) {
        await expectTouchable(page, control);
      }
    });
  });
}

test.describe('with the browser picker (Chromium)', () => {
  test.skip(({ browserName }) => browserName !== 'chromium', 'only Chromium has the File System Access API');

  /** Fakes both pickers over the origin-private file system; `pick` says what the next one chooses. */
  async function fakePickers(page: Page): Promise<{ pick: (name: string | null) => Promise<void>; suggested: () => Promise<string[]> }> {
    await page.addInitScript(() => {
      const w = window as unknown as Record<string, unknown> & { __pick: string | null; __suggested: string[]; __fresh: boolean };
      // Whether the last click is still fresh, which a slow machine would decide otherwise.
      w.__fresh = true;
      Object.defineProperty(navigator, 'userActivation', { value: { get isActive() { return w.__fresh; } } });
      w.__suggested = [];
      const chosen = async (create: boolean) => {
        if (w.__pick === null) throw new DOMException('dismissed', 'AbortError');
        return (await navigator.storage.getDirectory()).getFileHandle(w.__pick, { create });
      };
      w.showOpenFilePicker = async () => [await chosen(false)];
      w.showSaveFilePicker = async ({ suggestedName }: { suggestedName: string }) => {
        w.__suggested.push(suggestedName);
        const handle = await chosen(true);
        // As Chromium does: the file is emptied as it is picked.
        await (await handle.createWritable()).close();
        return handle;
      };
    });
    return {
      pick: (name) => page.evaluate((next) => void ((window as unknown as { __pick: string | null }).__pick = next), name),
      suggested: () => page.evaluate(() => (window as unknown as { __suggested: string[] }).__suggested),
    };
  }

  const put = (page: Page, name: string, bytes: Buffer) =>
    page.evaluate(
      async ({ name, bytes }) => {
        const handle = await (await navigator.storage.getDirectory()).getFileHandle(name, { create: true });
        const writable = await handle.createWritable();
        await writable.write(new Uint8Array(bytes));
        await writable.close();
      },
      { name, bytes: [...bytes] },
    );

  /** Makes writes to files fail (`fail`) or wait (`hold`) until they `work` again. */
  const writes = (page: Page, how: 'fail' | 'hold' | 'work') =>
    page.evaluate((how) => {
      const w = window as unknown as { __write?: FileSystemWritableFileStream['write']; __release?: () => void };
      const stream = FileSystemWritableFileStream.prototype;
      const write = (w.__write ??= stream.write);
      w.__release?.();
      if (how === 'work') stream.write = write;
      else if (how === 'fail') stream.write = () => Promise.reject(new DOMException('full', 'QuotaExceededError'));
      else {
        const released = new Promise<void>((resolve) => (w.__release = resolve));
        stream.write = async function (data) {
          await released;
          return write.call(this, data);
        };
      }
    }, how);

  /** What `name` holds; `null` when there is no such file. */
  const onDisk = async (page: Page, name: string): Promise<Buffer | null> => {
    const bytes = await page.evaluate(async (name) => {
      try {
        const handle = await (await navigator.storage.getDirectory()).getFileHandle(name);
        return [...new Uint8Array(await (await handle.getFile()).arrayBuffer())];
      } catch {
        return null;
      }
    }, name);
    return bytes && Buffer.from(bytes);
  };

  /** Loads the app and opens `original.pdf`, on disk, through the picker. */
  async function openOriginal(page: Page) {
    const pickers = await fakePickers(page);
    await loadApp(page);
    await put(page, 'original.pdf', THREE);
    await pickers.pick('original.pdf');
    await page.locator('.file-picker').click();
    await expectOpened(page, 'original.pdf');
    return pickers;
  }

  test('the document becomes the new file: the next Save writes there, and the original is not touched', async ({ page }) => {
    let downloads = 0;
    page.on('download', () => downloads++);
    const { pick, suggested } = await openOriginal(page);
    await deleteFirstPage(page, 2);
    await pick('final.pdf');
    await chooseSaveAs(page);
    await expect(said(page, 'Saved as final.pdf. It is now the open document.')).toBeVisible();
    expect(await suggested()).toEqual(['original.pdf']);
    await expect(page.getByText('final.pdf — 2 pages')).toBeVisible();
    const first = (await onDisk(page, 'final.pdf'))!;
    expect(first.subarray(0, 5).toString('latin1')).toBe('%PDF-');

    // Its undo history is still there, and Save asks nothing.
    await deleteFirstPage(page, 1);
    await save(page).click();
    await expect(said(page, 'Saved over final.pdf.')).toBeVisible();
    const second = (await onDisk(page, 'final.pdf'))!;
    expect(second.equals(first)).toBe(false);
    expect((await onDisk(page, 'original.pdf'))!.equals(THREE)).toBe(true);
    expect(downloads).toBe(0);
    expect(await suggested()).toHaveLength(1);

    await openBytes(page, 'again.pdf', second);
    await expect(page.getByText('again.pdf — 1 page')).toBeVisible();
    await expect(documentTab(page, 'final.pdf')).toBeVisible();
  });

  test('cancelled, nothing changes; a write that fails says what it leaves, and Try again writes it', async ({ page }) => {
    const { pick } = await openOriginal(page);
    await deleteFirstPage(page, 2);
    await pick(null);
    await page.keyboard.press('ControlOrMeta+Shift+S');
    await expect(said(page, 'Save cancelled.')).toBeVisible();

    await put(page, 'existing.pdf', buildPdf([LETTER]));
    await pick('existing.pdf');
    await writes(page, 'fail');
    await chooseSaveAs(page);
    const problem = page.getByRole('dialog', { name: 'Could not write existing.pdf' });
    await expect(problem).toContainText('may have been left empty. If it already existed, what it had is lost.');
    // Emptied by the browser, and never deleted.
    expect(await onDisk(page, 'existing.pdf')).toHaveLength(0);
    expect((await onDisk(page, 'original.pdf'))!.equals(THREE)).toBe(true);

    await writes(page, 'work');
    await problem.getByRole('button', { name: 'Try again' }).click();
    await expect(said(page, 'Saved as existing.pdf. It is now the open document.')).toBeVisible();
    expect((await onDisk(page, 'existing.pdf'))!.subarray(0, 5).toString('latin1')).toBe('%PDF-');
  });

  test('a write that fails over the opened file leaves it unsaved, and its bytes can be downloaded', async ({ page }) => {
    const { pick } = await openOriginal(page);
    await pick('original.pdf');
    await writes(page, 'fail');
    await chooseSaveAs(page);
    const problem = page.getByRole('dialog', { name: 'Could not write original.pdf' });
    await expect(problem).toBeVisible();
    const [download] = await Promise.all([
      page.waitForEvent('download'),
      problem.getByRole('button', { name: 'Save a copy' }).click(),
    ]);
    await expect(
      said(page, 'Downloaded original.pdf. The file you chose may still be empty, and the open document is unsaved.'),
    ).toBeVisible();
    await expect(more(page)).toBeFocused();
    await writes(page, 'work');
    await openBytes(page, 'rescued.pdf', readFileSync(await download.path()));
    await expect(documentTab(page, 'original.pdf, unsaved changes')).toBeVisible();
  });

  test('a click gone stale while the file was prepared is asked for again', async ({ page }) => {
    const { pick, suggested } = await openOriginal(page);
    await pick('final.pdf');
    const fresh = (is: boolean) => page.evaluate((is) => void ((window as unknown as { __fresh: boolean }).__fresh = is), is);
    await fresh(false);
    await chooseSaveAs(page);
    const ready = page.getByRole('dialog', { name: 'Ready: choose where to save' });
    await expect(ready).toBeVisible();
    expect(await suggested()).toEqual([]);
    await fresh(true);
    await ready.getByRole('button', { name: 'Choose where…' }).click();
    await expect(said(page, 'Saved as final.pdf. It is now the open document.')).toBeVisible();
  });

  test('leaving asks first while the file is being written, though nothing was edited', async ({ page }) => {
    const { pick } = await openOriginal(page);
    // The tabs, which show the unsaved mark, are drawn from the second document on.
    await openBytes(page, 'beside.pdf', THREE);
    await documentTab(page, 'original.pdf').click();
    await expect(activeWorkspace(page).getByText('original.pdf — 3 pages')).toBeVisible();
    await pick('final.pdf');
    await writes(page, 'hold');
    await chooseSaveAs(page);
    await expect(documentTab(page, 'original.pdf, unsaved changes')).toBeVisible();
    const asked = page.waitForEvent('dialog');
    await page.close({ runBeforeUnload: true });
    const warning = await asked;
    expect(warning.type()).toBe('beforeunload');
    await warning.dismiss();

    await writes(page, 'work');
    await expect(said(page, 'Saved as final.pdf. It is now the open document.')).toBeVisible();
    await expect(documentTab(page, 'final.pdf')).toBeVisible();
    expect((await onDisk(page, 'final.pdf'))!.subarray(0, 5).toString('latin1')).toBe('%PDF-');
  });

  test('over a file open in another tab: that tab keeps its document, unsaved, and its Save asks first', async ({ page }) => {
    const { pick } = await openOriginal(page);
    await put(page, 'other.pdf', buildPdf([LETTER]));
    await pick('other.pdf');
    await page.locator('.workspace[data-active="true"] .file-picker').click();
    await expectOpened(page, 'other.pdf');
    await pick('original.pdf');
    await chooseSaveAs(page);
    await expect(documentTab(page, 'original.pdf, unsaved changes')).toBeVisible();
    await expect(documentTab(page, 'original.pdf')).toHaveAttribute('aria-selected', 'true');

    await documentTab(page, 'original.pdf, unsaved changes').click();
    await expect(activeWorkspace(page).getByText('original.pdf — 3 pages')).toBeVisible();
    await expect(said(page, 'Unsaved changes.')).toBeVisible();
    await save(page).click();
    const changed = page.getByRole('dialog', { name: 'This file changed on disk since you opened it' });
    await expect(changed).toBeVisible();

    // Overwritten, the file is this tab's again, and the other one is unsaved: closing it asks.
    await changed.getByRole('button', { name: 'Overwrite' }).click();
    await expect(said(page, 'Saved over original.pdf.')).toBeVisible();
    const other = documentTab(page, 'original.pdf, unsaved changes');
    await expect(other).toHaveAttribute('aria-selected', 'false');
    await other.click();
    await expect(activeWorkspace(page).getByText('original.pdf — 1 page')).toBeVisible();
    await page.getByRole('button', { name: 'Close original.pdf' }).last().click();
    await expect(page.getByRole('dialog', { name: 'Discard changes?' })).toBeVisible();
  });
});

test('at 1280 px Save and its menu take no more room than Save did', async ({ page }) => {
  await page.setViewportSize({ width: 1280, height: 720 });
  await loadApp(page);
  await openBytes(page, 'wide.pdf', THREE);
  await expect(modeLink(page, 'Annotate')).toBeVisible();
  const left = (await save(page).boundingBox())!;
  const right = (await more(page).boundingBox())!;
  // The icon and the gap beside it, 24 px, are what the menu's button takes.
  await expect(save(page).locator('.icon')).toBeHidden();
  expect(right.x + right.width - (left.x + left.width)).toBeLessThanOrEqual(24);
  expect(right.y).toBeCloseTo(left.y, 0);
  expect(right.height).toBeCloseTo(left.height, 0);
});
