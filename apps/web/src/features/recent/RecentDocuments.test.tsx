import { act, cleanup, fireEvent, render, screen, waitFor, within } from '@testing-library/react';
import { afterEach, describe, expect, it, vi } from 'vitest';
import { LocaleProvider } from '@vitela/viewer';
import type { AppT } from '../../i18n/catalog';
import { createRecents, memoryStorage, type RecentHandle } from './recents';
import { openedLabel, RecentDocuments } from './RecentDocuments';

afterEach(cleanup);

function handle(name: string, overrides: Partial<RecentHandle> = {}): RecentHandle {
  const self: RecentHandle = {
    kind: 'file',
    name,
    getFile: async () => new File([new Uint8Array(5)], name, { lastModified: 777 }),
    createWritable: async () => ({ write: async () => {}, close: async () => {} }),
    isSameEntry: async (other) => other === self,
    queryPermission: async () => 'granted',
    ...overrides,
  };
  return self;
}

const NOON = new Date(2026, 11, 7, 12, 30).getTime();

async function listOf(...files: { name: string; handle?: RecentHandle; pageCount?: number }[]) {
  let now = NOON;
  const recents = createRecents(memoryStorage(), () => now++);
  for (const { name, handle: h = handle(name), pageCount = 3 } of files) {
    await recents.remember({ handle: h, name, size: 5, lastModified: 1, pageCount });
  }
  return recents;
}

describe('RecentDocuments', () => {
  it('shows nothing while the list is empty', async () => {
    const recents = await listOf();
    const { container } = render(<RecentDocuments recents={recents} onOpen={() => {}} />);
    expect(container.innerHTML).toBe('');
  });

  it('lists each file, newest first, with its pages and when it was opened', async () => {
    const recents = await listOf({ name: 'old.pdf', pageCount: 1 }, { name: 'new.pdf' });
    render(<RecentDocuments recents={recents} onOpen={() => {}} now={() => NOON} />);
    const list = screen.getByRole('list', { name: 'Recent' });
    const items = within(list).getAllByRole('listitem');
    expect(items.map((item) => within(item).getAllByRole('button')[0]!.getAttribute('aria-label'))).toEqual([
      'Open new.pdf',
      'Open old.pdf',
    ]);
    expect(within(items[1]!).getByText(/^1 page · Opened today, /)).toBeTruthy();
    expect(within(items[0]!).getByText(/^3 pages · /)).toBeTruthy();
  });

  it('opens a file again with its handle and the stamp of what it read', async () => {
    const h = handle('a.pdf');
    const recents = await listOf({ name: 'a.pdf', handle: h });
    const onOpen = vi.fn();
    render(<RecentDocuments recents={recents} onOpen={onOpen} />);
    fireEvent.click(screen.getByRole('button', { name: 'Open a.pdf' }));
    await waitFor(() => expect(onOpen).toHaveBeenCalledTimes(1));
    const [file, given, stamp] = onOpen.mock.calls[0]!;
    expect((file as File).name).toBe('a.pdf');
    expect(given).toBe(h);
    expect(stamp).toEqual({ lastModified: 777, size: 5 });
  });

  it('says a file is gone, and its entry can then be removed', async () => {
    const recents = await listOf({
      name: 'gone.pdf',
      handle: handle('gone.pdf', { getFile: () => Promise.reject(new DOMException('x', 'NotFoundError')) }),
    });
    const onOpen = vi.fn();
    render(<RecentDocuments recents={recents} onOpen={onOpen} />);
    fireEvent.click(screen.getByRole('button', { name: 'Open gone.pdf' }));
    expect(await screen.findByText(/gone\.pdf is no longer where it was/)).toBeTruthy();
    expect(onOpen).not.toHaveBeenCalled();
    await act(async () => fireEvent.click(screen.getByRole('button', { name: 'Remove gone.pdf from Recent' })));
    expect(recents.entries()).toEqual([]);
  });

  it('says access was refused', async () => {
    const recents = await listOf({
      name: 'locked.pdf',
      handle: handle('locked.pdf', { queryPermission: async () => 'prompt', requestPermission: async () => 'denied' }),
    });
    render(<RecentDocuments recents={recents} onOpen={() => {}} />);
    fireEvent.click(screen.getByRole('button', { name: 'Open locked.pdf' }));
    expect(await screen.findByText('Vitela was not allowed to open locked.pdf. Try again, or remove it from Recent.')).toBeTruthy();
  });

  it('removes one entry, and clears them all', async () => {
    const recents = await listOf({ name: 'a.pdf' }, { name: 'b.pdf' }, { name: 'c.pdf' });
    render(<RecentDocuments recents={recents} onOpen={() => {}} />);
    await act(async () => fireEvent.click(screen.getByRole('button', { name: 'Remove b.pdf from Recent' })));
    expect(screen.queryByRole('button', { name: 'Open b.pdf' })).toBeNull();
    expect(screen.getByRole('button', { name: 'Open a.pdf' })).toBeTruthy();
    await act(async () => fireEvent.click(screen.getByRole('button', { name: 'Clear Recent' })));
    expect(screen.queryByRole('heading', { name: 'Recent' })).toBeNull();
  });

  it('keeps the entries from opening while documents cannot be opened yet', async () => {
    const recents = await listOf({ name: 'a.pdf' });
    const onOpen = vi.fn();
    render(<RecentDocuments recents={recents} onOpen={onOpen} disabled />);
    expect((screen.getByRole('button', { name: 'Open a.pdf' }) as HTMLButtonElement).disabled).toBe(true);
  });

  it('speaks Spanish inside a Spanish locale', async () => {
    const recents = await listOf({ name: 'a.pdf', pageCount: 1 });
    render(
      <LocaleProvider locale="es">
        <RecentDocuments recents={recents} onOpen={() => {}} now={() => NOON} />
      </LocaleProvider>,
    );
    expect(screen.getByRole('heading', { level: 2, name: 'Recientes' })).toBeTruthy();
    expect(screen.getByRole('button', { name: 'Vaciar Recientes' })).toBeTruthy();
    expect(screen.getByRole('button', { name: 'Quitar a.pdf de Recientes' })).toBeTruthy();
    expect(screen.getByText(/^1 página · Abierto hoy, /)).toBeTruthy();
  });
});

describe('openedLabel', () => {
  const t = ((key: string, params?: Record<string, string | number>) => `${key} ${JSON.stringify(params)}`) as unknown as AppT;
  const at = (day: number, hour: number) => new Date(2026, 11, day, hour, 5).getTime();

  it('says today, yesterday, or the date', () => {
    const now = at(7, 12);
    expect(openedLabel(at(7, 0), now, 'en', t)).toMatch(/^recent\.openedToday /);
    expect(openedLabel(at(6, 23), now, 'en', t)).toMatch(/^recent\.openedYesterday /);
    expect(openedLabel(at(5, 12), now, 'en', t)).toMatch(/^recent\.openedOn /);
  });
});
