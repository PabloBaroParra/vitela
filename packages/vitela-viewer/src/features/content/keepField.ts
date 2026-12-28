// A press on a button leaves the panel's field its focus until the click, which
// takes what is typed in it first (`useFieldsFirst`). Left at the press, the
// field would start a step then, and the click find its button off.

import type { MouseEvent } from 'react';

const isIn = (fields: string) => document.activeElement?.matches(`${fields} input[type="text"]`) ?? false;
const buttonOf = ({ target }: MouseEvent) => (target instanceof Element ? target.closest('button') : null);

/** For the element around the buttons; `fields`: where the fields are that a press there takes first. */
export const keepField = (fields: '.content-status' | '.content-frame') => ({
  onMouseDown: (event: MouseEvent) => {
    if (buttonOf(event) && isIn(fields)) event.preventDefault();
  },
  // After the button's own: the focus goes where the press would have put it, unless it was sent elsewhere.
  onClick: (event: MouseEvent) => {
    if (isIn(fields)) buttonOf(event)?.focus({ preventScroll: true });
  },
});
