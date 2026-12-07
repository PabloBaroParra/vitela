// The editor's language for everything under it. Without a provider the
// editor speaks English (what its own tests and older hosts expect).

import { createContext, useContext, useMemo, type ReactNode } from 'react';
import type { Locale } from './locale';
import { createTranslator, type Catalog, type Catalogs, type Translate } from './translate';
import { viewerCatalogs, type ViewerMessages } from './catalog';

const LocaleContext = createContext<Locale>('en');

export function LocaleProvider({ locale, children }: { readonly locale: Locale; readonly children: ReactNode }) {
  return <LocaleContext.Provider value={locale}>{children}</LocaleContext.Provider>;
}

export function useLocale(): Locale {
  return useContext(LocaleContext);
}

/** A translator for `catalogs` in the surrounding locale; for a host's own messages. */
export function useTranslator<Source extends Catalog>(catalogs: Catalogs<Source>): Translate<Source> {
  const locale = useLocale();
  return useMemo(() => createTranslator(catalogs, locale), [catalogs, locale]);
}

/** The editor's own messages in the surrounding locale. */
export function useT(): Translate<ViewerMessages> {
  return useTranslator(viewerCatalogs);
}
