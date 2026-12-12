// The app's own messages (its landing and tool pages, header, footer,
// update banner, Back's discard question, the document tabs, crash
// recovery, the static pages' SEO titles and descriptions, what each tool's
// page says about it, the Images to PDF page); the editor's
// live in @vitela/viewer. One file per part under ./messages, English
// source and Spanish translation side by side, keys prefixed with the part
// (`tools.mergeName`).
//
// A new file is one import and one entry in SOURCES.

import { useTranslator, type Catalog, type Catalogs, type Translate, type Translation } from '@vitela/viewer';
import * as history from './messages/history';
import * as home from './messages/home';
import * as imagesToPdf from './messages/imagesToPdf';
import * as pwa from './messages/pwa';
import * as recent from './messages/recent';
import * as recovery from './messages/recovery';
import * as seo from './messages/seo';
import * as shell from './messages/shell';
import * as tabs from './messages/tabs';
import * as toolContent from './messages/toolContent';
import * as tools from './messages/tools';

const SOURCES = [history, home, imagesToPdf, pwa, recent, recovery, seo, shell, tabs, toolContent, tools] as const;

type Sources = (typeof SOURCES)[number];
type UnionToIntersection<U> = (U extends unknown ? (x: U) => void : never) extends (x: infer I) => void ? I : never;

/** Every English message of the app, keyed `part.what`. */
export type AppMessages = UnionToIntersection<Sources['en']>;

export const appCatalogs: Catalogs<AppMessages> = {
  en: Object.assign({}, ...SOURCES.map((source) => source.en)) as AppMessages,
  es: Object.assign({}, ...SOURCES.map((source) => source.es)) as Translation<AppMessages>,
};

export type AppT = Translate<AppMessages>;

/** Every part's catalog, for the completeness test. */
export const appSources: readonly { readonly en: Catalog; readonly es: Catalog }[] = SOURCES;

/** The app's messages in the page's language (the `LocaleProvider` App renders). */
export function useAppT(): AppT {
  return useTranslator(appCatalogs);
}
