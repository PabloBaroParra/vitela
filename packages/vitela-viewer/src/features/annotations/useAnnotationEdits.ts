// The viewer's edits: markup over a text selection, an annotation drawn with
// a tool (ink, shape, note, free text, image stamp), a change to one of the
// session's annotations, a step of the caller's own (a form fill), and undo/redo of the document's history (any step: an annotation here, or a page edit made in
// Organize). Sends them to the engine one at a time and reports every
// edited document. Container logic only.
//
// The rules are the core's: whether the document lets annotations be edited
// is known at open (`annotationEditingAllowed`) and is asked again on every
// edit (`EditNotPermitted`), as Organize does with page assembly. The engine
// refreshes its preview only when a step changes what pdfium draws, inside
// the same request.
//
// Steps run in the order they were asked for: an undo pressed while a
// three-line markup is still being added waits for its last line. A markup
// or a drawn annotation is refused while any step is still running (an undo
// may be putting another page where it was made), and is checked once more
// right before it goes in: if the page at its position is no longer the one
// it was made on (`pageKey`), nothing is added. A change to an annotation
// waits its turn instead (an arrow key repeats faster than the core
// answers) and is built from the annotation as it is by then (`change`).
// The report (`onEdited`) is made even if the viewer went away meanwhile: the core has
// the edit either way.

import { useCallback, useContext, useLayoutEffect, useRef, useState } from 'react';
import { EDIT_NOT_PERMITTED, errorKind, errorMessage } from '@vitela/core';
import { useT } from '../../i18n/LocaleContext';
import type {
  Annotation,
  AnnotationEdit,
  DocumentInfo,
  Edit,
  EditedDocument,
  Engine,
  FormField,
  MarkupKind,
  PageRects,
  Rgb,
} from '@vitela/core';
import type { OpenDocument } from '../document/useDocument';
import { OutlivingStepsContext, lastRefusal } from '../save/outlivingSteps';
import type { EditBuild } from './editBuilds';
import { grewWithText, sameGeometry } from './editGeometry';
import { markupEdits } from './geometry';
import { behindRefusal, runs, type Ended, type History } from './undoQueue';

/** The markup colour of the native shells (their `DEFAULT_COLOR`). */
export const MARKUP_COLOR: Rgb = { r: 255, g: 220, b: 0 };

type PageLayout = Pick<DocumentInfo, 'pages' | 'pageIds'>;

/**
 * What sits at position `index`: the page and how it is turned. Two equal
 * keys mean a selection made on one still fits the other.
 */
export function pageKey(info: PageLayout, index: number): string {
  return `${info.pageIds[index] ?? index}/${info.pages[index]?.rotationDegrees ?? 0}`;
}

/**
 * How a markup ended: every line went in (`marked`), some did before one
 * failed (`partial`), none did (`failed`), or nothing was asked of the core
 * (`refused`: not allowed, a step still running, no lines). `partial` and
 * `failed` leave a `failure` to show; `refused` does not.
 */
export type MarkupOutcome = 'marked' | 'partial' | 'failed' | 'refused';

/**
 * How one drawn annotation ended: added, refused before reaching the core
 * (see `MarkupOutcome`), or failed with the core's error. A `failed` whose
 * kind the caller said it shows itself leaves no `failure`.
 */
export type AddOutcome =
  | { readonly status: 'added' }
  | { readonly status: 'refused' }
  | { readonly status: 'failed'; readonly kind: string | null; readonly message: string };

/** How a change to an annotation ended; `changed` also when there was nothing to change. */
export type ChangeOutcome = { readonly status: 'changed' } | Exclude<AddOutcome, { status: 'added' }>;

