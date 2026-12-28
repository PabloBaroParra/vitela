import { describe, expect, it } from 'vitest';
import type { CommentReply, CommentThread } from '@vitela/core';
import { commentThread } from '../../test/commentThread';
import { authorOf, authorsIn, foldText, foundInReplies, keeper, keepPresent, narrow, terms } from './commentFilter';
import type { CommentEntry } from './stops';

const reply = (contents: string, author: string | null = null): CommentReply => ({ contents, author, date: null });
const comment = (contents: string, author: string | null = null, ...replies: CommentReply[]) => commentThread(contents, { author, replies });
const entriesOf = (...comments: CommentThread[]): CommentEntry[] => comments.map((one, index) => ({ key: String(index), id: null, comment: one }));
const finds = (query: string, one: CommentThread) => keeper(query, new Set())(one);

describe('foldText', () => {
  it('lowers the case and drops the accents', () => {
    expect(foldText('PÁGINA')).toBe('pagina');
    expect(foldText('Añadir Ü')).toBe('anadir u');
    expect(foldText('Ação Çà')).toBe('acao ca');
  });

  it('spells out the letters that are not a base and an accent', () => {
    expect(foldText('Œuvre Straße Æ')).toBe('oeuvre strasse ae');
    expect(foldText('Łódź Øre Đ ħ ı ŧ ŀ')).toBe('lodz ore d h i t l');
  });

  it('reads an accent typed apart like one in the letter', () => {
    expect(foldText('revisio\u0301n')).toBe(foldText('revisión'));
  });

  it('reads a final sigma like any other', () => {
    // Lower-cased, the last letter of ΦΙΛΟΣ is a final one; inside a longer word it is not.
    expect(foldText('ΦΙΛΟΣ')).toBe('φιλοσ');
    expect(finds('ΦΙΛΟΣ', comment('φιλοσοφία'))).toBe(true);
    expect(finds('φίλοσ', comment('ο φίλος'))).toBe(true);
  });

  it('keeps everything else', () => {
    expect(foldText('PDF-2 / x_y')).toBe('pdf-2 / x_y');
    expect(foldText('日本 が 한국')).toBe('日本 が 한국');
  });
});

describe('the search', () => {
  it('matches everything with a blank query', () => {
    expect(terms(' \t ')).toEqual([]);
    expect(finds('', comment('anything'))).toBe(true);
  });

  it('searches the text whatever its case and accents', () => {
    const one = comment('Falta la revisión del Índice');
    for (const query of ['revision', 'REVISIÓN', 'indice']) expect(finds(query, one), query).toBe(true);
    expect(finds('portada', one)).toBe(false);
  });

  it('searches the author too', () => {
    expect(finds('munoz', comment('Check', 'Ana Muñoz'))).toBe(true);
  });

  it('wants every word, in any order', () => {
    const one = comment('Check the totals', 'Ana');
    expect(finds('totals  ana', one)).toBe(true);
    expect(finds('totals pedro', one)).toBe(false);
  });

  it('does not find a word across the author and the text', () => {
    const one = comment('bel', 'Ana');
    expect(finds('anabel', one)).toBe(false);
    expect(finds('ana bel', one)).toBe(true);
  });

  it('searches the replies and who wrote them, for words anywhere in the conversation', () => {
    const one = comment('Check the totals', 'Ana', reply('Corrección hecha', 'José'), reply(''));
    for (const query of ['correccion', 'jose', 'totals hecha', 'ana jose']) expect(finds(query, one), query).toBe(true);
    expect(finds('totals missing', one)).toBe(false);
    expect(finds('hechajose', one)).toBe(false);
  });
});

describe('the authors', () => {
  it('lists each once, alphabetically whatever the case and accents, none last', () => {
    const entries = entriesOf(comment('1'), comment('2', 'Zoe'), comment('3', 'álvaro'), comment('4', 'Bea'), comment('5', 'Zoe'));
    expect(authorsIn(entries)).toEqual(['álvaro', 'Bea', 'Zoe', null]);
  });

  it('lists the ones who only replied', () => {
    expect(authorsIn(entriesOf(comment('1', 'Zoe', reply('a', 'Bea'), reply('b'))))).toEqual(['Bea', 'Zoe', null]);
  });

  it('reads a blank author as none, and drops the space around a name', () => {
    expect([authorOf(comment('x', '  ')), authorOf(comment('x', '')), authorOf(comment('x', ' Ana '))]).toEqual([null, null, 'Ana']);
  });

  it('drops the picked ones no comment has any more', () => {
    expect([...keepPresent(new Set(['Ana', 'Bea', null]), ['Bea', 'Zoe', null])]).toEqual(['Bea', null]);
  });

  it('drops them all when there is no choice left to make', () => {
    expect(keepPresent(new Set(['Ana']), ['Ana']).size).toBe(0);
  });

  it('gives the same set back when nothing is dropped', () => {
    const picked = new Set(['Ana']);
    expect(keepPresent(picked, ['Ana', 'Bea'])).toBe(picked);
  });
});

describe('narrow', () => {
  const entries = entriesOf(comment('Check totals', 'Ana'), comment('Check title', 'Bea'), comment('Check index'), comment('Fine', 'Ana'));
  const shown = (query: string, ...picked: (string | null)[]) => narrow(entries, query, new Set(picked)).map(({ key }) => key);

  it('keeps every comment, in order, with nothing asked', () => {
    expect(shown('')).toEqual(['0', '1', '2', '3']);
  });

  it('takes any of the authors picked', () => {
    expect(shown('', 'Ana', null)).toEqual(['0', '2', '3']);
  });

  it('wants both the search and the filter to keep it', () => {
    expect(shown('check', 'Ana')).toEqual(['0']);
    expect(shown('title', 'Ana')).toEqual([]);
  });

  it('takes a comment by an author who only replied', () => {
    const talk = entriesOf(comment('One', 'Ana', reply('Two', 'Bea')), comment('Three', 'Ana'));
    expect(narrow(talk, '', new Set(['Bea'])).map(({ key }) => key)).toEqual(['0']);
  });
});

describe('what is found in the replies', () => {
  const talk = entriesOf(comment('Total', 'Ana', reply('Fixed total', 'Bea')), comment('Total', 'Ana', reply('Thanks')), comment('Fixed', 'Bea'));
  const found = (query: string, ...picked: (string | null)[]) => [...foundInReplies(talk, query, new Set(picked))];

  it('is any of the words, or an author picked', () => {
    expect(found('total')).toEqual(['0']);
    expect(found('thanks total')).toEqual(['0', '1']);
    expect(found('', 'Bea')).toEqual(['0']);
    expect(found('', null)).toEqual(['1']);
  });

  it('is nothing with nothing asked', () => {
    expect(found(' ')).toEqual([]);
  });
});
