// The two summary formats. The expected texts of `review` are the Linux
// shell's own (apps/linux-gtk/src/app/comments/summary/tests.rs): on such
// comments both shells write the same file. On hostile ones the web guards
// more; the tests that say "unlike Linux" are those differences.

import { describe, expect, it } from 'vitest';
import type { CommentThread } from '@vitela/core';
import { viewerCatalogs } from '../../i18n/catalog';
import { createTranslator } from '../../i18n/translate';
import { dateText, kindText, readingOrder, shownThreads, summaryFileName, type Summary } from './summary';
import { csvField, summaryCsv } from './summaryCsv';
import { escapeLine, summaryMarkdown } from './summaryMarkdown';

const en = createTranslator(viewerCatalogs, 'en');
const es = createTranslator(viewerCatalogs, 'es');

const thread = (pageIndex: number, author: string | null, contents: string, over: Partial<CommentThread> = {}): CommentThread => ({
  pageIndex,
  rect: { left: 0, top: 0, width: 10, height: 10 },
  subtype: 'Text',
  contents,
  author,
  date: null,
  color: null,
  resolved: false,
  replies: [],
  // As the core lists them: a row each.
  listed: [{ author, contents }, ...(over.replies ?? [])],
  ...over,
});

const threads = [
  thread(0, 'Ana', 'Check the totals', {
    subtype: 'Highlight',
    color: { r: 255, g: 230, b: 0 },
    resolved: true,
    date: 'D:20261210090500Z',
    replies: [
      { author: 'Ben', date: "D:20261211090500+01'00'", contents: 'Fixed' },
      { author: null, date: null, contents: 'Thanks\nsee page 4' },
    ],
  }),
  thread(0, null, 'Typo'),
  thread(2, 'Ana', 'Missing figure', { date: "D:20261212090500-05'30'" }),
];
const review: Summary = { document: 'report.pdf', threads, total: 3 };
const only = (...listed: CommentThread[]): Summary => ({ document: 'a.pdf', threads: listed, total: listed.length });

describe('the Markdown summary', () => {
  it('lists the comments per page with their replies, as Linux does', () => {
    expect(summaryMarkdown(en, review)).toBe(
      [
        '# Comments on report.pdf',
        '',
        '3 comments.',
        '',
        '## Page 1',
        '',
        '### 1. Highlight · Ana · 2026-12-10 09:05 UTC · Resolved',
        '',
        'Color: #FFE600',
        '',
        '> Check the totals',
        '',
        '- **Ben** · 2026-12-11 09:05 +01:00: Fixed',
        '- **No author**: Thanks',
        '  see page 4',
        '',
        '### 2. Note · No author · Open',
        '',
        '> Typo',
        '',
        '## Page 3',
        '',
        '### 3. Note · Ana · 2026-12-12 09:05 -05:30 · Open',
        '',
        '> Missing figure',
        '',
      ].join('\n'),
    );
  });

  it('says when only the shown comments are listed', () => {
    expect(summaryMarkdown(en, { ...review, total: 12 })).toContain('\n3 of 12 comments: the ones the search and filters show.\n');
  });

  it('keeps a quoted blank line and marks a missing text', () => {
    const text = summaryMarkdown(en, only(thread(0, null, 'First\n\nThird'), thread(0, null, '  ')));
    expect(text).toContain('> First\n>\n> Third\n');
    expect(text).toContain('> *(no text)*\n');
  });

  it.each([
    ['# Done', '\\# Done'],
    ['- item', '\\- item'],
    ['1. first', '1\\. first'],
    ['2) second', '2\\) second'],
    ['> quoted', '\\> quoted'],
    ['=== ', '\\=== '],
    ['*see* [link](x) <b>', '\\*see\\* \\[link\\](x) \\<b\\>'],
    ['a_b | c', 'a\\_b \\| c'],
    ['C:\\temp `x` ~~y~~', 'C:\\\\temp \\`x\\` \\~\\~y\\~\\~'],
    ['    code', '&#32;&#32;&#32;&#32;code'],
    ['2024 total. Done!', '2024 total. Done!'],
    // Unlike Linux.
    ['&lt;b&gt; & co', '\\&lt;b\\&gt; \\& co'],
    ['  &#35;', '&#32;&#32;\\&#35;'],
    ['مرحبا 👩‍👩‍👧 done', 'مرحبا 👩‍👩‍👧 done'],
  ])('escapes %j', (line, escaped) => expect(escapeLine(line)).toBe(escaped));

  it('escapes names, and lets no line break out of a heading or a quote', () => {
    const text = summaryMarkdown(en, {
      ...only(thread(0, '*Eve*\n# Fake', 'one\r# two\r\nthree', { replies: [{ author: 'B\rC', date: null, contents: 'x\r- y' }] })),
      document: 'my_file\n.pdf',
    });
    expect(text).toContain('# Comments on my\\_file .pdf\n');
    expect(text).toContain('### 1. Note · \\*Eve\\* # Fake · Open\n');
    expect(text).toContain('> one\n> \\# two\n> three\n');
    expect(text).toContain('- **B C**: x\n  \\- y\n');
    expect(text).not.toContain('\r');
  });
});

