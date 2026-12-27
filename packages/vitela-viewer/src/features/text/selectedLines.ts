// The selected lines as they show on screen, in viewport coordinates: read
// from the page itself, so they are right whatever scrolls or transforms it.

/** The boxes of the selected lines drawn inside `within`. */
export function selectedLinesIn(within: Element): DOMRect[] {
  return Array.from(within.querySelectorAll('.text-selection'), (line) => line.getBoundingClientRect());
}

/** Whether the point `x`, `y` is on one of `boxes`. */
export function isOn(boxes: readonly DOMRect[], x: number, y: number): boolean {
  return boxes.some((box) => box.left <= x && x <= box.right && box.top <= y && y <= box.bottom);
}

/** The last of `boxes` that shows, at least in part, inside `view`. */
export function lastShown(boxes: readonly DOMRect[], view: DOMRect): DOMRect | undefined {
  return boxes.filter((box) => box.left < view.right && view.left < box.right && box.top < view.bottom && view.top < box.bottom).at(-1);
}
