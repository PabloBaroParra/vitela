// The size of a text box's text as its field holds it: typed, and taken with
// Enter, as the field is left (a save leaves it, see `commitOpenField`) or as
// it goes away with its box; or stepped from the size asked for last, landed
// or not. What is no size puts the field back. Container logic only.

import { useLayoutEffect, useRef, useState } from 'react';
import { usePending } from '../../ui/usePending';
import { parseSize, stepSize } from '../content/textLook';
import { BOX_TEXT_SIZES } from './textBoxStyle';

/** `onSize` ends once the size has been taken, or refused. */
export function useTextSize(sizePt: number, onSize: (sizePt: number) => void | Promise<unknown>, onInvalid: () => void) {
  const { shown, choose } = usePending(sizePt);
  const [text, setText] = useState<string | null>(null);
  /** Twin of `text`, read as the field is left in the event that changed it. */
  const typed = useRef<string | null>(null);
  const type = (next: string | null) => {
    typed.current = next;
    setText(next);
  };
  const give = (size: number | null) => {
    type(null);
    if (size === null) onInvalid();
    else if (size !== shown) void choose(size, async () => onSize(size));
  };
  const commit = () => {
    if (typed.current !== null) give(parseSize(typed.current, BOX_TEXT_SIZES));
  };
  const step = (by: number) => {
    const from = typed.current === null ? shown : parseSize(typed.current, BOX_TEXT_SIZES);
    give(from === null ? null : stepSize(from, by, BOX_TEXT_SIZES));
  };
  const last = useRef(commit);
  useLayoutEffect(() => {
    last.current = commit;
  });
  useLayoutEffect(() => () => last.current(), []);
  return { text: text ?? String(shown), type, commit, cancel: () => type(null), step };
}
