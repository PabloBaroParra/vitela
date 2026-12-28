// Which text a press or an arrow means while a format waits to be given,
// pure. The text is told as in the Linux shell: only text counts, whatever is
// painted over it, and it is the whole block the core reads there
// (`readParagraphBlocks`), a paragraph or a line.

import type { ContentRun, PageContent, PagePoint, TextBlock } from '@vitela/core';
import { itemAt } from './contentModel';

/** How much of a long text the status line reads. */
const TOLD_LETTERS = 80;

/** The run under `point`, or `null`. */
export function textAt(content: PageContent, point: PagePoint): ContentRun | null {
  const found = itemAt({ ...content, images: [], paths: [] }, point);
  return found?.kind === 'run' ? found : null;
}

/** The runs of `content` that `ids` name, in that order; none when one is not there. */
export function runsNamed(content: PageContent, ids: readonly number[]): ContentRun[] {
  const runs = ids.flatMap((id) => content.runs.find((run) => run.id === id) ?? []);
  return runs.length === ids.length ? runs : [];
}

/** All the runs of the block `run` is part of, or it alone. */
export function blockOf(content: PageContent, blocks: readonly TextBlock[], run: ContentRun): ContentRun[] {
  const block = blocks.find(({ runIds }) => runIds.includes(run.id));
  const runs = block ? runsNamed(content, block.runIds) : [];
  return runs.length > 0 ? runs : [run];
}

/** The blocks with something to read. */
export function readable(blocks: readonly TextBlock[]): TextBlock[] {
  return blocks.filter(({ text }) => text.trim() !== '');
}

/** `text` on one line, cut short. */
export function told(text: string): string {
  const letters = [...text.trim().replace(/\s+/g, ' ')];
  return letters.length > TOLD_LETTERS ? `${letters.slice(0, TOLD_LETTERS).join('').trimEnd()}…` : letters.join('');
}
