import { afterEach, beforeEach, describe, expect, it, vi } from 'vitest';
import { createScheduler } from './scheduler';

/** A run per call that ends only when the test says so. */
function gatedRuns() {
  const started: number[] = [];
  const gates: (() => void)[] = [];
  const run = (key: number) =>
    new Promise<void>((resolve) => {
      started.push(key);
      gates.push(resolve);
    });
  const finish = async () => {
    gates.shift()?.();
    // Let the run's settlement (and whatever it schedules) happen.
    await vi.advanceTimersByTimeAsync(0);
  };
  return { started, run, finish };
}

beforeEach(() => vi.useFakeTimers());
afterEach(() => vi.useRealTimers());

describe('autosave scheduler', () => {
  it('runs once, a delay after the last touch', async () => {
    const { started, run } = gatedRuns();
    const scheduler = createScheduler({ delay: 2000, maxWait: 15000, run });
    scheduler.touch(1);
    await vi.advanceTimersByTimeAsync(1500);
    scheduler.touch(1);
    await vi.advanceTimersByTimeAsync(1500);
    expect(started).toEqual([]);
    await vi.advanceTimersByTimeAsync(500);
    expect(started).toEqual([1]);
  });

  it('does not wait past maxWait while touches keep coming', async () => {
    const { started, run } = gatedRuns();
    const scheduler = createScheduler({ delay: 2000, maxWait: 5000, run });
    for (let elapsed = 0; elapsed < 4800; elapsed += 1200) {
      scheduler.touch(1);
      await vi.advanceTimersByTimeAsync(1200);
    }
    expect(started).toEqual([]);
    await vi.advanceTimersByTimeAsync(200);
    expect(started).toEqual([1]);
  });

  it('keeps each key to its own timer', async () => {
    const { started, run } = gatedRuns();
    const scheduler = createScheduler({ delay: 1000, maxWait: 5000, run });
    scheduler.touch(1);
    await vi.advanceTimersByTimeAsync(500);
    scheduler.touch(2);
    await vi.advanceTimersByTimeAsync(500);
    expect(started).toEqual([1]);
    await vi.advanceTimersByTimeAsync(500);
    expect(started).toEqual([1, 2]);
  });

  it('skips while a run of the same key is still going, and runs once more after it for the touches it missed', async () => {
    const { started, run, finish } = gatedRuns();
    const scheduler = createScheduler({ delay: 1000, maxWait: 5000, run });
    scheduler.touch(1);
    await vi.advanceTimersByTimeAsync(1000);
    expect(started).toEqual([1]);

    scheduler.touch(1);
    scheduler.touch(1);
    await vi.advanceTimersByTimeAsync(5000);
    expect(started).toEqual([1]);

    await finish();
    await vi.advanceTimersByTimeAsync(1000);
    expect(started).toEqual([1, 1]);
    await finish();
    await vi.advanceTimersByTimeAsync(10000);
    expect(started).toEqual([1, 1]);
  });

  it('a run that fails does not stop the next one', async () => {
    let calls = 0;
    const scheduler = createScheduler({
      delay: 1000,
      maxWait: 5000,
      run: async () => {
        calls++;
        throw new Error('quota');
      },
    });
    scheduler.touch(1);
    await vi.advanceTimersByTimeAsync(1000);
    scheduler.touch(1);
    await vi.advanceTimersByTimeAsync(1000);
    expect(calls).toBe(2);
  });

  it('flush runs every waiting key at once (the page is being hidden)', async () => {
    const { started, run } = gatedRuns();
    const scheduler = createScheduler({ delay: 2000, maxWait: 15000, run });
    scheduler.touch(1);
    scheduler.touch(2);
    scheduler.flush();
    expect(started).toEqual([1, 2]);
    await vi.advanceTimersByTimeAsync(5000);
    expect(started).toEqual([1, 2]);
  });

  it('flush leaves a key that is running and has nothing new alone, and runs one with missed touches as soon as it ends', async () => {
    const { started, run, finish } = gatedRuns();
    const scheduler = createScheduler({ delay: 2000, maxWait: 15000, run });
    scheduler.touch(1);
    scheduler.touch(2);
    scheduler.flush();
    scheduler.touch(2);
    scheduler.flush();
    expect(started).toEqual([1, 2]);
    await finish();
    await finish();
    expect(started).toEqual([1, 2, 2]);
  });

  it('flush runs nothing that was never touched', () => {
    const { started, run } = gatedRuns();
    createScheduler({ delay: 2000, maxWait: 15000, run }).flush();
    expect(started).toEqual([]);
  });

  it('cancel drops a waiting run and settles once a running one has ended', async () => {
    const { started, run, finish } = gatedRuns();
    const scheduler = createScheduler({ delay: 1000, maxWait: 5000, run });
    scheduler.touch(1);
    scheduler.touch(2);
    await vi.advanceTimersByTimeAsync(1000);
    expect(started).toEqual([1, 2]);

    scheduler.touch(1);
    let settled = false;
    void scheduler.cancel(1).then(() => (settled = true));
    await vi.advanceTimersByTimeAsync(0);
    expect(settled).toBe(false);
    await finish();
    expect(settled).toBe(true);
    await vi.advanceTimersByTimeAsync(5000);
    // The touch made before the cancel is dropped with it.
    expect(started).toEqual([1, 2]);
  });

  it('cancel of a key with nothing running settles at once', async () => {
    const { run } = gatedRuns();
    const scheduler = createScheduler({ delay: 1000, maxWait: 5000, run });
    scheduler.touch(3);
    await expect(scheduler.cancel(3)).resolves.toBeUndefined();
  });
});
