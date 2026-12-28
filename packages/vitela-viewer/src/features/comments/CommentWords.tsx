// What a comment, a reply and the note reader show: who wrote it and when, and
// its text.
// Names and texts may run right to left inside a line that does not.
// Presentational.

import type { CommentReply } from '@vitela/core';
import { useT } from '../../i18n/LocaleContext';
import { authorOf } from './commentFilter';
import { dateShown } from './commentText';

/** Nothing when the file says neither. */
export function CommentByline({ comment, className }: { readonly comment: Omit<CommentReply, 'contents'>; readonly className: string }) {
  const name = authorOf(comment);
  const written = dateShown(comment);
  if (!name && !written) return null;
  return (
    <span className={className}>
      {name && <bdi>{name}</bdi>}
      {name && written && ' · '}
      {written}
    </span>
  );
}

export function CommentText({ contents, className }: { readonly contents: string; readonly className: string }) {
  const t = useT();
  const empty = contents.trim() === '';
  return (
    <span className={className} dir="auto" data-empty={empty || undefined}>
      {empty ? t('comments.noText') : contents}
    </span>
  );
}
