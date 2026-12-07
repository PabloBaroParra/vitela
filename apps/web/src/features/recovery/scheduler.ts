// When autosave writes a tab's recovery copy (T-275): a little after the
// last edit, never twice at once for one tab, and at once when the page is
// being hidden. Keys are document tabs; `run` takes and stores the copy.
//
// - Debounced: each touch moves the run to `delay` after it, but never
//   later than `maxWait` after the first touch since the last run, so a
//   user who never pauses still gets a copy.
// - One run per key at a time: a touch while a run is going is not lost —
//   the key runs once more after it, for the edits that run did not see.
//   A run that fails is just over; the next touch tries again.
// - `flush` runs every waiting key now (the page is going to the
//   background, or away). A key still running with touches waiting runs
//   again as soon as it ends.
// - `cancel` drops what waits and settles once a running run has ended, so
//   a caller can delete the copy knowing no write lands after it.
//
// No React, no storage: timers only (Vitest's fake ones in the tests).

export interface SchedulerOptions {
  /** How long after the last touch a key runs, in ms. */
  readonly delay: number;
  /** The longest a touched key waits, in ms, however often it is touched again. */
  readonly maxWait: number;
  readonly run: (key: number) => Promise<void>;
}

export interface Scheduler {
  /** Key `key` has something new to keep. */
  touch(key: number): void;
  /** Runs every touched key now (see the top of this file). */
  flush(): void;
  /** Drops `key`'s waiting run; settles once its running one, if any, has ended. */
  cancel(key: number): Promise<void>;
}

interface KeyState {
  timer: ReturnType<typeof setTimeout> | undefined;
  /** Touched since the last run started. */
  pending: boolean;
  /** When the first of those touches came. */
  firstTouch: number | undefined;
  running: Promise<void> | undefined;
  /** A flush came while it ran: run again at once when it ends, not after the delay. */
  flushAfter: boolean;
}

export function createScheduler({ delay, maxWait, run }: SchedulerOptions): Scheduler {
  const keys = new Map<number, KeyState>();
  const stateOf = (key: number): KeyState => {
    let state = keys.get(key);
    if (!state) {
      state = { timer: undefined, pending: false, firstTouch: undefined, running: undefined, flushAfter: false };
      keys.set(key, state);
    }
    return state;
  };
  const clearTimer = (state: KeyState) => {
    if (state.timer !== undefined) clearTimeout(state.timer);
    state.timer = undefined;
  };

  const start = (key: number, state: KeyState) => {
    clearTimer(state);
    state.pending = false;
    state.firstTouch = undefined;
    state.flushAfter = false;
    const running = run(key)
      .catch(() => {})
      .finally(() => {
        if (keys.get(key) !== state || state.running !== running) return;
        state.running = undefined;
        if (!state.pending) return;
        if (state.flushAfter) start(key, state);
        else arm(key, state);
      });
    state.running = running;
  };

  const arm = (key: number, state: KeyState) => {
    clearTimer(state);
    const now = Date.now();
    state.firstTouch ??= now;
    const due = Math.min(now + delay, state.firstTouch + maxWait);
    state.timer = setTimeout(() => {
      state.timer = undefined;
      if (!state.running) start(key, state);
    }, due - now);
  };

  return {
    touch(key) {
      const state = stateOf(key);
      state.pending = true;
      if (state.running) {
        state.firstTouch ??= Date.now();
        return;
      }
      arm(key, state);
    },
    flush() {
      for (const [key, state] of keys) {
        if (!state.pending) continue;
        if (state.running) state.flushAfter = true;
        else start(key, state);
      }
    },
    async cancel(key) {
      const state = keys.get(key);
      if (!state) return;
      keys.delete(key);
      clearTimer(state);
      state.pending = false;
      await state.running;
    },
  };
}
