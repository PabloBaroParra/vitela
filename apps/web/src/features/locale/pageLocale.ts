// The page's language: the URL's prefix when it has one (/es/…, /en/…),
// else the browser's preferences (Spanish for any `es-*`, else English).

import { detectLocale, type Locale } from '@vitela/viewer';
import { localeOfPath } from './localePath';

export function pageLocale(pathname: string, languages?: readonly string[]): Locale {
  return localeOfPath(pathname) ?? detectLocale(languages);
}
