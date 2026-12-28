// What can be done to a comment, in its row: reply, edit, resolve or reopen,
// delete, and the text open under them; or why nothing can. Its replies take no
// action of their own, as in the native shells. Presentational.

import { useRef } from 'react';
import { useT } from '../../i18n/LocaleContext';
import { focusing } from '../annotations/focusing';
import { CommentComposer } from './CommentComposer';
import { excerpt } from './commentText';
import { authorOf } from './commentFilter';
import type { CommentEntry } from './stops';
import type { CommentActions } from './useCommentActions';

const FROZEN = {
  readOnly: 'comments.readOnly',
  locked: 'comments.locked',
  certified: 'comments.certified',
} as const;

export function CommentControls({ entry: { id, comment }, actions }: { readonly entry: CommentEntry; readonly actions: CommentActions }) {
  const t = useT();
  const reply = useRef<HTMLButtonElement>(null);
  const edit = useRef<HTMLButtonElement>(null);
  if (!actions.allowed) return null;
  const frozen = comment.frozen ?? (id === null ? 'readOnly' : null);
  if (id === null || frozen) return <p className="comment-row__frozen">{t(FROZEN[frozen ?? 'readOnly'])}</p>;

  const { contents, resolved } = comment;
  const whose = [authorOf(comment), excerpt(contents) || t('comments.noText')].filter(Boolean).join(', ');
  const open = actions.open?.id === id ? actions.open : null;
  const labels = { reply: t('comments.replyTo', { whose }), edit: t('comments.editLabel', { whose }) };
  return (
    <>
      <button
        ref={reply}
        type="button"
        className="comment-row__action"
        aria-expanded={open?.kind === 'reply'}
        aria-label={labels.reply}
        onClick={focusing(() => actions.onOpen(id, 'reply', ''))}
      >
        {t('comments.reply')}
      </button>
      {comment.textEditable && (
        <button
          ref={edit}
          type="button"
          className="comment-row__action"
          aria-expanded={open?.kind === 'edit'}
          aria-label={labels.edit}
          onClick={focusing(() => actions.onOpen(id, 'edit', contents))}
        >
          {t('comments.edit')}
        </button>
      )}
      <button
        type="button"
        className="comment-row__action"
        aria-label={t(resolved ? 'comments.reopenLabel' : 'comments.resolveLabel', { whose })}
        onClick={focusing(() => actions.onResolve(id, !resolved))}
      >
        {t(resolved ? 'comments.reopen' : 'comments.resolve')}
      </button>
      <button
        type="button"
        className="comment-row__action"
        aria-label={t('comments.deleteLabel', { whose })}
        onClick={focusing(() => actions.onDelete(id))}
      >
        {t('comments.delete')}
      </button>
      {open && (
        <CommentComposer
          key={open.kind}
          text={open}
          label={labels[open.kind]}
          opener={open.kind === 'reply' ? reply : edit}
          onType={actions.onType}
          onSend={actions.onSend}
          onCancel={actions.onCancel}
        />
      )}
    </>
  );
}