export interface ChangeOptions {
  /**
   * The annotation as it was when a drag began: the change is dropped if it
   * has moved since, other than by growing with its own text (a size typed
   * and not entered goes in with the press that begins the drag).
   */
  readonly grabbed?: Annotation;
  /** What `noticed` answered when the drag began: what was said since (a size typed before it, refused) is kept. */
  readonly noticedBefore?: number;
  /** Kinds of error the caller shows itself (see `AddOutcome`). */
  readonly shownByCaller?: readonly string[];
  /** Gets the id of the annotation the change added (a copy), before the edited document is reported (as in `add`). */
  readonly onAdded?: (id: number) => void;
  readonly explain?: Explain;
}

/** An edit to add, or what builds it inside its step (see `add`). */
export type PendingEdit = AnnotationEdit | (() => Promise<AnnotationEdit>);

/** How a run of queued steps ended: how many went in, whether all did, and the error that stopped it. */
interface QueueResult {
  readonly applied: number;
  readonly complete: boolean;
  readonly error?: unknown;
}

/** A step that must not run (what it was meant for is not as it was), and what to say about it. */
class StepDropped extends Error {}

/** The words for a failure instead of its own, or `null` to keep those. */
export type Explain = (error: unknown) => string | null;

/** What a caller of `apply` may add. */
export interface ApplyOptions {
  readonly explain?: Explain;
  /** Asks the core, in the step, what of the edit is left to do; `null` for nothing. */
  readonly refine?: (edit: Edit) => Promise<Edit | null>;
  /** Goes in even when the viewer has gone away by its turn; the caller hands it to `OutlivingSteps`. */
  readonly outlives?: boolean;
}

/** How a step that did not go in is told to its caller. */
function failed(error: unknown, explain?: Explain) {
  const kind = error instanceof StepDropped ? null : (errorKind(error) ?? null);
  return { status: 'failed', kind, message: explain?.(error) ?? errorMessage(error) } as const;
}

/** The session as the core last described it. */
export interface Session {
  readonly info: PageLayout;
  readonly annotations: readonly Annotation[];
  /** Unset until the first step answers, unless the document already had them. */
  readonly formFields?: readonly FormField[];
  /** Which repaint of the pages, and which base of their content, it stands at (see `EditedDocument`). */
  readonly paintRevision?: number;
  readonly contentBaseGeneration?: number;
}

/** The session as `document` describes it. */
function sessionOf({ info, annotations, formFields, paintRevision, contentBaseGeneration }: OpenDocument): Session {
  return { info, annotations: annotations ?? [], formFields, paintRevision, contentBaseGeneration };
}

