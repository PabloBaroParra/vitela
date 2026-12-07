// Typed message catalogs and the function that reads them. Pure.
//
// A catalog is a flat object of messages keyed `feature.what`. English is the
// source: its type (declared `as const`) says which keys exist and which
// `{params}` each message takes; every other locale is a `Translation` of it,
// so a missing or extra key fails to compile. A message is a string with
// `{param}` holes, or a plural: `{ one, other }`, picked by the `count`
// param.

import type { Locale } from './locale';

/** A plural message: `one` for a count of 1 (in English and Spanish), `other` for every other count. */
export interface Plural {
  readonly one: string;
  readonly other: string;
}

export type Message = string | Plural;

export type Catalog = { readonly [key: string]: Message };

/** Another locale's version of `Source`: the same keys, each a message of the same kind. */
export type Translation<Source extends Catalog> = {
  readonly [Key in keyof Source]: Source[Key] extends string ? string : Plural;
};

/** Every locale's catalog. */
export type Catalogs<Source extends Catalog> = { readonly en: Source } & {
  readonly [L in Exclude<Locale, 'en'>]: Translation<Source>;
};

type HolesOf<Text> = Text extends `${string}{${infer Name}}${infer Rest}` ? Name | HolesOf<Rest> : never;

/** The params a message takes: its `{holes}`, and `count` for a plural. */
export type ParamsOf<M> = M extends string
  ? HolesOf<M>
  : M extends { readonly one: infer One; readonly other: infer Other }
    ? HolesOf<One> | HolesOf<Other> | 'count'
    : never;

type ArgsOf<M> = [ParamsOf<M>] extends [never]
  ? []
  : [params: { readonly [Name in ParamsOf<M>]: Name extends 'count' ? number : string | number }];

/** Reads one catalog: `t('save.failed', { name, reason })`. */
export type Translate<Source extends Catalog> = <Key extends keyof Source & string>(
  key: Key,
  ...params: ArgsOf<Source[Key]>
) => string;

export function createTranslator<Source extends Catalog>(catalogs: Catalogs<Source>, locale: Locale): Translate<Source> {
  const messages: Catalog = catalogs[locale];
  const plurals = new Intl.PluralRules(locale);
  return ((key: string, params?: Readonly<Record<string, string | number>>) => {
    const message = messages[key] ?? catalogs.en[key] ?? key;
    const text =
      typeof message === 'string' ? message : plurals.select(Number(params?.count)) === 'one' ? message.one : message.other;
    return params ? fill(text, params) : text;
  }) as Translate<Source>;
}

function fill(text: string, params: Readonly<Record<string, string | number>>): string {
  return text.replace(/\{(\w+)\}/g, (hole, name: string) => (name in params ? String(params[name]) : hole));
}

/** The `{params}` a message uses, sorted (both plural forms together); for checking translations. */
export function paramsOf(message: Message): string[] {
  const texts = typeof message === 'string' ? [message] : [message.one, message.other];
  const names = new Set(texts.flatMap((text) => [...text.matchAll(/\{(\w+)\}/g)].map((match) => match[1]!)));
  return [...names].sort();
}
