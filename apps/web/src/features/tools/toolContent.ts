// What a tool's page says about the tool below its open action: a short
// intro (what it does, in plain steps) and three questions people ask about
// it. The app shows it on the tool's landing (ToolAbout) and the build
// writes the same words into the tool's prefixed static pages
// (src/features/seo), so crawlers and people read one text.
//
// The words are message keys (i18n/messages/toolContent.ts). Every claim in
// them is something the web build does; check the code before changing one.
//
// Types only from the messages, so Vite's config can load it in Node.

import type { en as contentMessages } from '../../i18n/messages/toolContent';
import type { Tool, ToolId } from './tools';

export type ToolContentKey = keyof typeof contentMessages;

export interface ToolFaq {
  readonly question: ToolContentKey;
  readonly answer: ToolContentKey;
}

export interface ToolContent {
  readonly intro: ToolContentKey;
  readonly faqs: readonly [ToolFaq, ToolFaq, ToolFaq];
}

/** Keys of one tool's content, by the `toolContent.<name>…` convention. */
type Stem<Name extends string> = {
  readonly intro: `toolContent.${Name}Intro`;
  readonly faqs: readonly [
    { readonly question: `toolContent.${Name}Q1`; readonly answer: `toolContent.${Name}A1` },
    { readonly question: `toolContent.${Name}Q2`; readonly answer: `toolContent.${Name}A2` },
    { readonly question: `toolContent.${Name}Q3`; readonly answer: `toolContent.${Name}A3` },
  ];
};

function stem<Name extends string>(name: Name): Stem<Name> {
  const key = <Part extends string>(part: Part) => `toolContent.${name}${part}` as const;
  return {
    intro: key('Intro'),
    faqs: [
      { question: key('Q1'), answer: key('A1') },
      { question: key('Q2'), answer: key('A2') },
      { question: key('Q3'), answer: key('A3') },
    ],
  };
}

/** Each tool's content; a new tool fails to compile until it has its messages. */
export const TOOL_CONTENT: Record<ToolId, ToolContent> = {
  view: stem('view'),
  merge: stem('merge'),
  split: stem('split'),
  organize: stem('organize'),
  rotate: stem('rotate'),
  compress: stem('compress'),
  edit: stem('edit'),
  annotate: stem('annotate'),
  forms: stem('forms'),
  watermark: stem('watermark'),
  sign: stem('sign'),
  protect: stem('protect'),
  unlock: stem('unlock'),
  'pdf-to-image': stem('pdfToImage'),
  'images-to-pdf': stem('imagesToPdf'),
};

export function toolContentOf(tool: Pick<Tool, 'id'>): ToolContent {
  return TOOL_CONTENT[tool.id];
}
