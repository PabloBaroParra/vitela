// Form authoring (T-270): placing a field by arming a kind and clicking a
// page, and moving (armed the same way), resizing, renaming and removing a
// field placed this session. Each is one undo step through the viewer's edit
// queue, built inside its step from the session as the core last described
// it. Container logic only.
//
// Whether the document lets fields be created or changed is the core's
// (`formFieldEditingRefusal`, asked once per document, and again by every
// edit: `EditNotPermitted`, after which authoring is off with the core's
// reason). A box with no area or a name that is blank or another field's is
// the core's to refuse (`UnsupportedOperation`): its words stay next to the
// field, or under the Add field controls for a placement.

import { useCallback, useEffect, useLayoutEffect, useRef, useState } from 'react';
import { EDIT_NOT_PERMITTED, FORM_FIELD_NOT_FOUND, errorMessage } from '@vitela/core';
import type { DocumentHandle, Edit, Engine, FormField, FormFieldKind, PagePoint } from '@vitela/core';
import type { Size } from '../annotations/drawing';
import { pageKey, type Session, type useAnnotationEdits } from '../annotations/useAnnotationEdits';
import { movedRect, placedRect, resizedRect } from './authoring';

/** The core's word for a box or a name it will not take (it has no constant in `@vitela/core`). */
const UNSUPPORTED_OPERATION = 'UnsupportedOperation';

/** What the panel says itself, next to the field or under Add field (or by going read-only). */
const SHOWN_BY_PANEL = [EDIT_NOT_PERMITTED, FORM_FIELD_NOT_FOUND, UNSUPPORTED_OPERATION];

const PAGE_CHANGED = 'The page changed before the field could be placed. Nothing was added.';
const FIELD_GONE = 'The field is no longer there. Nothing was changed.';

/** The part of the viewer's edit queue authoring goes through. */
export type FormAuthoringQueue = Pick<ReturnType<typeof useAnnotationEdits>, 'apply'>;

/** What the next click on a page does: place a field of `kind`, or move field `fieldId` (on its own page). */
export type ArmedField =
  | { readonly mode: 'place'; readonly kind: FormFieldKind }
  | { readonly mode: 'move'; readonly fieldId: number; readonly pageIndex: number };

interface Refusal {
  readonly handle: DocumentHandle;
  /** `undefined` while the engine is asked. */
  readonly reason: string | null | undefined;
}

