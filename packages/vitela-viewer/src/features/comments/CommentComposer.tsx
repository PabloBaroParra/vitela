// The text open in a comment's row, a reply or the comment's own. Keys as in
// the Linux shell: Enter is a line break, Ctrl/Cmd+Enter sends, Escape puts
// back. Leaving it neither sends nor closes it. Its buttons are `aria-disabled`,
// never `disabled`, which would drop the focus. Presentational.

import { useEffect, useLayoutEffect, useRef, type RefObject } from 'react';
import { useT } from '../../i18n/LocaleContext';
import { focusing } from '../annotations/focusing';
import { useKeepFocus } from '../annotations/useKeepFocus';
import { saysSomething, type OpenText } from './useCommentActions';

interface CommentComposerProps {
  readonly text: OpenText;
  /** Whose comment it is, and what the text is for. */
  readonly label: string;
  /** The button that opened it: it hands the focus over, and gets it back. */
  readonly opener: RefObject<HTMLButtonElement | null>;
  readonly onType: (draft: string) => void;
  readonly onSend: () => void;
  readonly onCancel: () => void;
}

export function CommentComposer({ text, label, opener, onType, onSend, onCancel }: CommentComposerProps) {
  const t = useT();
  const box = useRef<HTMLDivElement>(null);
  const field = useRef<HTMLTextAreaElement>(null);
  useKeepFocus(box, () => opener.current?.focus({ preventScroll: true }));
  useLayoutEffect(() => {
    // Not when a search brings its row back: the focus is in the search then.
    if (opener.current !== document.activeElement) return;
    field.current?.focus({ preventScroll: true });
    field.current?.setSelectionRange(text.draft.length, text.draft.length);
    // Once, as it opens.
  }, []);
  // Refused: back to the words, from the button that sent them too.
  const wasSending = useRef(false);
  useLayoutEffect(() => {
    if (wasSending.current && !text.sending && box.current?.contains(document.activeElement)) field.current?.focus({ preventScroll: true });
    wasSending.current = text.sending;
  }, [text.sending]);
  // All of it in view, its buttons too, and again as the on-screen keyboard comes up.
  useEffect(() => {
    const show = () => {
      if (box.current?.contains(document.activeElement)) box.current.scrollIntoView?.({ block: 'nearest' });
    };
    show();
    const { visualViewport } = window;
    visualViewport?.addEventListener('resize', show);
    return () => visualViewport?.removeEventListener('resize', show);
  }, []);
  const off = text.sending || (text.kind === 'reply' && !saysSomething(text));
  return (
    <div ref={box} className="comment-composer">
      <textarea
        ref={field}
        dir="auto"
        rows={3}
        aria-label={label}
        aria-keyshortcuts="Control+Enter Meta+Enter"
        value={text.draft}
        readOnly={text.sending}
        onChange={(event) => onType(event.target.value)}
        onKeyDown={(event) => {
          // A word still being composed keeps its keys: Escape closes no panel.
          if (event.nativeEvent.isComposing) return event.stopPropagation();
          const sends = event.key === 'Enter' && (event.ctrlKey || event.metaKey);
          if (!sends && event.key !== 'Escape') return;
          event.preventDefault();
          if (sends) onSend();
          else if (!text.sending) onCancel();
        }}
      />
      <div className="comment-composer__buttons">
        <button type="button" onClick={text.sending ? undefined : onCancel} aria-disabled={text.sending}>
          {t('common.cancel')}
        </button>
        <button type="button" className="button--primary" onClick={off ? undefined : focusing(onSend)} aria-disabled={off}>
          {t(text.kind === 'reply' ? 'comments.send' : 'comments.save')}
        </button>
      </div>
    </div>
  );
}
