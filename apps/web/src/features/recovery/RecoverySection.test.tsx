import { cleanup, fireEvent, render, screen, waitFor, within } from '@testing-library/react';
import { afterEach, describe, expect, it, vi } from 'vitest';
import { LocaleProvider } from '@vitela/viewer';
import { recoveryOffers, type ClaimedCopy } from './autosave';
import { memoryRecoveryStorage, type RecoveryMeta, type RecoveryStorage } from './recoveryStore';
import { RecoverySection } from './RecoverySection';

afterEach(cleanup);

const NOON = new Date(2026, 11, 7, 12, 30).getTime();

const meta = (id: string, savedAt: number, owner = 'dead', pageCount = 2): RecoveryMeta => ({
  id,
  owner,
  name: `${id}.pdf`,
  pageCount,
  savedAt,
  size: 1,
  breaksSignatures: false,
});

async function offersOf(entries: RecoveryMeta[], live: string[] = ['me']) {
  const storage = memoryRecoveryStorage();
  for (const entry of entries) await storage.put(entry, new Uint8Array([entry.savedAt % 256]));
  const liveness = { session: 'me', liveSessions: async () => new Set(live) };
  return { storage, offers: recoveryOffers(storage, liveness) };
}

describe('RecoverySection', () => {
  it('shows nothing while no copy was left behind', async () => {
    const { offers } = await offersOf([meta('mine', NOON, 'me')]);
    const { container } = render(<RecoverySection offers={offers} onRecover={() => {}} />);
    await new Promise((resolve) => setTimeout(resolve, 0));
    expect(container.innerHTML).toBe('');
  });

  it('lists each copy left behind, newest first, with its pages and when it was saved', async () => {
    const { offers } = await offersOf([meta('older', NOON - 60_000, 'dead', 1), meta('newer', NOON), meta('open', NOON, 'alive')], ['me', 'alive']);
    render(<RecoverySection offers={offers} onRecover={() => {}} now={() => NOON} />);
    const list = await screen.findByRole('list', { name: 'Recover unsaved work' });
    const items = within(list).getAllByRole('listitem');
    expect(items.map((item) => within(item).getByText(/\.pdf$/).textContent)).toEqual(['newer.pdf', 'older.pdf']);
    expect(within(items[1]!).getByText(/^1 page · Copy saved today, /)).toBeTruthy();
    expect(within(items[0]!).getByRole('button', { name: 'Recover newer.pdf' })).toBeTruthy();
    expect(within(items[0]!).getByRole('button', { name: 'Discard the recovered copy of newer.pdf' })).toBeTruthy();
  });

  it('recovers a copy only on its click: claimed for this window, handed over, and gone from the list', async () => {
    const { storage, offers } = await offersOf([meta('a', NOON), meta('b', NOON - 1)]);
    const onRecover = vi.fn<(copy: ClaimedCopy) => void>();
    render(<RecoverySection offers={offers} onRecover={onRecover} />);
    await screen.findByRole('button', { name: 'Recover a.pdf' });
    expect(onRecover).not.toHaveBeenCalled();

    fireEvent.click(screen.getByRole('button', { name: 'Recover a.pdf' }));
    await waitFor(() => expect(onRecover).toHaveBeenCalledTimes(1));
    expect(onRecover.mock.calls[0]![0].meta).toMatchObject({ id: 'a', owner: 'me' });
    expect(onRecover.mock.calls[0]![0].bytes).toBeInstanceOf(Uint8Array);
    await waitFor(() => expect(screen.queryByRole('button', { name: 'Recover a.pdf' })).toBeNull());
    expect(screen.getByRole('button', { name: 'Recover b.pdf' })).toBeTruthy();
    expect((await storage.list()).find((entry) => entry.id === 'a')?.owner).toBe('me');
  });

  it('discards a copy for good', async () => {
    const { storage, offers } = await offersOf([meta('a', NOON)]);
    const { container } = render(<RecoverySection offers={offers} onRecover={() => {}} />);
    fireEvent.click(await screen.findByRole('button', { name: 'Discard the recovered copy of a.pdf' }));
    await waitFor(() => expect(container.innerHTML).toBe(''));
    expect(await storage.list()).toEqual([]);
  });

  it('says so when another window recovered the copy first, and drops it from the list', async () => {
    const { storage, offers } = await offersOf([meta('a', NOON), meta('b', NOON - 1)]);
    render(<RecoverySection offers={offers} onRecover={() => {}} />);
    await screen.findByRole('button', { name: 'Recover a.pdf' });
    await storage.remove('a');
    fireEvent.click(screen.getByRole('button', { name: 'Recover a.pdf' }));
    expect(await screen.findByText('The copy of a.pdf was already recovered in another window.')).toBeTruthy();
    expect(screen.queryByRole('button', { name: 'Recover a.pdf' })).toBeNull();
  });

  it('says so on its row when a copy cannot be read, and keeps it', async () => {
    const { storage } = await offersOf([meta('a', NOON)]);
    const failing: RecoveryStorage = { ...storage, setOwner: () => Promise.reject(new Error('blocked')) };
    const offers = recoveryOffers(failing, { session: 'me', liveSessions: async () => new Set(['me']) });
    render(<RecoverySection offers={offers} onRecover={() => {}} />);
    fireEvent.click(await screen.findByRole('button', { name: 'Recover a.pdf' }));
    expect(await screen.findByText('The recovered copy of a.pdf could not be read. It was kept for the next start.')).toBeTruthy();
    expect(screen.getByRole('button', { name: 'Recover a.pdf' })).toBeTruthy();
  });

  it('keeps Recover off while documents cannot be opened yet, and Discard on', async () => {
    const { offers } = await offersOf([meta('a', NOON)]);
    render(<RecoverySection offers={offers} onRecover={() => {}} disabled />);
    expect(((await screen.findByRole('button', { name: 'Recover a.pdf' })) as HTMLButtonElement).disabled).toBe(true);
    expect((screen.getByRole('button', { name: 'Discard the recovered copy of a.pdf' }) as HTMLButtonElement).disabled).toBe(false);
  });

  it('speaks Spanish', async () => {
    const { offers } = await offersOf([meta('a', NOON)]);
    render(
      <LocaleProvider locale="es">
        <RecoverySection offers={offers} onRecover={() => {}} now={() => NOON} />
      </LocaleProvider>,
    );
    expect(await screen.findByRole('heading', { name: 'Recuperar el trabajo sin guardar' })).toBeTruthy();
    expect(screen.getByRole('button', { name: 'Recuperar a.pdf' })).toBeTruthy();
    expect(screen.getByRole('button', { name: 'Descartar la copia recuperada de a.pdf' })).toBeTruthy();
    expect(screen.getByText(/^2 páginas · Copia guardada hoy, /)).toBeTruthy();
  });
});