export function useAnnotationEdits(engine: Engine, document: OpenDocument, onEdited: (edited: EditedDocument) => void) {
  const t = useT();
  const [running, setRunning] = useState(0);
  const [failure, setFailure] = useState<string | null>(null);
  const failureNow = useRef(failure);
  /** Counts the messages shown. */
  const notices = useRef(0);
  const noticed = useCallback(() => notices.current, []);
  const showFailure = useCallback((message: string | null) => {
    if (message !== null) notices.current += 1;
    failureNow.current = message;
    setFailure(message);
  }, []);
  const [denied, setDenied] = useState(false);
  /** Settles once every step asked for so far has ended. */
  const queue = useRef<Promise<unknown>>(Promise.resolve());
  /** Synchronous twin of `running`: two clicks in one frame must not both get in. */
  const runningNow = useRef(0);
  /**
   * The pages and annotations as the core last described them: from each step's result as
   * soon as it lands, ahead of the re-render that brings them as a prop.
   */
  const latest = useRef<Session>(sessionOf(document));
  useLayoutEffect(() => {
    latest.current = sessionOf(document);
    // What it reads of the document, no more: the document changes for less.
  }, [document.info, document.annotations, document.formFields, document.paintRevision, document.contentBaseGeneration]);
  /** A change still waiting when the viewer goes away is not made behind the next screen. */
  const mounted = useRef(true);
  useLayoutEffect(() => {
    mounted.current = true;
    return () => {
      mounted.current = false;
    };
  }, []);
  const { handle } = document;
  const canUndo = !!document.canUndo;
  const canRedo = !!document.canRedo;
  /** The document's history as each step leaves it, ahead of the re-render. */
  const history = useRef<History>({ canUndo, canRedo });
  useLayoutEffect(() => {
    history.current = { canUndo, canRedo };
  }, [canUndo, canRedo, handle]);
  /** How the steps ended since the queue was last empty, oldest first (see `undoQueue`). */
  const ended = useRef<readonly Ended[]>([]);
  // Behind what a viewer before this one still has to put in; an undo pressed meanwhile is for that.
  const outliving = useContext(OutlivingStepsContext);
  const isBehind = useRef(false);
  /** Another screen may have changed the document since this one was drawn. */
  const catchUp = useCallback(() => {
    const landed = outliving.landed(handle);
    if (landed) latest.current = history.current = landed;
  }, [outliving, handle]);
  useLayoutEffect(() => {
    const before = outliving.pending(handle);
    if (!before) return;
    let live = true;
    isBehind.current = true;
    queue.current = Promise.all([queue.current, before]).then(([, refusals]) => {
      isBehind.current = false;
      // An undo asked for here runs even with the viewer gone: only the notice needs it.
      catchUp();
      if (runningNow.current > 0) ended.current = [{ press: 'change', end: refusals.at(-1) === null ? 'recorded' : 'refused' }];
      const refusal = lastRefusal(refusals);
      if (live && refusal !== null) showFailure(refusal);
    });
    return () => {
      live = false;
    };
  }, [outliving, handle, catchUp, showFailure]);
  const allowed = document.info.annotationEditingAllowed && !denied;

  /**
   * Runs `steps` after every step already asked for; stops at the first
   * refusal. A step that answers `null` had nothing to do. They take their
   * place in the queue only once `after` settles, if there is one.
   */
  const enqueue = useCallback(
    async (
      steps: readonly (() => Promise<EditedDocument | null>)[],
      shownByCaller: readonly string[] = [],
      press: Ended['press'] = 'change',
      explain?: Explain,
      keepsRefusal = press === 'redo',
      after: Promise<unknown> | null = null,
      noticedBefore = Infinity,
    ): Promise<QueueResult> => {
      if (after) await after;
      runningNow.current += 1;
      setRunning((count) => count + 1);
      const run = queue.current.then(async (): Promise<QueueResult> => {
        const end = (how: Ended['end']) => void (ended.current = [...ended.current, { press, end: how }]);
        const before = failureNow.current;
        let applied = 0;
        let recorded = false;
        catchUp();
        try {
          if (press !== 'change' && !runs(press, ended.current, history.current)) {
            end('nothing');
            return { applied, complete: true };
          }
          // A redo (or a step on the page) behind a refused change runs, and the reason is still to be read.
          // So is one said since the drag this step lands began.
          const saidSince = notices.current > noticedBefore;
          if (!saidSince && (!keepsRefusal || !behindRefusal(ended.current))) showFailure(null);
          for (const step of steps) {
            const edited = await step();
            applied += 1;
            // Dropped as the viewer went away, it was meant all the same: an undo pressed for it takes nothing back.
            end(edited ? 'recorded' : mounted.current ? 'nothing' : 'refused');
            if (!edited) continue;
            recorded = true;
            latest.current = edited;
            history.current = edited;
            onEdited(edited);
          }
          // Nothing was done: what was said before it still holds.
          if (!recorded && failureNow.current === null) showFailure(before);
          return { applied, complete: true };
        } catch (error) {
          end('refused');
          const kind = errorKind(error);
          if (kind === EDIT_NOT_PERMITTED) setDenied(true);
          if (!kind || !shownByCaller.includes(kind)) showFailure(explain?.(error) ?? errorMessage(error));
          return { applied, complete: false, error };
        } finally {
          runningNow.current -= 1;
          if (runningNow.current === 0) ended.current = [];
          setRunning((count) => count - 1);
        }
      });
      queue.current = run;
      return run;
    },
    [onEdited, showFailure, catchUp],
  );

  /**
   * One `addMarkup` per line of a selection on page `pageIndex`, which held
   * the page `expectedKey` (see `pageKey`) when it was selected: one undo
   * step each. See `MarkupOutcome` for how it ends.
   */
  const markup = useCallback(
    async (kind: MarkupKind, pageIndex: number, expectedKey: string, rects: PageRects): Promise<MarkupOutcome> => {
      if (!allowed || runningNow.current > 0) return 'refused';
      const edits = markupEdits(pageIndex, rects, kind, MARKUP_COLOR);
      if (edits.length === 0) return 'refused';
      const { applied, complete } = await enqueue(
        edits.map((edit, line) => () => {
          if (line === 0 && pageKey(latest.current.info, pageIndex) !== expectedKey) {
            return Promise.reject(new StepDropped(t('annotations.pageChangedMarkup')));
          }
          return engine.applyEdit(handle, edit);
        }),
      );
      if (complete) return 'marked';
      return applied > 0 ? 'partial' : 'failed';
    },
    [allowed, enqueue, engine, handle, t],
  );

  /**
   * One drawn annotation on page `pageIndex`, which held the page
   * `expectedKey` when the gesture began: one undo step. `edit` may be a
   * function that builds it (asking the core, say, where a stamp goes): it
   * runs inside the step, after the page check, so the queue is busy from
   * the call on and a second gesture meanwhile is refused before it asks the
   * core anything; a build that throws fails the step. Errors of a kind in
   * `shownByCaller` (say `EncodingGap`, for a dialog that stays open with
   * it) are returned without becoming the viewer's `failure`. `onAdded`
   * gets the new annotation's id in the same step, before the edited
   * document is reported: what the caller keeps for it (a stamp's image) is
   * there by the time the layer draws it.
   */
  const add = useCallback(
    async (
      edit: PendingEdit,
      pageIndex: number,
      expectedKey: string,
      shownByCaller: readonly string[] = [],
      onAdded?: (id: number) => void,
    ): Promise<AddOutcome> => {
      if (!allowed || runningNow.current > 0) return { status: 'refused' };
      const { complete, error } = await enqueue(
        [
          async () => {
            const { info } = latest.current;
            // A page that is gone has a key too: the one of its position.
            if (!info.pages[pageIndex] || pageKey(info, pageIndex) !== expectedKey) throw new StepDropped(t('annotations.pageChangedAdd'));
            const built = typeof edit === 'function' ? await edit() : edit;
            const edited = await engine.applyEdit(handle, built);
            if (edited.addedAnnotationId !== null) onAdded?.(edited.addedAnnotationId);
            return edited;
          },
        ],
        shownByCaller,
      );
      return complete ? { status: 'added' } : failed(error);
    },
    [allowed, enqueue, engine, handle, t],
  );

  /**
   * One change to annotation `id`, whose page was `expectedKey` when it was
   * asked for: one undo step, after every step already asked for. `build`
   * gets the annotation as it is by then, so changes asked for in a row each
   * start where the last one ended; one that answers `null` records nothing.
   */
  const change = useCallback(
    async (
      id: number,
      expectedKey: string,
      build: EditBuild,
      { grabbed, noticedBefore, shownByCaller, onAdded, explain }: ChangeOptions = {},
    ): Promise<ChangeOutcome> => {
      if (!allowed) return { status: 'refused' };
      const { complete, error } = await enqueue(
        [
          async () => {
            if (!mounted.current) return null;
            const { info, annotations } = latest.current;
            const current = annotations.find((annotation) => annotation.id === id);
            const page = current && info.pages[current.pageIndex];
            if (!page) throw new StepDropped(t('annotations.gone'));
            if (pageKey(info, current.pageIndex) !== expectedKey) throw new StepDropped(t('annotations.pageChangedEdit'));
            if (grabbed && !sameGeometry(grabbed, current) && !grewWithText(grabbed, current)) throw new StepDropped(t('annotations.movedUnderDrag'));
            const edit = build(current, page);
            if (!edit) return null;
            const edited = await engine.applyEdit(handle, edit);
            if (edited.addedAnnotationId !== null) onAdded?.(edited.addedAnnotationId);
            return edited;
          },
        ],
        shownByCaller,
        'change',
        explain,
        false,
        null,
        noticedBefore,
      );
      return complete ? { status: 'changed' } : failed(error, explain);
    },
    [allowed, enqueue, engine, handle, t],
  );

  /**
   * One step of the caller's own, after every step already asked for:
   * `build` gets the session as the core last described it and answers the
   * edit to apply, or `null` to record nothing (a build that throws fails the
   * step). Not held to the annotating permission: the caller checks its own,
   * and the core asks again. See `change` for `shownByCaller`.
   * `onApplied` gets the edited document in the same step, before it is
   * reported: what the caller reads off the answer is there by the time the
   * pages are read again. It must not fail: the edit is in. See `ApplyOptions` for the rest.
   */
  const apply = useCallback(
    async (
      build: (session: Session) => Edit | null,
      shownByCaller: readonly string[] = [],
      onApplied?: (edited: EditedDocument) => void | Promise<void>,
      { explain, refine, outlives = false }: ApplyOptions = {},
    ): Promise<ChangeOutcome> => {
      const { complete, error } = await enqueue(
        [
          async () => {
            if (!mounted.current && !outlives) return null;
            const built = build(latest.current);
            const edit = built && refine ? await refine(built) : built;
            // Asking may have taken until the viewer went away.
            if (!mounted.current && !outlives) return null;
            const edited = edit && (await engine.applyEdit(handle, edit));
            if (edited) await onApplied?.(edited);
            // The text had the format already: no step for an undo to take back.
            return edited?.formatGiven?.changed === false ? null : edited;
          },
        ],
        shownByCaller,
        'change',
        explain,
      );
      return complete ? { status: 'changed' } : failed(error, explain);
    },
    [enqueue, engine, handle],
  );

  /**
   * One step the caller sends to the engine itself, after every step already
   * asked for: `step` gets the session as the core last described it and
   * answers the edited document, or `null` when it changed nothing. It goes in
   * even when the viewer has gone away by its turn (see `ApplyOptions`), and
   * the caller checks its own permission. `after`: what it waits for outside the queue.
   */
  const run = useCallback(
    async (
      step: (session: Session) => Promise<EditedDocument | null>,
      explain: Explain,
      after: Promise<unknown> | null = null,
    ): Promise<ChangeOutcome> => {
      const { complete, error } = await enqueue([() => step(latest.current)], [], 'change', explain, true, after);
      return complete ? { status: 'changed' } : failed(error, explain);
    },
    [enqueue],
  );

  /** Shows a caller's own notice as the failure, until the next step starts. */
  const notify = useCallback((message: string) => showFailure(message), [showFailure]);

  /** Undoes or redoes the document's last step once every step asked for has ended, `after` too, if there is one then (see `undoQueue`). */
  const travel = useCallback(
    async (press: 'undo' | 'redo', after: Promise<unknown> | null) => {
      // With nothing running it is known already.
      if (!after && runningNow.current === 0 && !isBehind.current && !runs(press, [], history.current)) return;
      const run = enqueue([() => engine[press](handle)], [], press, undefined, press === 'redo', after);
      // It may move pages: the next screen waits for it.
      outliving.add(handle, run.then(({ error }) => (error === undefined ? null : errorMessage(error))));
      await run;
    },
    [enqueue, engine, handle, outliving],
  );
  const undo = useCallback((after: Promise<unknown> | null = null) => travel('undo', after), [travel]);
  const redo = useCallback((after: Promise<unknown> | null = null) => travel('redo', after), [travel]);

  /** Settles once every step asked for so far has ended (a save waits for it). */
  const settled = useCallback(() => queue.current, []);

  return { allowed, noticed, pending: running > 0, failure, canUndo, canRedo, markup, add, change, apply, run, notify, undo, redo, settled };
}
