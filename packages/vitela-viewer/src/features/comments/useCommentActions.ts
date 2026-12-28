// What the comments panel does to a thread: reply, edit its text, resolve or
// reopen it, delete it with its replies. Each is one step of the viewer's
// queue of edits, which names the thread by the id of its comment, and goes in
// even when the viewer goes away meanwhile. The rules are the core's: a reply
// has no author and no date, as in the Linux shell. Container logic only.
//
// One text is open at a time, a reply or the comment's own, and stays open
// wherever the focus goes. It is sent by its button or Ctrl/Cmd+Enter, and as
// other open fields are, by what would lose it or miss it: a save, opening
// another one, the panel closing. Until it is in, it is kept here behind the
// one open: refused, it opens again once that one is done. The document counts
// as unsaved while one says something. It goes with its comment (an undo, its
// page deleted).

import { useCallback, useContext, useEffect, useLayoutEffect, useRef, useState } from 'react';
import { ANNOTATION_NOT_FOUND, UNSUPPORTED_OPERATION, errorKind, type AnnotationEdit, type DocumentHandle, type Edit, type Engine } from '@vitela/core';
import { useT } from '../../i18n/LocaleContext';
import type { useAnnotationEdits } from '../annotations/useAnnotationEdits';
import { refusedWith } from '../content/contentEdits';
import { useSaveSends } from '../save/MarkDirtyContext';
import { OutlivingStepsContext } from '../save/outlivingSteps';

export interface OpenText {
  /** The comment it is of (`CommentEntry.id`). */
  readonly id: number;
  readonly kind: 'reply' | 'edit';
  /** What it opened with. */
  readonly base: string;
  readonly draft: string;
  /** On its way: it takes no more typing. */
  readonly sending: boolean;
}

export type CommentActions = ReturnType<typeof useCommentActions>;

/** Whether sending `text` would change anything. */
export function saysSomething({ kind, base, draft }: OpenText): boolean {
  return kind === 'reply' ? draft.trim() !== '' : draft !== base;
}

const sameText = (a: OpenText) => (b: OpenText) => a.id === b.id && a.kind === b.kind;

/**
 * `shown`: whether the panel is. `listed`: the ids of the comments there are;
 * `null` while they are being read or could not be.
 */
