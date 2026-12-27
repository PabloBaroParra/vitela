// The Markdown summary: a heading with the document's name and how many
// comments there are, a section per page, and per comment a numbered heading
// (type, author, date, status), its colour, its text quoted and its replies
// as a list. What the file carried is escaped, so a comment that reads
// `# Done` or `*see below*` shows those characters.
//
// After Linux's (apps/linux-gtk/src/app/comments/summary/markdown.rs), which
// it matches but where Linux lets a comment change what is read: `&` is
// escaped (`&lt;` would show as `<`), a lone carriage return in a text starts
// a line, as it does in a PDF, and a line break in a name is a space.
//
// A comment can have any number of lines, so none are passed as arguments
// (`push(...lines)` fails past some 100,000). Pure.

import type { CommentReply, CommentThread } from '@vitela/core';
import type { ViewerT } from '../../i18n/catalog';
import { authorText, colorText, dateText, kindText, statusText, type Summary } from './summary';

export function summaryMarkdown(t: ViewerT, { document, threads, total }: Summary): string {
  const count =
    threads.length < total
      ? t('comments.exportCountShown', { shown: threads.length, count: total })
      : t('comments.exportCountAll', { count: total });
  const lines = [`# ${heading(t('comments.exportHeading', { document }))}`, '', escapeLine(count)];
  let page: number | null = null;
  threads.forEach((thread, index) => {
    if (thread.pageIndex !== page) {
      page = thread.pageIndex;
      lines.push('', `## ${escapeLine(t('comments.page', { page: page + 1 }))}`);
    }
    addThread(lines, t, index + 1, thread);
  });
  return `${lines.join('\n')}\n`;
}

function addThread(lines: string[], t: ViewerT, number: number, thread: CommentThread): void {
  const facts = [kindText(t, thread), authorText(t, thread), dateText(thread), statusText(t, thread)].filter(Boolean);
  lines.push('', `### ${number}. ${facts.map(heading).join(' · ')}`, '');
  if (thread.color) lines.push(escapeLine(t('comments.exportColor', { color: colorText(thread.color) })), '');
  for (const line of textLines(t, thread)) lines.push(line === '' ? '>' : `> ${line}`);
  if (thread.replies.length > 0) lines.push('');
  for (const reply of thread.replies) addReply(lines, t, reply);
}

/** `- **Ben** · 2026-12-11 09:00 UTC: Done`, any further lines indented under it. */
function addReply(lines: string[], t: ViewerT, reply: CommentReply): void {
  const who = [`**${heading(authorText(t, reply))}**`, dateText(reply)].filter(Boolean).join(' · ');
  textLines(t, reply).forEach((line, index) => lines.push(index === 0 ? `- ${who}: ${line}` : `  ${line}`));
}

/** A comment's text as escaped lines; "(no text)" in italics when it has none. */
function textLines(t: ViewerT, { contents }: CommentReply): string[] {
  const text = contents.trim();
  if (text === '') return [`*${escapeLine(t('comments.exportNoText'))}*`];
  return text.split(/\r\n|\r|\n/).map((line) => escapeLine(line.trimEnd()));
}

/** Escaped, and on one line whatever it holds: a line break would end the heading. */
function heading(text: string): string {
  return escapeLine(text.replace(/[\r\n]+/g, ' '));
}

/**
 * `line` with every character Markdown would read as markup escaped: inline
 * markup anywhere, block markers (`#`, list bullets and numbers) at its start.
 */
export function escapeLine(line: string): string {
  const rest = line.trimStart();
  // Leading spaces would make an indented code block.
  const indent = line.slice(0, line.length - rest.length).replaceAll(' ', '&#32;').replaceAll('\t', '&#9;');
  return (
    indent +
    rest
      .replace(/[\\`*_[\]<>|~&]/g, '\\$&')
      .replace(/^[#\-+=]/, '\\$&')
      .replace(/^(\d+)([.)])/, '$1\\$2')
  );
}
