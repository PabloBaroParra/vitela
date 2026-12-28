// Ctrl/⌘+V with a picture on the clipboard: puts it on the page being read.
// Container logic only.
//
// It listens to the browser's `paste`, which hands the picture over without
// asking for a permission. It is the editor's by the rule of its keys: the
// focus in the editor (`scope`), not where text is typed nor behind one of
// its dialogs. Text on the clipboard is left alone, and so is all of it when
// the content clipboard's clip comes first (`clipFirst`).
//
// The picture is a stamp, as on Linux; in "Edit content", where a stamp
// cannot be selected, it is a picture of the page (`intoContent`). Either way
// it is a step of the viewer's queue from the key on: its file is read,
// checked as a picked one (`readStampImage`) and sized by the core inside the
// step. So a save waits for it, an undo pressed after it takes it back, and
// it goes in, or its refusal is said, on the screen shown by then
// (`OutlivingSteps`).

import { useCallback, useContext, useEffect, useRef, type RefObject } from 'react';
import { errorMessage, type DocumentHandle, type Edit, type Engine, type PageRect } from '@vitela/core';
import { useT } from '../../i18n/LocaleContext';
import { sentence } from '../../ui/text';
import { stampEdit } from '../annotations/stamps';
import { pageKey, type Session } from '../annotations/useAnnotationEdits';
import { readStampImage, type ReadResult } from '../annotations/useStamps';
import { refusedWith, type ContentQueue } from '../content/contentEdits';
import type { EditorScope } from '../document/editorScope';
import { isTyping } from '../document/historyKeys';
import { OutlivingStepsContext } from '../save/outlivingSteps';
import { pastedFile, placedAt, sameBox, type PasteSpot } from './pastedPicture';

/** How a picture goes into the page's content. */
export interface PasteIntoContent {
  /** Lets go of what is selected and open there, at the key. */
  readonly begin: () => void;
  /** What the paste has to come after, or `null`. */
  readonly after: Promise<unknown> | null;
  /** Selects the picture at `rect` once it is in. */
  readonly follow: (pageIndex: number, rect: PageRect) => void;
}

/**
 * How long a file may take to be read, in ms. The step holds up every edit,
 * undo and save behind it, and a file in a cloud or network folder may never answer.
 */
const READ_LIMIT_MS = 10_000;

/** `reading`, or `late` once it has taken too long; what it answers after that is dropped. */
function within<T>(reading: Promise<T>, late: T): Promise<T> {
  let timer: ReturnType<typeof setTimeout>;
  const limit = new Promise<T>((resolve) => {
    timer = setTimeout(() => resolve(late), READ_LIMIT_MS);
  });
  return Promise.race([reading, limit]).finally(() => clearTimeout(timer));
}

interface PastePictureInput {
  readonly engine: Engine;
  readonly handle: DocumentHandle;
  /** The viewer's edit queue. */
  readonly queue: ContentQueue & { readonly allowed: boolean };
  readonly scope: EditorScope;
  /** Where a paste goes now; `null` with no page shown. */
  readonly spot: () => PasteSpot | null;
  readonly clipFirst: (data: DataTransfer | null) => boolean;
  /** `null` outside "Edit content". */
  readonly intoContent: PasteIntoContent | null;
  /** Settles once a paste that waits for a cut has its place in the queue; `null` with none waiting. An undo goes after it. */
  readonly waiting: RefObject<Promise<unknown> | null>;
  /** Keeps the image of stamp `id`, which the engine hands to nobody. */
  readonly keep: (id: number, href: string) => void;
  /** A stamp was pasted, at the key; answers what to do once it is on its page. */
  readonly onStamping: () => (id: number, pageIndex: number) => void;
}

/** A picture pasted, and where; `stampId` is `null` for one of the page's content. */
interface Pasted {
  readonly pageKey: string;
  readonly rect: PageRect;
  readonly stampId: number | null;
}

