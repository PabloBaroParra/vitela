// A field still being typed in (a form field, a size) goes into the document
// when the focus leaves it. A key pressed in it moves no focus, so what it
// asks for would miss the text: this tells the field it was left, which sends
// it. The focus itself stays: giving it back would scroll the pages to the
// field. A dialog's own fields are left alone (its buttons say what to do with
// them), and so is the page number, which is no part of the document.

const TYPED_IN = 'input:not(.page-field__input), textarea, [contenteditable]';

export function commitOpenField(): void {
  const field = document.activeElement;
  if (!(field instanceof HTMLElement) || !field.matches(TYPED_IN) || !field.closest('.vitela') || field.closest('dialog')) return;
  // What React's onBlur listens to.
  field.dispatchEvent(new FocusEvent('focusout', { bubbles: true }));
}
