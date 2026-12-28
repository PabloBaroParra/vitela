// The core takes page edits by position; what the user points at is a page.
// While a step asked for before is still running (one from the viewer, say),
// the two may part: these find the pages an edit was asked for, by their ids,
// in the document as that step left it. Pure.

import type { DocumentInfo, PageEdit } from '@vitela/core';
import type { PageRun } from './selection';

type PageIds = Pick<DocumentInfo, 'pageIds'>;

/** The ids of the pages of `run`. */
export function pagesOf({ pageIds }: PageIds, { from, count }: PageRun): readonly number[] {
  return pageIds.slice(from, from + count);
}

/** Where the pages `ids` are, if they are all there and still one run, in that order; else `null`. */
export function runNow(ids: readonly number[], { pageIds }: PageIds): PageRun | null {
  const from = pageIds.indexOf(ids[0]!);
  return from >= 0 && ids.every((id, index) => pageIds[from + index] === id) ? { from, count: ids.length } : null;
}

/** `edit`, asked for on the pages of `asked`, for the same pages as they are `now`; `null` when they are not there to be edited so. */
export function editNow(edit: PageEdit, asked: PageIds, now: PageIds): PageEdit | null {
  if (edit.kind === 'insertBlank') {
    // Behind the page it was asked for behind.
    const before = edit.at === 0 ? -1 : now.pageIds.indexOf(asked.pageIds[edit.at - 1]!);
    return edit.at > 0 && before < 0 ? null : { ...edit, at: before + 1 };
  }
  const ids = pagesOf(asked, edit);
  const run = runNow(ids, now);
  if (!run) return null;
  if (edit.kind !== 'move') return { ...edit, from: run.from };
  // `to` counts the pages left once the moved ones are out: in front of the same page, or last.
  const left = ({ pageIds }: PageIds) => pageIds.filter((id) => !ids.includes(id));
  const next = left(asked)[edit.to];
  const to = next === undefined ? left(now).length : left(now).indexOf(next);
  return to < 0 ? null : { ...edit, from: run.from, to };
}