export function useCommentActions(
  { allowed, apply }: Pick<ReturnType<typeof useAnnotationEdits>, 'allowed' | 'apply'>,
  engine: Engine,
  handle: DocumentHandle,
  shown: boolean,
  listed: ReadonlySet<number> | null,
) {
  const t = useT();
  const outliving = useContext(OutlivingStepsContext);
  /** The one open, then the ones sent or refused behind it: one of a kind for each comment. */
  const [texts, setTexts] = useState<readonly OpenText[]>([]);
  /** Ahead of the re-render: a save may send it right after a key. */
  const now = useRef(texts);
  const put = useCallback((next: readonly OpenText[]) => {
    now.current = next;
    setTexts(next);
  }, []);
  const drop = useCallback((text: OpenText) => put(now.current.filter((one) => !sameText(text)(one))), [put]);
  /** A text whose step was refused: open, unless another one that says something is. */
  const giveBack = useCallback(
    (text: OpenText) => {
      const back = { ...text, sending: false };
      const [first, ...behind] = now.current.filter((one) => !sameText(text)(one));
      const busy = first && (first.sending || saysSomething(first));
      put(busy ? [first, back, ...behind] : [back, ...behind]);
    },
    [put],
  );
  const [said, setSaid] = useState<{ readonly key: number; readonly text: string } | null>(null);
  /** The comment last replied to: its replies unfold at each. */
  const [replied, setReplied] = useState<{ readonly id: number; readonly times: number } | null>(null);

  /** `options`: what else the step does; `done`: what is said once it is in. */
  const step = useCallback(
    async (edit: AnnotationEdit, done: () => string, options: { before?: () => Promise<void>; after?: () => Promise<void> } = {}) => {
      const { before, after } = options;
      const explain = (error: unknown) => {
        const kind = errorKind(error);
        if (kind === ANNOTATION_NOT_FOUND) return t('comments.gone');
        return kind === UNSUPPORTED_OPERATION ? t('comments.locked') : null;
      };
      const refine = before && (async (edit: Edit) => (await before(), edit));
      const ending = apply(() => edit, [], after, { explain, refine, outlives: true });
      outliving.add(handle, ending.then(refusedWith));
      const outcome = await ending;
      if (outcome.status === 'changed') setSaid((last) => ({ key: (last?.key ?? 0) + 1, text: done() }));
      return outcome;
    },
    [apply, outliving, handle, t],
  );

  const deliver = useCallback(
    async (text: OpenText) => {
      const { id, kind, draft: contents } = text;
      put(now.current.map((one) => (sameText(text)(one) ? { ...one, sending: true } : one)));
      const reply = kind === 'reply';
      const outcome = await step({ kind: reply ? 'addCommentReply' : 'setCommentText', id, contents }, () => t(reply ? 'comments.replied' : 'comments.edited'));
      if (outcome.status === 'changed' && reply) setReplied((last) => ({ id, times: (last?.times ?? 0) + 1 }));
      if (outcome.status === 'changed' || (outcome.status === 'failed' && outcome.kind === ANNOTATION_NOT_FOUND)) drop(text);
      else giveBack(text);
    },
    [put, step, drop, giveBack, t],
  );
  const send = useCallback(() => {
    const [text] = now.current;
    if (text && !text.sending && saysSomething(text)) void deliver(text);
  }, [deliver]);
  /** Closes the one open: sent when it says something. */
  const leave = useCallback(() => {
    const [text] = now.current;
    if (text && !saysSomething(text)) drop(text);
    else send();
  }, [send, drop]);

  // One on its way ends with its own answer, and is looked at again if it comes back.
  useEffect(() => {
    if (!listed) return;
    const left = now.current.filter(({ id, sending }) => sending || listed.has(id));
    if (left.length < now.current.length) put(left);
  }, [texts, listed, put]);

  useSaveSends(send, texts.some(saysSomething));
  useEffect(() => {
    if (!shown) leave();
  }, [shown, leave]);
  const sendAll = useRef(() => {});
  useLayoutEffect(() => {
    sendAll.current = () => now.current.filter((text) => !text.sending && saysSomething(text)).forEach((text) => void deliver(text));
  });
  // In the layout cleanup: the screen shown next looks for the steps to wait for as it mounts.
  useLayoutEffect(() => () => sendAll.current(), []);

  /** How many comments the panel lists; `null` when it cannot be told. */
  const countListed = () => engine.commentThreads(handle).then((threads) => threads.length, () => null);

  return {
    allowed,
    open: texts[0] ?? null,
    said,
    replied,
    /** Opens a text over `base`, or as it was left; the one of a button pressed again closes. */
    onOpen: (id: number, kind: OpenText['kind'], base: string) => {
      const asked: OpenText = { id, kind, base, draft: base, sending: false };
      const [first] = now.current;
      leave();
      if (first && sameText(asked)(first)) return;
      const kept = now.current.find(sameText(asked));
      put([kept ?? asked, ...now.current.filter((one) => one !== kept)]);
    },
    onType: (draft: string) => {
      const [first, ...behind] = now.current;
      if (first && !first.sending) put([{ ...first, draft }, ...behind]);
    },
    /** The button and its key: a text left as it was just closes, and a blank reply waits for words. */
    onSend: () => (now.current[0]?.kind === 'edit' ? leave() : send()),
    onCancel: () => put(now.current.slice(1)),
    onResolve: (id: number, resolved: boolean) =>
      void step({ kind: 'setCommentResolved', id, resolved }, () => t(resolved ? 'comments.nowResolved' : 'comments.reopened')),
    /** With its texts not sent, and with what the core takes along: the comments grouped with it. */
    onDelete: (id: number) => {
      const its = now.current.filter((text) => text.id === id && !text.sending);
      its.forEach(drop);
      let before: number | null = null;
      let count = 0;
      const done = () => (count > 0 ? t('comments.deletedGrouped', { count }) : t('comments.deleted'));
      void step({ kind: 'removeCommentThread', id }, done, {
        before: async () => void (before = await countListed()),
        after: async () => {
          const left = await countListed();
          if (before !== null && left !== null) count = before - left - 1;
        },
      }).then(({ status }) => {
        if (status !== 'changed') its.filter(saysSomething).forEach(giveBack);
      });
    },
  };
}
