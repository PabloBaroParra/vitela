// Which undo and redo of a burst of presses run: the document ends as it
// would with the same keys pressed slowly, but for an undo pressed for a
// change the core refused.

import { describe, expect, it } from 'vitest';
import { behindRefusal, runs, type Ended } from './undoQueue';

/** A change that goes in (`a`, `b`…), one refused (`!`), one with nothing to do (`-`), an undo or a redo. */
type Key = string;

/** Presses `keys` while the first still runs, on a document with `done` applied and `undone` to redo; what it ends with. */
function press(keys: readonly Key[], done: string, undone = ''): string {
  const [applied, redoable] = [[...done], [...undone]];
  const ended: Ended[] = [];
  for (const key of keys) {
    if (key === 'undo' || key === 'redo') {
      const [from, to] = key === 'undo' ? [applied, redoable] : [redoable, applied];
      const run = runs(key, ended, { canUndo: applied.length > 0, canRedo: redoable.length > 0 });
      if (run) to.push(from.pop()!);
      ended.push({ press: key, end: run ? 'recorded' : 'nothing' });
    } else if (key === '!') ended.push({ press: 'change', end: 'refused' });
    else if (key === '-') ended.push({ press: 'change', end: 'nothing' });
    else {
      applied.push(key);
      redoable.length = 0;
      ended.push({ press: 'change', end: 'recorded' });
    }
  }
  return applied.join('');
}

describe('the undo and redo of a burst', () => {
  it.each<[string, Key[], string, string, string]>([
    ['an undo with nothing before it', ['undo'], 'x', '', ''],
    ['a redo with nothing before it', ['redo'], 'x', 'y', 'xy'],
    ['an undo of the change before it', ['a', 'undo'], 'x', '', 'x'],
    ['a redo that brings back what the undo before it took', ['a', 'b', 'undo', 'redo'], '', '', 'ab'],
    ['an undo of the redo that ran after a refused change', ['!', 'redo', 'undo'], 'x', 'y', 'x'],
    ['an undo behind a change with nothing to do', ['a', '-', 'undo'], 'x', '', 'x'],
    ['an undo behind nothing but such a change', ['-', 'undo'], 'x', '', ''],
    ['an undo behind a refused change', ['!', 'undo'], 'x', '', 'x'],
    ['the same with a change with nothing to do between', ['!', '-', 'undo'], 'x', '', 'x'],
    ['several undos', ['a', 'b', 'undo', 'undo', 'undo'], 'xy', '', 'x'],
    ['more undos than steps', ['a', 'undo', 'undo', 'undo'], '', '', ''],
    ['several undos and redos', ['a', 'b', 'c', 'undo', 'undo', 'redo', 'redo'], '', '', 'abc'],
    ['more redos than undos', ['a', 'b', 'undo', 'redo', 'redo'], '', '', 'ab'],
    ['undo and redo in turn', ['a', 'undo', 'redo', 'undo', 'redo'], '', '', 'a'],
    ['a redo after a change that went in', ['a', 'redo'], 'x', 'y', 'xa'],
    ['a redo after an undo and a change that went in', ['undo', 'a', 'redo'], 'xy', '', 'xa'],
    ['a redo after a refused change', ['!', 'redo'], 'x', 'y', 'xy'],
    ['a refused change among good ones, the undo behind a good one', ['a', '!', 'b', 'undo'], '', '', 'a'],
    ['a refused change last, one undo for it and one for the good one', ['a', '!', 'undo', 'undo'], 'x', '', 'x'],
    ['two refused changes, which one undo answers', ['a', '!', '!', 'undo', 'undo'], 'x', '', 'x'],
  ])('%s', (_what, keys, done, undone, ends) => {
    expect(press(keys, done, undone)).toBe(ends);
  });

  it('says whether the newest press was a refused change', () => {
    const refused: Ended = { press: 'change', end: 'refused' };
    expect(behindRefusal([])).toBe(false);
    expect(behindRefusal([refused])).toBe(true);
    expect(behindRefusal([refused, { press: 'change', end: 'nothing' }])).toBe(true);
    expect(behindRefusal([refused, { press: 'undo', end: 'nothing' }])).toBe(false);
    expect(behindRefusal([{ press: 'undo', end: 'refused' }])).toBe(false);
  });
});
