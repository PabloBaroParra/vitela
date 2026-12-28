// The replies of a comment, under it: folded to how many there are, as an
// unfocused card of the Linux shell (apps/linux-gtk/src/app/comments/card.rs),
// until the comment is gone to or replied to, the search or the filter finds
// something in them, or the user unfolds them. In thread order, one level: a reply to a
// reply comes among them, as there. Read only.

import { useId, useRef, useState } from 'react';
import type { CommentReply } from '@vitela/core';
import { useT } from '../../i18n/LocaleContext';
import { focusing } from '../annotations/focusing';
import { useKeepFocus } from '../annotations/useKeepFocus';
import { CommentByline, CommentText } from './CommentWords';

interface CommentRepliesProps {
  /** One or more. */
  readonly replies: readonly CommentReply[];
  /** The start of the comment they answer. */
  readonly excerpt: string;
  /** What unfolds them by itself; empty when nothing does. */
  readonly unfoldedBy: string;
  /** The button went away while it had the focus. */
  readonly onFocusLost: () => void;
}

export function CommentReplies({ replies, excerpt, unfoldedBy, onFocusLost }: CommentRepliesProps) {
  const t = useT();
  const listId = useId();
  const toggle = useRef<HTMLButtonElement>(null);
  useKeepFocus(toggle, onFocusLost);
  const [open, setOpen] = useState(unfoldedBy !== '');
  // What the user chose holds until what unfolds them changes (adjusting state while rendering).
  const [over, setOver] = useState(unfoldedBy);
  if (over !== unfoldedBy) {
    setOver(unfoldedBy);
    setOpen(unfoldedBy !== '');
  }
  const count = t('comments.replyCount', { count: replies.length });
  return (
    <>
      <button
        ref={toggle}
        type="button"
        className="comment-row__toggle"
        aria-expanded={open}
        aria-controls={open ? listId : undefined}
        aria-label={t('comments.repliesTo', { replies: count, excerpt })}
        onClick={focusing(() => setOpen(!open))}
      >
        {count}
      </button>
      {open && (
        // The role is said: Safari takes it from a list drawn without bullets.
        <ul id={listId} role="list" className="comment-replies" aria-label={t('comments.replies')}>
          {replies.map((reply, index) => (
            <li key={index} className="comment-reply">
              <CommentByline comment={reply} className="comment-row__byline" />
              <CommentText contents={reply.contents} className="comment-reply__text" />
            </li>
          ))}
        </ul>
      )}
    </>
  );
}
