// The CSV summary: a header row in the UI language, then a row per comment,
// replies included. A reply repeats its comment's number, page, type, colour
// and status, so a spreadsheet can sort and filter the rows without losing
// what each one answers. After Linux's
// (apps/linux-gtk/src/app/comments/summary/csv.rs), but for the guard below.
//
// RFC 4180: commas, CRLF line ends, a field quoted when it holds a comma, a
// quote or a line break. UTF-8 behind a byte order mark, which spreadsheets
// need to read accented text.
//
// Comments come from whoever wrote the PDF, and opening their summary must
// never run one as a formula (OWASP "CSV injection"): a text that starts like
// one is prefixed with `'`. Linux stops there. Here so is every place inside
// a text where another spreadsheet would start a cell: one whose list
// separator is `;` (Excel in Spanish) or a tab splits there, and at line
// breaks, for it reads the quotes around our field as plain characters, not
// being at the start of its own. Pure.

import type { CommentReply, CommentThread } from '@vitela/core';
import type { ViewerT } from '../../i18n/catalog';
import { authorText, colorText, dateText, kindText, statusText, type Summary } from './summary';

const BOM = '\uFEFF';

export function summaryCsv(t: ViewerT, { threads }: Summary): string {
  const header = [
    t('comments.exportThread'),
    t('comments.exportPage'),
    t('comments.exportType'),
    t('comments.exportEntry'),
    t('comments.exportAuthor'),
    t('comments.exportDate'),
    t('comments.exportColorColumn'),
    t('comments.exportStatus'),
    t('comments.exportText'),
  ];
  const rows = threads.flatMap((thread, index) => [
    row(t, index + 1, thread, t('comments.exportEntryComment'), thread),
    ...thread.replies.map((reply) => row(t, index + 1, thread, t('comments.exportEntryReply'), reply)),
  ]);
  return BOM + [header, ...rows].map((fields) => `${fields.map(csvField).join(',')}\r\n`).join('');
}

function row(t: ViewerT, number: number, thread: CommentThread, entry: string, comment: CommentReply): string[] {
  return [
    String(number),
    String(thread.pageIndex + 1),
    kindText(t, thread),
    entry,
    authorText(t, comment),
    dateText(comment),
    thread.color ? colorText(thread.color) : '',
    statusText(t, thread),
    comment.contents.trim(),
  ];
}

/** The start of a field that reads as a formula, or hides one. */
const FORMULA_START = /^[=+\-@\t\r]/;

/**
 * Where a cell would start if the text were split, when what follows is a
 * formula: behind spaces, or behind quotes, which are read away there.
 */
const FORMULA_INSIDE = /([;\t\r\n])(?=(?:[^\S\t\r\n]|")*[=+\-@])/g;

/** One field: defused wherever it could be read as a formula, quoted when it must be. */
export function csvField(field: string): string {
  const defused = `${FORMULA_START.test(field) ? "'" : ''}${field.replace(FORMULA_INSIDE, "$1'")}`;
  return /[,"\n\r]/.test(defused) ? `"${defused.replaceAll('"', '""')}"` : defused;
}
