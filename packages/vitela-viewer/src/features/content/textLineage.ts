// What the selected content is called in one read of its page (`keyOf`,
// `signatureOf`: any item, for the order too), and what the text whose look is
// being changed is called through its changes (`Lineage`, `useTextLook`'s),
// pure. Ids are good only for the read they came from, and text that grew may
// be anywhere: every step says what the texts it changed are called after it,
// and that is kept here.

import type { ContentMembers, EditedDocument } from '@vitela/core';
import type { Session } from '../annotations/useAnnotationEdits';
import { contentKey } from './contentModel';

/** What a selection is called in the read `key` of the page at `pageIndex`. */
export interface Named {
  readonly pageIndex: number;
  readonly key: string;
  readonly members: ContentMembers;
  /** The runs of the whole paragraph in the same read, once a change went to all of it. */
  readonly paragraph: readonly number[] | null;
}

/** One selected text through its changes: what it is called now, `null` once that cannot be told. */
export interface Lineage {
  current: Named | null;
}

/** The runs of a paragraph, and the read those ids are good for. */
export interface ParagraphRuns {
  readonly key: string;
  readonly runIds: readonly number[];
}

/** What a value on its way in is for: a text, and whether its whole paragraph. */
export interface For {
  readonly lineage: Lineage;
  /** The paragraph's runs, or `null` for the selection itself. */
  readonly paragraph: ParagraphRuns | null;
}

/** Tells one selection of one read from every other. */
export function signatureOf({ pageIndex, key, members: { runIds, imageIds, pathIds } }: Omit<Named, 'paragraph'>): string {
  return `${pageIndex}:${key}#${[runIds, imageIds, pathIds].map((ids) => ids.join()).join('|')}`;
}

/** The read of page `pageIndex` that `session` stands at. */
export function keyOf(session: Session, pageIndex: number): string | null {
  const id = session.info.pageIds[pageIndex];
  if (id === undefined) return null;
  return contentKey(pageIndex, id, session.info.pages[pageIndex]?.rotationDegrees ?? 0, session.paintRevision ?? 0, session.contentBaseGeneration ?? 0);
}

/** `named`, knowing the runs of its paragraph when `paragraph` is of the very read it is named in. */
export function withParagraph(named: Named, paragraph: ParagraphRuns | null): Named {
  return paragraph && !named.paragraph && paragraph.key === named.key ? { ...named, paragraph: paragraph.runIds } : named;
}

/** What `named` is called once a change of `to`, itself or its paragraph, has answered `edited`; `null` when that cannot be told. */
export function namedAfter(named: Named, to: ContentMembers, edited: EditedDocument): Named | null {
  const key = keyOf(edited, named.pageIndex);
  const now = edited.styledMembers ?? edited.formatGiven?.members;
  if (key === null || !now) return null;
  if (to === named.members) return { ...named, key, members: now, paragraph: null };
  const runIds = named.members.runIds.map((id) => now.runIds[to.runIds.indexOf(id)]).filter((id) => id !== undefined);
  return { ...named, key, members: { runIds, imageIds: [], pathIds: [] }, paragraph: now.runIds };
}
