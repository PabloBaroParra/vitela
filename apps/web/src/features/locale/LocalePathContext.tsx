// The page's fixed language, for its links: on /es/… every in-app link
// keeps the /es prefix. Null (the default) on an unprefixed page, whose links
// stay unprefixed.

import { createContext, useCallback, useContext } from 'react';
import type { Locale } from '@vitela/viewer';
import { localizePath } from './localePath';

export const PathLocaleContext = createContext<Locale | null>(null);

/** The href of an app path (`/`, `/edit`) on this page: under its language prefix, if it has one. */
export function useLocalHref(): (path: string) => string {
  const locale = useContext(PathLocaleContext);
  return useCallback((path: string) => localizePath(path, locale), [locale]);
}
