// The open list of a menu (WAI-ARIA APG "menu" pattern): what a menu button
// (`MenuButton`) and a right-click menu (`ContextMenu`) both show. Generic and
// presentational: who opens it, where it goes and which item is `active` are
// the caller's; the focus follows `active`.
//
// Keyboard: Down/Up move (wrapping), Home/End jump; Enter or Space runs the
// item; Escape closes; Tab leaves. Choosing an item closes the menu BEFORE
// its action runs, so the caller has put the focus back by then.
//
// An item that turns something on and off (`checked`) is a
// `menuitemcheckbox`; an item may carry a `description` (why it is off, say),
// read out after its name.

import { useEffect, useId, useRef, type KeyboardEvent } from 'react';

export interface MenuTool {
  readonly label: string;
  /** Busy or refused: listed, but choosing it does nothing. */
  readonly disabled?: boolean;
  /** A toggle's state: the item is a `menuitemcheckbox`. Absent for an action. */
  readonly checked?: boolean;
  /** Read after the label (`aria-describedby`): why it is disabled, say. */
  readonly description?: string;
  readonly onSelect: () => void;
}

interface MenuListProps {
  readonly id?: string;
  /** The menu's name: its own, or the id of the element that has it. */
  readonly label?: string;
  readonly labelledBy?: string;
  readonly tools: readonly MenuTool[];
  /** The item that has the focus. */
  readonly active: number;
  readonly onActive: (index: number) => void;
  /** Escape, or an item was chosen: close and give the focus back. */
  readonly onClose: () => void;
  /** Tab: close, and let the key go on to the next control. */
  readonly onLeave: () => void;
}

export function MenuList({ id, label, labelledBy, tools, active, onActive, onClose, onLeave }: MenuListProps) {
  // Whether the list may still take the focus. `close` turns it off at once,
  // before the closed menu is rendered away, so nothing pulls the focus back
  // off the button in between: neither a pointermove WebKit delivers over the
  // item just clicked, nor the focus effect of an earlier hover that React
  // runs only after the click handler.
  const listening = useRef(true);
  listening.current = true;
  const items = useRef<(HTMLLIElement | null)[]>([]);
  const descriptionId = useId();

  useEffect(() => {
    if (listening.current) items.current[active]?.focus();
  }, [active]);

  const close = () => {
    listening.current = false;
    onClose();
  };

  const choose = (tool: MenuTool) => {
    if (tool.disabled) return;
    close();
    tool.onSelect();
  };

  const last = tools.length - 1;

  const onKeyDown = (event: KeyboardEvent) => {
    if (event.key === 'Tab') {
      // Leaves for the next control, as the Tab would anyway.
      onLeave();
      return;
    }
    const move: Record<string, () => void> = {
      ArrowDown: () => onActive(active === last ? 0 : active + 1),
      ArrowUp: () => onActive(active === 0 ? last : active - 1),
      Home: () => onActive(0),
      End: () => onActive(last),
      Escape: close,
      Enter: () => choose(tools[active]!),
      ' ': () => choose(tools[active]!),
    };
    const act = move[event.key];
    if (!act) return;
    event.preventDefault();
    event.stopPropagation();
    act();
  };

  return (
    <>
      <ul id={id} className="menu-button__list" role="menu" aria-label={label} aria-labelledby={labelledBy} onKeyDown={onKeyDown}>
        {tools.map((tool, index) => (
          <li
            key={tool.label}
            ref={(element) => {
              items.current[index] = element;
            }}
            role={tool.checked === undefined ? 'menuitem' : 'menuitemcheckbox'}
            aria-checked={tool.checked}
            tabIndex={-1}
            aria-disabled={tool.disabled || undefined}
            aria-describedby={tool.description ? `${descriptionId}-${index}` : undefined}
            className="menu-button__item"
            onClick={() => choose(tool)}
            onPointerMove={() => listening.current && onActive(index)}
          >
            {tool.label}
          </li>
        ))}
      </ul>
      {tools.map(
        (tool, index) =>
          tool.description && (
            <span key={tool.label} id={`${descriptionId}-${index}`} className="visually-hidden">
              {tool.description}
            </span>
          ),
      )}
    </>
  );
}