export function usePastePicture(input: PastePictureInput): void {
  const { engine, handle, scope } = input;
  const t = useT();
  const outliving = useContext(OutlivingStepsContext);
  // Read through a ref: the listener stays put, and a step finds what holds at its turn.
  const now = useRef(input);
  useEffect(() => {
    now.current = input;
  });
  const pasted = useRef<readonly Pasted[]>([]);

  /** The boxes of the pictures pasted on the page of `spot` that are still where they landed. */
  const stillThere = useCallback(
    async ({ pageIndex, pageKey }: PasteSpot, { annotations }: Session): Promise<PageRect[]> => {
      const here = pasted.current.filter((one) => one.pageKey === pageKey);
      const images = here.some(({ stampId }) => stampId === null) ? (await engine.readPageContent(handle, pageIndex)).images : [];
      const isThere = ({ rect, stampId }: Pasted) =>
        stampId === null
          ? images.some((image) => sameBox(image.rect, rect))
          : annotations.some((one) => one.id === stampId && 'rect' in one && sameBox(one.rect, rect));
      return here.filter(isThere).map(({ rect }) => rect);
    },
    [engine, handle],
  );

  const paste = useCallback(
    (file: File, spot: PasteSpot) => {
      const { queue, intoContent, keep, onStamping } = now.current;
      if (!intoContent && !queue.allowed) return queue.notify(t('annotations.stampNotAllowed'));
      const { pageIndex, middle } = spot;
      intoContent?.begin();
      const onStamped = intoContent ? null : onStamping();
      let session: Session;
      let landed: { readonly rect: PageRect; readonly href: string };
      let stamped: number | null = null;
      const build = async (): Promise<Edit> => {
        const read = await within<ReadResult>(readStampImage(file, t), { refusal: t('annotations.stampNotRead') });
        if ('refusal' in read) throw new Error(read.refusal);
        const { bytes, href } = read.image;
        const box = await engine.stampPlacement(handle, pageIndex, bytes, middle);
        const rect = placedAt(box, spot, await stillThere(spot, session));
        landed = { rect, href };
        if (!intoContent) return stampEdit(pageIndex, rect, bytes);
        now.current.intoContent?.follow(pageIndex, rect);
        // The core hangs it from the anchor: that moves as the box did.
        const at = { x: middle.x + rect.left - box.left, y: middle.y + rect.top - box.top };
        return { kind: 'insertImage', page: pageIndex, at, bytes };
      };
      const step = () =>
        queue.apply(
          (found) => {
            if (pageKey(found.info, pageIndex) !== spot.pageKey) throw new Error(t(intoContent ? 'content.imagePageChanged' : 'annotations.pageChangedAdd'));
            session = found;
            // What it is and where is known only once its file is read (`refine`).
            return stampEdit(pageIndex, { left: middle.x, top: middle.y, width: 0, height: 0 }, new Uint8Array());
          },
          [],
          ({ addedAnnotationId }) => {
            pasted.current = [...pasted.current, { pageKey: spot.pageKey, rect: landed.rect, stampId: addedAnnotationId }];
            stamped = addedAnnotationId;
            if (stamped !== null) keep(stamped, landed.href);
          },
          { refine: build, outlives: true, explain: (error) => sentence(errorMessage(error)) },
        );
      let asked = Promise.resolve<unknown>(null);
      if (intoContent?.after) {
        const { waiting } = now.current;
        const queued = intoContent.after.then(() => {
          asked = step();
          if (waiting.current === queued) waiting.current = null;
        });
        waiting.current = queued;
        asked = queued.then(() => asked);
      } else asked = step();
      const ended = asked.then((outcome) => {
        if (stamped !== null) onStamped?.(stamped, pageIndex);
        return refusedWith(outcome);
      });
      outliving.add(handle, ended);
    },
    [engine, handle, stillThere, outliving, t],
  );

  useEffect(() => {
    /** The key is held down: one press pastes one picture. */
    let repeating = false;
    const onKey = (event: KeyboardEvent) => {
      repeating = event.type === 'keydown' && event.repeat;
    };
    const onPaste = (event: ClipboardEvent) => {
      const file = pastedFile(event.clipboardData);
      if (!file || event.defaultPrevented) return;
      // Where the focus is, not only the event's target: with no field focused
      // a browser may aim it at the text last selected, in another place of a host page.
      const focused = document.activeElement ?? document.body;
      if (!scope.ownsEvent(focused) || isTyping(focused) || isTyping(event.target) || scope.modalOpen()) return;
      if (now.current.clipFirst(event.clipboardData)) return;
      const spot = now.current.spot();
      if (!spot) return;
      event.preventDefault();
      if (!repeating) paste(file, spot);
    };
    window.addEventListener('keydown', onKey, true);
    window.addEventListener('keyup', onKey, true);
    window.addEventListener('paste', onPaste);
    return () => {
      window.removeEventListener('keydown', onKey, true);
      window.removeEventListener('keyup', onKey, true);
      window.removeEventListener('paste', onPaste);
    };
  }, [scope, paste]);
}