/** `shown`: the fields on screen, what a step checks against until one has listed them. */
export function useFormAuthoring(engine: Engine, handle: DocumentHandle, editing: FormAuthoringQueue, shown: readonly FormField[]) {
  const [asked, setAsked] = useState<Refusal | null>(null);
  const [armed, setArmed] = useState<ArmedField | null>(null);
  const [name, setName] = useState('');
  const [placeError, setPlaceError] = useState<string | null>(null);
  const [errors, setErrors] = useState<ReadonlyMap<number, string>>(new Map());
  const shownNow = useRef(shown);
  useLayoutEffect(() => {
    shownNow.current = shown;
  });
  const { apply } = editing;

  useEffect(() => {
    let current = true;
    engine.formFieldEditingRefusal(handle).then(
      (reason) => current && setAsked({ handle, reason }),
      (error: unknown) => current && setAsked({ handle, reason: errorMessage(error) }),
    );
    return () => {
      current = false;
    };
  }, [engine, handle]);
  const refusal = asked?.handle === handle ? asked.reason : undefined;
  const allowed = refusal === null;

  const setError = useCallback((id: number, message: string | null) => {
    setErrors((current) => {
      if (!message && !current.has(id)) return current;
      const next = new Map(current);
      if (message) next.set(id, message);
      else next.delete(id);
      return next;
    });
  }, []);

  /** Runs one authoring step; `true` when it went in. A refusal is shown by `report`. */
  const run = useCallback(
    async (build: (session: Session) => Edit | null, report: (message: string) => void): Promise<boolean> => {
      const outcome = await apply(build, SHOWN_BY_PANEL);
      if (outcome.status !== 'failed') return outcome.status === 'changed';
      if (outcome.kind === EDIT_NOT_PERMITTED) {
        setAsked({ handle, reason: outcome.message });
        setArmed(null);
      } else if (outcome.kind && SHOWN_BY_PANEL.includes(outcome.kind)) report(outcome.message);
      return false;
    },
    [apply, handle],
  );

  /** The field as the core last listed it, or as shown until a step has. */
  const fieldNow = (session: Session, id: number) => (session.formFields ?? shownNow.current).find((field) => field.id === id);

  const arm = useCallback((kind: FormFieldKind) => {
    setPlaceError(null);
    setArmed((current) => (current?.mode === 'place' && current.kind === kind ? null : { mode: 'place', kind }));
  }, []);
  const armMove = useCallback((field: FormField) => {
    setArmed((current) =>
      current?.mode === 'move' && current.fieldId === field.id ? null : { mode: 'move', fieldId: field.id, pageIndex: field.pageIndex },
    );
  }, []);
  const disarm = useCallback(() => setArmed(null), []);

  /**
   * What the armed field does with a click at `point` on page `pageIndex`,
   * which held the page `expectedKey` when it was clicked.
   */
  const click = useCallback(
    async (pageIndex: number, expectedKey: string, point: PagePoint): Promise<void> => {
      const now = armed;
      if (!now || !allowed) return;
      if (now.mode === 'place') {
        const chosen = name.trim() || null;
        setPlaceError(null);
        const placed = await run((session) => {
          const page = session.info.pages[pageIndex];
          if (!page || pageKey(session.info, pageIndex) !== expectedKey) throw new Error(PAGE_CHANGED);
          return { kind: 'addFormField', page: pageIndex, fieldKind: now.kind, rect: placedRect(now.kind, point, page), name: chosen };
        }, setPlaceError);
        if (placed) {
          setArmed(null);
          setName('');
        }
        return;
      }
      setError(now.fieldId, null);
      const moved = await run(
        (session) => {
          const field = fieldNow(session, now.fieldId);
          const page = field && session.info.pages[field.pageIndex];
          if (!field || !page) throw new Error(FIELD_GONE);
          if (field.pageIndex !== pageIndex || pageKey(session.info, pageIndex) !== expectedKey) throw new Error(PAGE_CHANGED);
          return { kind: 'moveFormField', fieldId: field.id, rect: movedRect(field.rect, point, page) };
        },
        (message) => setError(now.fieldId, message),
      );
      if (moved) setArmed(null);
    },
    [armed, allowed, name, run, setError],
  );

  /** Gives `field` the size `size`, its top-left corner kept. */
  const resize = useCallback(
    (field: FormField, size: Size): Promise<boolean> => {
      setError(field.id, null);
      return run(
        (session) => {
          const now = fieldNow(session, field.id);
          const page = now && session.info.pages[now.pageIndex];
          if (!now || !page) throw new Error(FIELD_GONE);
          const rect = resizedRect(now.rect, size, page);
          return { kind: 'resizeFormField', fieldId: now.id, rect };
        },
        (message) => setError(field.id, message),
      );
    },
    [run, setError],
  );

  /** Renames `field`; the name it has records nothing. */
  const rename = useCallback(
    (field: FormField, to: string): Promise<boolean> => {
      setError(field.id, null);
      return run(
        (session) => {
          const now = fieldNow(session, field.id);
          if (now && now.name === to.trim()) return null;
          return { kind: 'renameFormField', fieldId: field.id, name: to };
        },
        (message) => setError(field.id, message),
      );
    },
    [run, setError],
  );

  const remove = useCallback(
    (field: FormField): Promise<boolean> => {
      setError(field.id, null);
      setArmed((current) => (current?.mode === 'move' && current.fieldId === field.id ? null : current));
      return run(() => ({ kind: 'removeFormField', fieldId: field.id }), (message) => setError(field.id, message));
    },
    [run, setError],
  );

  return { refusal, allowed, armed: allowed ? armed : null, name, setName, placeError, errors, arm, armMove, disarm, click, resize, rename, remove };
}

export type FormAuthoring = ReturnType<typeof useFormAuthoring>;