const LINES = 200_000;
it.each([
  ['Markdown', summaryMarkdown],
  ['CSV', summaryCsv],
])('writes a comment and a reply of 200,000 lines each as %s', (_format, write) => {
  const text = Array(LINES).fill('x').join('\n');
  const written = write(en, only(thread(0, null, text, { replies: [{ author: null, date: null, contents: text }] })));
  expect(written.split('\n').length).toBeGreaterThan(2 * LINES);
});

it('writes 200,000 comments', () => {
  const listed = Array<CommentThread>(LINES).fill(thread(0, null, 'x'));
  expect(summaryMarkdown(en, { document: 'a.pdf', threads: listed, total: LINES })).toContain(`### ${LINES}. `);
  expect(summaryCsv(en, { document: 'a.pdf', threads: listed, total: LINES })).toContain(`\r\n${LINES},1,`);
  expect(readingOrder(listed)).toHaveLength(LINES);
});

describe('the CSV summary', () => {
  it('has a row per comment, replies included, as Linux does', () => {
    expect(summaryCsv(en, review)).toBe(
      '\uFEFFThread,Page,Type,Entry,Author,Date,Color,Status,Text\r\n' +
        '1,1,Highlight,Comment,Ana,2026-12-10 09:05 UTC,#FFE600,Resolved,Check the totals\r\n' +
        '1,1,Highlight,Reply,Ben,2026-12-11 09:05 +01:00,#FFE600,Resolved,Fixed\r\n' +
        '1,1,Highlight,Reply,No author,,#FFE600,Resolved,"Thanks\nsee page 4"\r\n' +
        '2,1,Note,Comment,No author,,,Open,Typo\r\n' +
        '3,3,Note,Comment,Ana,2026-12-12 09:05 -05:30,,Open,Missing figure\r\n',
    );
  });

  it.each([
    ['plain', 'plain'],
    ['a, b', '"a, b"'],
    ['say "hi"', '"say ""hi"""'],
    ['=HYPERLINK("x")', '"\'=HYPERLINK(""x"")"'],
    ['+1', "'+1"],
    ['-1', "'-1"],
    ['@SUM(A1)', "'@SUM(A1)"],
    ['\tx', "'\tx"],
    // The second is where a line starts.
    ['\r=1', '"\'\r\'=1"'],
    ['one\rtwo', '"one\rtwo"'],
    ['שלום 👋 | *x*', 'שלום 👋 | *x*'],
  ])('writes %j as a field that is only text', (field, written) => expect(csvField(field)).toBe(written));

  // Unlike Linux: a spreadsheet that splits at `;` or a tab, or that does not
  // see our quotes, starts a cell in the middle of the text.
  it.each([
    ['note;=1+1', "note;'=1+1"],
    ['note;  @SUM(A1)', "note;'  @SUM(A1)"],
    ['a;-1;+2', "a;'-1;'+2"],
    ['a\t=1', "a\t'=1"],
    ['a\n=1', '"a\n\'=1"'],
    ['a\r\n \u00a0=1', '"a\r\n\' \u00a0=1"'],
    ['a\n\n=1', '"a\n\n\'=1"'],
    // The quote would be read away and leave the formula.
    ['a;"=1+1', '"a;\'""=1+1"'],
    ['a; b = c - d', 'a; b = c - d'],
    ['x=1', 'x=1'],
  ])('defuses %j where another spreadsheet would start a cell', (field, written) => expect(csvField(field)).toBe(written));

  it('defuses a formula behind spaces, and one in a name', () => {
    const text = summaryCsv(en, only(thread(0, ' =1+1', '\n  =2+2')));
    expect(text).toContain("1,1,Note,Comment,'=1+1,,,Open,'=2+2\r\n");
  });
});

