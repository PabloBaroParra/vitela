// Container of Duplicate in the "Edit content" mode: a copy of the group or
// the one item selected, a step right and down on its page, selected
// afterwards. As in the Linux shell it is the clipboard's copy and paste over
// a clip of its own, one undo step: neither the session's clip nor the
// system clipboard changes. Linux asks no text-extraction permission for it;
// here the mode itself needs that one, so the copy's asking refuses nothing
// more.
//
// - Asked again before the copy is in and selected, it does nothing: the
//   same items would be copied twice to one place. The clipboard's `busy`
//   and `startClip` hold it off, and a button's click whose press began
//   before that is dropped too (`useDuplicatePress`).
// - Nothing is asked while an editor is open (what is typed stays) or the
//   pointer is down on the content (a drag, a handle, a marquee).
// - The copy is selected unless the user did something else on the pages
//   meanwhile (`touches`), or is dragging the original by then: then what
//   was selected is found again where it was, and nothing is said. Nothing
//   is said either once the mode was left.
// - The buttons it is asked from may go, or be off while it runs; once it is
//   over a focus left nowhere goes back there, or to the pages.

import { useCallback, useEffect, useLayoutEffect, useRef, useState } from 'react';
import { errorMessage, type DocumentHandle, type DocumentInfo, type Engine } from '@vitela/core';
import { useT } from '../../i18n/LocaleContext';
import { sentence } from '../../ui/text';
import { pageKey } from '../annotations/useAnnotationEdits';
import { changed, type ContentQueue } from './contentEdits';
import { duplicateLanding } from './duplicate';
import { membersOf } from './selection';
import type { ContentClipboard } from './useContentClipboard';
import type { ContentGroupState } from './useContentGroup';
import { useDuplicatePress } from './useDuplicatePress';

interface ContentDuplicateInput {
  readonly engine: Engine;
  readonly handle: DocumentHandle;
  readonly info: Pick<DocumentInfo, 'pages' | 'pageIds'>;
  readonly active: boolean;
  readonly group: ContentGroupState;
  readonly queue: ContentQueue;
  readonly clipboard: ContentClipboard;
  /** Whether a run, a paragraph or a new line is being typed. */
  readonly typing: boolean;
  /** Gives the keyboard back to the pages. */
  readonly focusPages: () => void;
}

export function useContentDuplicate({ engine, handle, info, active, group, queue, clipboard, typing, focusPages }: ContentDuplicateInput) {
  const t = useT();
  const { held, busy, startClip, endClip, touches, forget, say } = clipboard;
  const { followPasted, followKept } = group;
  const { apply, notify } = queue;
  /** From the press until the copy is selected (or refused). */
  const [asked, setAsked] = useState(false);
  const canDuplicate = active && !!held && !busy && !typing;
  // Read through a ref: a copy that comes back later sees what holds then.
  const now = useRef({ held, pending: queue.pending, running: false });
  useLayoutEffect(() => {
    now.current = { held, pending: queue.pending, running: asked && busy };
  });
  const press = useDuplicatePress(active, useCallback(() => now.current.running, []));
  const mounted = useRef(true);
  useEffect(() => {
    mounted.current = true;
    return () => {
      mounted.current = false;
    };
  }, []);

  const askedFrom = useRef<HTMLElement | null>(null);
  const duplicate = useCallback(() => {
    if (!canDuplicate || !held || press.onContent() || !startClip()) return;
    const { pageIndex, items } = held;
    const expected = pageKey(info, pageIndex);
    const page = info.pages[pageIndex];
    const focused = document.activeElement;
    askedFrom.current = focused instanceof HTMLElement && focused !== document.body ? focused : null;
    setAsked(true);
    forget();
    const pressed = touches();
    engine
      .copyContentSelection(handle, pageIndex, membersOf(items))
      .then(
        async (clip) => {
          if (!mounted.current || !page) return;
          const { at, rect } = duplicateLanding(clip, page);
          const shown = now.current.held;
          // An undo asked for meanwhile runs first: what it leaves is not known here.
          const following = !now.current.pending;
          if (following && shown && touches() !== pressed) followKept(shown);
          else if (following && shown) followPasted(pageIndex, rect, { shown, inUse: press.onContent });
          const outcome = await apply((session) => {
            if (pageKey(session.info, pageIndex) !== expected) throw new Error(t('content.duplicatePageChanged'));
            return { kind: 'pasteContent', page: pageIndex, clip, at };
          });
          if (changed(outcome) && touches() === pressed && !press.onContent()) say(t('content.duplicated', { count: items.length }));
        },
        (error: unknown) => notify(sentence(errorMessage(error))),
      )
      .finally(endClip);
  }, [canDuplicate, held, press, startClip, endClip, touches, forget, say, info, engine, handle, followKept, followPasted, apply, notify, t]);

  const duplicateByButton = useCallback(() => {
    if (!press.tooSoon()) duplicate();
  }, [press, duplicate]);

  useEffect(() => {
    if (!asked || busy) return;
    setAsked(false);
    const from = askedFrom.current;
    askedFrom.current = null;
    const nowhere = () => !document.activeElement || document.activeElement === document.body;
    if (!from || !nowhere()) return;
    from.focus({ preventScroll: true });
    if (nowhere()) focusPages();
  }, [asked, busy, focusPages]);

  return {
    canDuplicate,
    /** The key's. */
    duplicate,
    /** A button's: drops a click that began while the copy before was on its way. */
    duplicateByButton,
    /** Whether the key is Duplicate's now: something is selected, or a copy is on its way. */
    ownsKey: active && (!!held || asked),
    /** Whether a copy is on its way: a drag let go now would move it instead of the original. */
    duplicating: asked,
  };
}

export type ContentDuplicate = ReturnType<typeof useContentDuplicate>;
