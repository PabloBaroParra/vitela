// Whether an undo or a redo pressed behind steps still running does anything,
// decided when its turn comes: every press before it has ended by then, and
// the document says what there is to undo and redo. So the keys pressed in a
// burst end as they would pressed slowly, one after another. The one
// exception is an undo pressed for a change that is then refused: there is
// nothing of it to take back, and the step before it is not what was meant.
// Pure.

/** One press and how it ended: it changed the history, it was refused (or dropped as the viewer closed), or there was nothing to do. */
export interface Ended {
  readonly press: 'change' | 'undo' | 'redo';
  readonly end: 'recorded' | 'refused' | 'nothing';
}

/** What the document can undo and redo now. */
export interface History {
  readonly canUndo: boolean;
  readonly canRedo: boolean;
}

/** Whether the newest of `ended`, oldest first, is a refused change; one with nothing to do is as if never pressed. */
export function behindRefusal(ended: readonly Ended[]): boolean {
  const newest = ended.filter(({ press, end }) => press !== 'change' || end !== 'nothing').at(-1);
  return newest?.press === 'change' && newest.end === 'refused';
}

/** Whether `press` runs, given the presses before it in its burst and the history they left. */
export function runs(press: 'undo' | 'redo', ended: readonly Ended[], { canUndo, canRedo }: History): boolean {
  return press === 'undo' ? canUndo && !behindRefusal(ended) : canRedo;
}
