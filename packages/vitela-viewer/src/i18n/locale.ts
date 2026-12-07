// Which language the editor speaks. Pure apart from the default read of
// `navigator.languages`.

/** The languages Vitela's interface is written in. */
export type Locale = 'en' | 'es';

export const LOCALES: readonly Locale[] = ['en', 'es'];

/** Vitela's language for one BCP 47 tag: Spanish for `es` and every `es-*`, else English. */
export function resolveLocale(tag: string): Locale {
  return matchLocale(tag) ?? 'en';
}

/**
 * The first of the user's preferred languages Vitela has, else English.
 * Defaults to the browser's preferences (none outside a browser).
 */
export function detectLocale(languages: readonly string[] = browserLanguages()): Locale {
  for (const tag of languages) {
    const locale = matchLocale(tag);
    if (locale) return locale;
  }
  return 'en';
}

function matchLocale(tag: string): Locale | null {
  const primary = tag.toLowerCase().split('-')[0];
  return LOCALES.find((locale) => locale === primary) ?? null;
}

function browserLanguages(): readonly string[] {
  if (typeof navigator === 'undefined') return [];
  return navigator.languages?.length ? navigator.languages : navigator.language ? [navigator.language] : [];
}