it('writes a summary of no comments as its heading alone', () => {
  expect(summaryMarkdown(en, only())).toBe('# Comments on a.pdf\n\n0 comments.\n');
  expect(summaryCsv(en, only())).toBe('\uFEFFThread,Page,Type,Entry,Author,Date,Color,Status,Text\r\n');
});

it('follows the language of the editor', () => {
  const text = summaryMarkdown(es, { ...review, total: 5 });
  expect(text.startsWith('# Comentarios de report.pdf\n\n')).toBe(true);
  expect(text).toContain('3 de 5 comentarios: los que muestran la búsqueda y los filtros.');
  expect(text).toContain('## Página 1');
  expect(text).toContain('### 1. Resaltado · Ana · 2026-12-10 09:05 UTC · Resuelto');
  expect(text).toContain('### 2. Nota · Sin autor · Abierto');
  const table = summaryCsv(es, review);
  expect(table.startsWith('\uFEFFHilo,Página,Tipo,Entrada,Autor,Fecha,Color,Estado,Texto\r\n')).toBe(true);
  expect(table).toContain(',Respuesta,Ben,');
});

it('names the file after the document, in the language of the editor', () => {
  expect(summaryFileName(en, 'report.pdf', 'markdown')).toBe('report-comments.md');
  expect(summaryFileName(en, 'REPORT.PDF', 'csv')).toBe('REPORT-comments.csv');
  // Unlike Linux, which keeps this extension.
  expect(summaryFileName(en, 'Report.Pdf', 'markdown')).toBe('Report-comments.md');
  expect(summaryFileName(en, 'report.pdf.backup', 'csv')).toBe('report.pdf.backup-comments.csv');
  expect(summaryFileName(es, 'informe.pdf', 'csv')).toBe('informe-comentarios.csv');
  expect(summaryFileName(en, '.pdf', 'csv')).toBe('document-comments.csv');
});

it('names every kind of annotation, a strange one as other', () => {
  const kinds = ['Text', 'Squiggly', 'StrikeOut', 'Ink', 'PolyLine', 'FreeText', 'Stamp', 'Caret', 'constructor'];
  expect(kinds.map((subtype) => kindText(en, thread(0, null, '', { subtype })))).toEqual([
    'Note', 'Underline', 'Strikeout', 'Ink', 'Shape', 'Free text', 'Stamp', 'Other', 'Other',
  ]);
});

it('leaves out a date that is not in the full form', () => {
  expect(dateText({ contents: '', author: null, date: 'yesterday' })).toBe('');
});

it('reads each page from the top down, then across, whatever the order of the file', () => {
  const at = (pageIndex: number, contents: string, top: number, left = 0) => thread(pageIndex, null, contents, { rect: { left, top, width: 1, height: 1 } });
  const listed = [at(1, 'e', 0), at(0, 'd', 9), at(0, 'b', 5, 1), at(0, 'c', 5, 2), at(0, 'a', 1)];
  expect(readingOrder(listed).map(({ contents }) => contents).join('')).toBe('abcde');
});

describe('the shown threads', () => {
  const found = (query: string, ...picked: (string | null)[]) => shownThreads(threads, { query, picked: new Set(picked) }).map(({ contents }) => contents);
  it('are those with a comment or a reply the panel lists', () => {
    expect(found('TOTALS')).toEqual(['Check the totals']);
    expect(found('fixed')).toEqual(['Check the totals']);
    expect(found('', 'Ben')).toEqual(['Check the totals']);
    expect(found('', null)).toEqual(['Check the totals', 'Typo']);
    expect(found('figure', 'Ana')).toEqual(['Missing figure']);
    // No single comment has both, so the panel lists none.
    expect(found('totals ben')).toEqual([]);
    expect(found('totals', 'Ben')).toEqual([]);
  });

  it('are those of every row the panel lists, a review state with text included', () => {
    const settled = thread(0, 'Ana', 'Check', {
      listed: [
        { author: 'Ana', contents: 'Check' },
        { author: 'Ben', contents: 'Completed set by Ben' },
      ],
    });
    expect(shownThreads([settled, ...threads], { query: 'completed', picked: new Set(['Ben']) })).toEqual([settled]);
  });
});
