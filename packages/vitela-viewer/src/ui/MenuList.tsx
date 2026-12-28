// The open list of a menu (WAI-ARIA APG "menu" pattern): what a menu button
// (`MenuButton`) and a menu placed in the viewport (`ContextMenu`: a right
// click's, the zoom's) both show. Generic and presentational: who opens it, where it goes and which item is `active` are
// the caller's; the focus follows `active`.
//
// Keyboard: Down/Up move (wrapping), Home/End jump; Enter or Space runs the
// item; Escape closes; Tab leaves. Choosing an item closes the menu BEFORE
// its action runs, so the caller has put the focus back by then.
//
// An item that turns something on and off (`checked`) is a
// `menuitemcheckbox`; one of several choices of which one holds (`radio` too)
// is a `menuitemradio`. An item may show the `keys` that do the same, and
// carry a `description`, read out after its name; on one that is off it is why,
// shown to the pointer too.

import { Fragment, useEffect, useId, useRef, type KeyboardEvent } from 'react';

export interface MenuTool {
  readonly label: string;
  /** Busy or refused: listed, but choosing it does nothing. */
  readonly disabled?: boolean;
  /** Whether it is on: a `menuitemcheckbox`, or a `menuitemradio` with `radio`. Absent for an action. */
  readonly checked?: boolean;
  /** With `checked`: one of several choices, of which one holds. */
  readonly radio?: boolean;
  /** The keys that do the same: as `aria-keyshortcuts`, and as shown after the label. */
  readonly keys?: { readonly aria: string; readonly shown: string };
  /** Read after the label (`aria-describedby`): why it is disabled, say. */
  readonly description?: string;
  /** A line sets it, and what follows, apart from the items before it. */
  readonly startsGroup?: boolean;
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
          <Fragment key={tool.label}>
            {tool.startsGroup && <li role="separator" className="menu-button__separator" />}
            <li
              ref={(element) => {
                items.current[index] = element;
              }}
              role={tool.checked === undefined ? 'menuitem' : tool.radio ? 'menuitemradio' : 'menuitemcheckbox'}
              aria-checked={tool.checked}
              tabIndex={-1}
              aria-keyshortcuts={tool.keys?.aria}
              aria-disabled={tool.disabled || undefined}
              aria-describedby={tool.description ? `${descriptionId}-${index}` : undefined}
              title={tool.disabled ? tool.description : undefined}
              className="menu-button__item"
              onClick={() => choose(tool)}
              onPointerMove={() => listening.current && onActive(index)}
            >
              {tool.label}
              {tool.keys && (
                <span className="menu-button__keys" aria-hidden="true">
                  {tool.keys.shown}
                </span>
              )}
            </li>
          </Fragment>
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
