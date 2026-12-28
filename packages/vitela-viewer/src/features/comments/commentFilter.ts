// Which comments the panel's search and author filter leave listed, by the
// Linux shell's rules (apps/linux-gtk/src/app/comments/filter.rs). A comment
// is searched by its author, its text and those of its replies, whatever the
// case and accents, and must hold every word of the query, anywhere and in any
// order. Of the authors picked, any will do, of the comment or of a reply.
// Both must keep a comment for it to be listed. Pure.

import type { CommentReply, CommentThread } from '@vitela/core';
import type { CommentEntry } from './stops';

/** Who wrote a comment; `null` when the file does not say. */
export type Author = string | null;

/** Lower-case letters that are no plain letter with an accent. */
const SPELLED: Readonly<Record<string, string>> = {
  æ: 'ae',
  œ: 'oe',
  ß: 'ss',
  ø: 'o',
  đ: 'd',
  ħ: 'h',
  ı: 'i',
  ł: 'l',
  ŀ: 'l',
  ŧ: 't',
  // Not spelled out, but the same letter: Greek writes it so at the end of a word.
  ς: 'σ',
};

/** `text` without case or accents: `Página`, `PÁGINA` and `pagina` are one. */
export function foldText(text: string): string {
  return text
    .toLowerCase()
    .normalize('NFD')
    .replace(/[\u0300-\u036f]/g, '')
    .normalize('NFC')
    .replace(/[æœßøđħıłŀŧς]/g, (letter) => SPELLED[letter]!);
}

/** The words of `query`, folded; none for a blank one, which matches everything. */
export function terms(query: string): string[] {
  return foldText(query).split(/\s+/).filter(Boolean);
}

export function authorOf({ author }: Pick<CommentReply, 'author'>): Author {
  return author?.trim() || null;
}

/** Authors and texts, folded: a line each, so no word is found across two. */
function searchable(comments: readonly CommentReply[]): string {
  return foldText(comments.map((comment) => `${authorOf(comment) ?? ''}\n${comment.contents}`).join('\n'));
}

interface Searched {
  readonly own: string;
  readonly replies: string;
}
/** Folding them all takes longer than looking in them: once, not at each letter typed. */
const folded = new WeakMap<CommentThread, Searched>();

function searchedBy(thread: CommentThread): Searched {
  const known = folded.get(thread);
  if (known) return known;
  const searched = { own: searchable([thread]), replies: searchable(thread.replies) };
  folded.set(thread, searched);
  return searched;
}

/** The authors there are, each once: alphabetically (folded), "no author" last. */
export function authorsIn(entries: readonly CommentEntry[]): Author[] {
  const authors = new Set(entries.flatMap(({ comment }) => [authorOf(comment), ...comment.replies.map(authorOf)]));
  const named = [...authors].filter((author) => author !== null).map((name) => ({ name, folded: foldText(name) }));
  named.sort((a, b) => order(a.folded, b.folded) || order(a.name, b.name));
  return [...named.map(({ name }) => name), ...(authors.has(null) ? [null] : [])];
}

function order(a: string, b: string): number {
  return a < b ? -1 : a > b ? 1 : 0;
}

/** Whether there is a choice of author to offer. */
export function offersAuthors(present: readonly Author[]): boolean {
  return present.length > 1;
}

/**
 * The authors picked that are still there: a filter never waits on one that
 * cannot match, nor stays on once it is no longer offered. The same set when
 * nothing is dropped.
 */
export function keepPresent(picked: ReadonlySet<Author>, present: readonly Author[]): ReadonlySet<Author> {
  const kept = offersAuthors(present) ? present.filter((author) => picked.has(author)) : [];
  return kept.length === picked.size ? picked : new Set(kept);
}

/** Which comments the search and the filter both keep: the one rule for the rows and for what they export. */
export function keeper(query: string, picked: ReadonlySet<Author>): (thread: CommentThread) => boolean {
  const words = terms(query);
  return (thread) => {
    if (picked.size > 0 && ![thread, ...thread.replies].some((comment) => picked.has(authorOf(comment)))) return false;
    const { own, replies } = searchedBy(thread);
    return words.every((word) => own.includes(word) || replies.includes(word));
  };
}

/** The entries the search and the filter both keep, in their order. */
export function narrow(entries: readonly CommentEntry[], query: string, picked: ReadonlySet<Author>): readonly CommentEntry[] {
  if (terms(query).length === 0 && picked.size === 0) return entries;
  const kept = keeper(query, picked);
  return entries.filter(({ comment }) => kept(comment));
}

/** The keys of the entries with a reply that holds one of the words, or by an author picked. */
export function foundInReplies(entries: readonly CommentEntry[], query: string, picked: ReadonlySet<Author>): ReadonlySet<string> {
  const words = terms(query);
  const found = entries.filter(
    ({ comment }) =>
      words.some((word) => searchedBy(comment).replies.includes(word)) || comment.replies.some((reply) => picked.has(authorOf(reply))),
  );
  return new Set(found.map(({ key }) => key));
}
