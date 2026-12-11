// Fixed-language URLs. `/` and the unprefixed tool routes follow the
// browser's languages; `/es/…` and `/en/…` are the same pages in one
// language, whatever the browser prefers, so a search engine (which renders
// in English) can find each language at its own address. The language is the
// first path segment: `/es/` is the Spanish home, `/es/edit` the Spanish
// Edit PDF. Pure and free of runtime imports, so the build's static pages
// (src/features/seo) use it in Node too.

import type { Locale } from '@vitela/viewer';

/** The languages a path can be prefixed with: all of LOCALES (localePath.test.ts pins it). */
export const PATH_LOCALES: readonly Locale[] = ['en', 'es'];

export interface LocalePath {
  /** The prefix's language, or null for an unprefixed path. */
  readonly locale: Locale | null;
  /** The path inside the app, as the router reads it (`/`, `/edit`). */
  readonly path: string;
}

/** Splits `/es/edit` into `es` and `/edit`; `/es` and `/es/` are the Spanish home. */
export function splitLocale(pathname: string): LocalePath {
  const match = /^\/([^/]+)(\/.*)?$/.exec(pathname);
  const locale = PATH_LOCALES.find((candidate) => candidate === match?.[1]);
  if (!match || !locale) return { locale: null, path: pathname };
  return { locale, path: match[2] ?? '/' };
}

/** The language a path is fixed to, or null when the page follows the browser. */
export function localeOfPath(pathname: string): Locale | null {
  return splitLocale(pathname).locale;
}

/** `path` (with or without a prefix already) under `locale`'s prefix; a language's home is its folder, `/es/`. */
export function localizePath(path: string, locale: Locale | null): string {
  const bare = splitLocale(path).path;
  if (locale === null) return bare;
  return bare === '/' ? `/${locale}/` : `/${locale}${bare}`;
}
