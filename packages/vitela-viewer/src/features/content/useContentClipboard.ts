// Container of the content clipboard (B26 T-262): Copy, Cut and Paste in the
// "Edit content" mode's status row, and Ctrl/⌘ + C, X, V while the mode is
// on — over the group (`useContentGroup`) or the one item selected. The
// clip is the session's (`clipStore`), so it pastes onto any page of any
// document opened after it.
//
// The rules are the core's: what a copy refuses (`copyContentSelection`,
// the text-extraction permission; a cut's own permission first), how a paste
// is written and validated (`pasteContent`, one undo step), where a clip
// came from (its `fromEncrypted`, handed back unchanged). Here, as the native
// shells decide it:
//
// - A cut is the copy for a cut, then the removal as one step: the clip is
//   kept only once the removal is in, as `pdf-ffi`'s `cut_content_selection`
//   hands one back only then.
// - A paste goes where the pointer is over a page (a key press), else to the
//   place the clip was copied from on the first page in view (the button),
//   as the Windows shell does; what it added is selected once the page is
//   read again, so a drag moves the whole paste — still one step.
// - Nothing is asked while a step runs, a copy, a cut or a duplicate is still
//   running (`clipping`: a second cut, or a group delete, would remove the same ids
//   again), or an edited item is still to be found again: ids are valid
//   only for the read they came from. A key pressed meanwhile is the browser's.
// - Keys are the window's while the mode is on and focus is in the editor,
//   never in a text field or one of its dialogs; a copy or cut with nothing
//   selected, and a paste with no clip, are left to the browser. So is a
//   paste while a picture on the system clipboard would be newer than the
//   clip (`ClipStore.pictureIsNewer`): its `paste` event, which comes before
//   the key is let go, says whether there is one (`usePastePicture` takes it);
//   if not, the clip is pasted.
// - A copy or cut that lands also puts the copied text on the operating
//   system's clipboard (`plainTextOf`, best effort through
//   `beginSystemText`), so it pastes into other apps; a paste here still
//   pastes the clip, never that text. The write is begun in the press,
//   before anything is waited on (Safari refuses one begun later), and given
//   the text once the copy (and a cut's removal) is in, or failed. Every
//   write begun is settled, so none is left waiting. Text that did not get
//   there is said to be pasted only here.

import { useCallback, useEffect, useRef, useState } from 'react';
import { errorMessage, type DocumentHandle, type DocumentInfo, type Engine } from '@vitela/core';
import { useT } from '../../i18n/LocaleContext';
import { sentence } from '../../ui/text';
import { holdsPicture } from '../paste/pastedPicture';
import { pageKey } from '../annotations/useAnnotationEdits';
import { WHOLE_DOCUMENT, type EditorScope } from '../document/editorScope';
import type { ClipStore } from './clipStore';
import { changed, type ContentQueue } from './contentEdits';
import { plainTextOf } from './plainText';
import { clipboardAction, membersOf, pastedRect, pastePoint, type PagePointer } from './selection';
import type { ContentGroupState, Held } from './useContentGroup';
import type { ContentMode } from './useContentMode';
import { beginSystemText, type SystemTextStarter, type SystemTextWrite } from './systemClipboard';

interface ContentClipboardInput {
  readonly engine: Engine;
  readonly handle: DocumentHandle;
  readonly info: Pick<DocumentInfo, 'pages' | 'pageIds'>;
  readonly content: ContentMode;
  readonly group: ContentGroupState;
  readonly queue: ContentQueue;
  readonly store: ClipStore;
  /** Where the pointer is over a page now, or `null`. */
  readonly pointer: () => PagePointer | null;
  /** The positions on screen now, or `null` before the first layout. */
  readonly visible: { readonly first: number; readonly last: number } | null;
  /** Whose keys the editor takes. */
  readonly scope?: EditorScope;
  /** Begins putting a copy's text on the system clipboard, inside the press; the browser's Clipboard API by default. */
  readonly beginWrite?: SystemTextStarter;
}

