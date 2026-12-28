// What a button does to the selected content, in the "Edit content" mode, once
// what is still typed for it in the panel's fields has gone in.
//
// That is a step of its own, after which the page is read anew: until then the
// selection has no names to go by and every button is off. So the press is
// held, and done when the selection is back, as things are then. It is let go
// when anything else is pressed on the pages, or the selection does not come
// back; an undo lets it go too (`drop`), and a save waits for it (`settled`).
// With nothing typed it is done at once.
//
// One is held at a time: another button pressed meanwhile is off, but for one
// that `joins`, done right after it (+ pressed twice).

import { useCallback, useEffect, useLayoutEffect, useRef, useState } from 'react';
import type { AnswerSlot } from './selection';
import type { ContentClipboard } from './useContentClipboard';

interface FieldsFirstInput<Parts> {
  /** The mode's containers, as they are now. */
  readonly parts: Parts;
  readonly clipboard: Pick<ContentClipboard, 'held' | 'busy' | 'touches' | 'settled'>;
  readonly queue: { readonly settled: () => Promise<unknown>; readonly notify: (message: string) => void };
}

/** The fields a press takes first. */
interface Fields {
  /** Takes what is typed, if anything; answers where its step leaves the new names. */
  readonly commit: () => AnswerSlot | null;
  /** Why what `commit` last took was refused, once it is known, or `null`. */
  readonly refusedReason: () => Promise<string | null>;
}

/** What a press does, and when it may. */
export interface Press<Parts> {
  /** Answers `false` when it could not be done: then neither is what joined it. */
  readonly act: (parts: Parts) => unknown;
  readonly isReady: (parts: Parts) => boolean;
  /** Whether it goes along with another of its kind that is held. */
  readonly joins?: boolean;
  /** What has to be done in the press itself, if it is held. */
  readonly begin?: () => void;
  /** It was let go, not done. */
  readonly letGo?: () => void;
}

/** A press held, with those that joined it. */
interface Waiting<Parts> extends Press<Parts> {
  readonly joined: Press<Parts>['act'][];
  /** `touches` when it was made. */
  readonly pressed: number;
}

export function useFieldsFirst<Parts>({ parts, clipboard, queue }: FieldsFirstInput<Parts>) {
  const { held, busy, touches, settled: clipSettled } = clipboard;
  const { settled: queueSettled, notify } = queue;
  const now = useRef(parts);
  useLayoutEffect(() => {
    now.current = parts;
  });
  const [waiting, setWaiting] = useState<Waiting<Parts> | null>(null);
  // The same, for a save asked for before the next render.
  const waits = useRef(waiting);
  const saves = useRef<(() => void)[]>([]);
  const hold = useCallback((next: Waiting<Parts> | null) => {
    waits.current = next;
    setWaiting(next);
    if (!next) for (const resolve of saves.current.splice(0)) resolve();
  }, []);
  const drop = useCallback(() => {
    waits.current?.letGo?.();
    if (waits.current) hold(null);
  }, [hold]);
  useEffect(() => drop, [drop]);

  /** Does `press` once what is typed in the fields, if anything, has gone in. */
  const first = useCallback(
    ({ commit, refusedReason }: Fields, press: Press<Parts>) => {
      const { current } = waits;
      if (current && current.pressed === touches()) {
        if (current.joins && press.joins) current.joined.push(press.act);
        return;
      }
      drop();
      const slot = commit();
      const why = refusedReason();
      const doIt = (parts: Parts) => {
        const done = press.act(parts);
        // Its step hides what was said before it.
        void why.then(async (reason) => {
          if (!reason) return;
          await clipSettled();
          await queueSettled();
          notify(reason);
        });
        return done;
      };
      if (!slot) return void doIt(now.current);
      press.begin?.();
      hold({ ...press, act: doIt, joined: [], pressed: touches() });
    },
    [drop, clipSettled, queueSettled, notify, hold, touches],
  );
  useEffect(() => {
    if (!waiting || waits.current !== waiting) return;
    if (touches() !== waiting.pressed || (!busy && !held)) return drop();
    if (busy || !waiting.isReady(parts)) return;
    if (waiting.act(parts) !== false) for (const act of waiting.joined) act(parts);
    hold(null);
  });

  return {
    first,
    drop,
    /** Settles once a press held has been done, or let go. */
    settled: useCallback(() => (waits.current ? new Promise<void>((resolve) => void saves.current.push(resolve)) : Promise.resolve()), []),
  };
}