export function useContentClipboard({ engine, handle, info, content, group, queue, store, pointer, visible, scope = WHOLE_DOCUMENT, beginWrite = beginSystemText }: ContentClipboardInput) {
  const t = useT();
  const pageChanged = t('content.clipboardPageChanged');
  // Two presses in one render see the same `clipping`: the ref holds the second off.
  const [clipping, setClipping] = useState(false);
  const clippingNow = useRef(false);
  /** Called once the copy, cut or duplicate now running ends: what a save waits for. */
  const waiting = useRef<(() => void)[]>([]);
  const settled = useCallback(
    () => (clippingNow.current ? new Promise<void>((resolve) => void waiting.current.push(resolve)) : Promise.resolve()),
    [],
  );
  const startClip = useCallback(() => {
    if (clippingNow.current) return false;
    clippingNow.current = true;
    setClipping(true);
    return true;
  }, []);
  const endClip = useCallback(() => {
    clippingNow.current = false;
    setClipping(false);
    for (const resolve of waiting.current.splice(0)) resolve();
  }, []);
  const busy = queue.pending || content.following || group.following || clipping;
  const held: Held | null = group.group
    ? { pageIndex: group.group.pageIndex, items: group.group.items, grouped: true }
    : content.selected
      ? { pageIndex: content.selected.pageIndex, items: [content.selected.item], grouped: false }
      : null;
  const { clip, keep, textWritten, pictureIsNewer } = store;
  const { notify, apply } = queue;
  const [message, setMessage] = useState<string | null>(null);
  const canCopy = content.active && !!held && !busy;
  const canPaste = content.active && !!clip && !busy;

  /** Gives `system` the `text` and says `done`, and once known that the text did not get there. */
  const sayTaken = useCallback(
    (done: string, system: SystemTextWrite, text: string) => {
      system.resolve(text);
      setMessage(done);
      if (!text) return;
      // Not over what was said since.
      void system.written.then((there) => there || setMessage((said) => (said === done ? `${done} ${t('content.insideOnly')}` : said)));
    },
    [t],
  );

  /** `begun`: the system clipboard's write, if the press that asked for it is over. */
  const copy = useCallback((begun?: SystemTextWrite) => {
    if (!canCopy || !held || !startClip()) return begun?.reject(new Error('Nothing was asked for.'));
    const { pageIndex, items } = held;
    // Begun before anything is waited on: inside the key press or click.
    const system = begun ?? beginWrite();
    engine
      .copyContentSelection(handle, pageIndex, membersOf(items))
      .then(
        (copied) => {
          keep(copied);
          void system.written.then((there) => there && textWritten(copied));
          sayTaken(t('content.copied', { count: items.length }), system, plainTextOf(items, info.pages[pageIndex]?.rotationDegrees));
        },
        (error: unknown) => notify(sentence(errorMessage(error))),
      )
      .finally(() => {
        // A copy that did not land leaves the system clipboard as it was.
        system.reject(new Error('Nothing was copied.'));
        endClip();
      });
  }, [canCopy, held, startClip, endClip, info, engine, handle, keep, textWritten, beginWrite, notify, t, sayTaken]);

  const { clear: clearSingle } = content;
  const { clear: clearGroup, followPasted } = group;
  const cut = useCallback((begun?: SystemTextWrite) => {
    if (!canCopy || !held || !startClip()) return begun?.reject(new Error('Nothing was asked for.'));
    const { pageIndex, items } = held;
    const expected = pageKey(info, pageIndex);
    const members = membersOf(items);
    // Begun before anything is waited on: inside the key press or click.
    const system = begun ?? beginWrite();
    engine
      .copyContentSelection(handle, pageIndex, members, true)
      .then(async (copied) => {
        clearGroup();
        clearSingle();
        const outcome = await apply((session) => {
          if (pageKey(session.info, pageIndex) !== expected) throw new Error(pageChanged);
          return { kind: 'removeContentSelection', page: pageIndex, members };
        });
        if (changed(outcome)) {
          keep(copied);
          void system.written.then((there) => there && textWritten(copied));
          sayTaken(t('content.cutDone', { count: items.length }), system, plainTextOf(items, info.pages[pageIndex]?.rotationDegrees));
        }
      }, (error: unknown) => notify(sentence(errorMessage(error))))
      // Busy until the removal is in (or refused): a second cut would remove the same ids.
      .finally(() => {
        // A cut that did not land leaves the system clipboard as it was.
        system.reject(new Error('Nothing was cut.'));
        endClip();
      });
  }, [canCopy, held, startClip, endClip, info, engine, handle, clearGroup, clearSingle, apply, keep, textWritten, beginWrite, notify, t, pageChanged, sayTaken]);

  /** Pastes the clip: at the pointer over a page when `atPointer`, else where it was copied from on the first page in view. */
  const paste = useCallback(
    (atPointer = false) => {
      if (!canPaste || !clip) return;
      const target = pastePoint(clip, atPointer ? pointer() : null, visible?.first ?? 0, info.pages);
      if (!target) return;
      const { pageIndex, at } = target;
      const expected = pageKey(info, pageIndex);
      clearSingle();
      clearGroup();
      followPasted(pageIndex, pastedRect(at, clip, info.pages[pageIndex]?.rotationDegrees ?? 0));
      void apply((session) => {
        if (pageKey(session.info, pageIndex) !== expected) throw new Error(pageChanged);
        return { kind: 'pasteContent', page: pageIndex, clip, at };
      }).then((outcome) => changed(outcome) && setMessage(t('content.pasted', { page: pageIndex + 1 })));
    },
    [canPaste, clip, pointer, visible, info, clearSingle, clearGroup, followPasted, apply, t, pageChanged],
  );

  // Ctrl/⌘ + C, X, V while the mode is on, read through a ref so the listener stays put.
  // Only what may be pressed now is taken: while busy the key is the browser's, not eaten.
  const actions = useRef({ copy, cut, paste, canCopy, canPaste });
  useEffect(() => {
    actions.current = { copy, cut, paste, canCopy, canPaste };
  });
  const { active } = content;
  useEffect(() => {
    if (!active) return;
    /** A paste key was left to the browser, for its `paste` to say what there is. */
    let asked = false;
    const onAnswer = (event: Event) => {
      if (!asked) return;
      asked = false;
      if (event.type === 'paste') {
        if (event.defaultPrevented || holdsPicture((event as ClipboardEvent).clipboardData)) return;
        event.preventDefault();
      }
      if (actions.current.canPaste) actions.current.paste(true);
    };
    const onKey = (event: KeyboardEvent) => {
      if (!scope.ownsEvent(event.target) || scope.modalOpen()) return;
      const action = clipboardAction(event, window.getSelection());
      const now = actions.current;
      if (!action || (action === 'paste' ? !now.canPaste : !now.canCopy)) return;
      if (action === 'paste' && pictureIsNewer()) {
        asked = true;
        return;
      }
      event.preventDefault();
      if (action === 'copy') now.copy();
      else if (action === 'cut') now.cut();
      else now.paste(true);
    };
    window.addEventListener('keydown', onKey);
    window.addEventListener('paste', onAnswer);
    window.addEventListener('keyup', onAnswer);
    return () => {
      window.removeEventListener('keydown', onKey);
      window.removeEventListener('paste', onAnswer);
      window.removeEventListener('keyup', onAnswer);
    };
  }, [active, scope, pictureIsNewer]);
  /** Whether a paste bringing `data` is the clip's: there is one, and no newer picture. */
  const comesFirst = useCallback(
    (data: DataTransfer | null) => active && clip !== null && !(holdsPicture(data) && pictureIsNewer()),
    [active, clip, pictureIsNewer],
  );

  /** Counts the presses on the pages, and the mode turned on or off (each forgets what was said). */
  const pressCount = useRef(0);
  const forget = useCallback(() => {
    pressCount.current += 1;
    setMessage(null);
  }, []);
  // Leaving the mode drops what it said; turning it on, what a step that ended meanwhile said.
  useEffect(() => forget(), [active, forget]);
  const touches = useCallback(() => pressCount.current, []);

  return {
    /** Whether a copy, a cut or a duplicate is still running: nothing else is asked of the selection meanwhile. */
    clipping,
    /** Settles once the copy, cut or duplicate running now has ended, its step included; at once with none. */
    settled,
    canCopy,
    canPaste,
    copy,
    cut,
    paste,
    /** Begins the system clipboard's write for a `copy` or a `cut` still to come; called in the press itself. */
    beginText: beginWrite,
    /** What the last copy, cut or paste said, until the next press on a page; `null` otherwise. */
    message,
    forget,
    comesFirst,
    // What Duplicate (`useContentDuplicate`) shares with a copy: what is selected, when
    // nothing may be asked, the hold on the selection while it is read, and the line said.
    held,
    busy,
    startClip,
    endClip,
    say: setMessage,
    /** How often something was pressed or let go of on the pages, or the mode turned on or off: whether anything was since. */
    touches,
  };
}

export type ContentClipboard = ReturnType<typeof useContentClipboard>;
