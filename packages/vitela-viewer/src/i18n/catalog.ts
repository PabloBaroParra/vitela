// The editor's messages: one file per feature under ./messages, each with
// its English source and its Spanish translation side by side. Keys carry
// the feature's prefix (`save.saving`), so the files merge flat.
//
// A new feature file is one import and one entry in SOURCES.

import type { Catalog, Catalogs, Translate, Translation } from './translate';
import * as annotations from './messages/annotations';
import * as certificate from './messages/certificate';
import * as comments from './messages/comments';
import * as common from './messages/common';
import * as compress from './messages/compress';
import * as content from './messages/content';
import * as document from './messages/document';
import * as exportImages from './messages/exportImages';
import * as extract from './messages/extract';
import * as flatten from './messages/flatten';
import * as forms from './messages/forms';
import * as organize from './messages/organize';
import * as pageMenu from './messages/pageMenu';
import * as print from './messages/print';
import * as properties from './messages/properties';
import * as protect from './messages/protect';
import * as save from './messages/save';
import * as search from './messages/search';
import * as signatures from './messages/signatures';
import * as text from './messages/text';
import * as ui from './messages/ui';
import * as viewer from './messages/viewer';
import * as watermark from './messages/watermark';

const SOURCES = [
  annotations,
  certificate,
  comments,
  common,
  compress,
  content,
  document,
  exportImages,
  extract,
  flatten,
  forms,
  organize,
  pageMenu,
  print,
  properties,
  protect,
  save,
  search,
  signatures,
  text,
  ui,
  viewer,
  watermark,
] as const;

type Sources = (typeof SOURCES)[number];
type UnionToIntersection<U> = (U extends unknown ? (x: U) => void : never) extends (x: infer I) => void ? I : never;

/** Every English message of the editor, keyed `feature.what`. */
export type ViewerMessages = UnionToIntersection<Sources['en']>;

export const viewerCatalogs: Catalogs<ViewerMessages> = {
  en: Object.assign({}, ...SOURCES.map((source) => source.en)) as ViewerMessages,
  es: Object.assign({}, ...SOURCES.map((source) => source.es)) as Translation<ViewerMessages>,
};

/** The editor's translator, for helpers outside React that build user-visible text. */
export type ViewerT = Translate<ViewerMessages>;

/** Every feature file, for the completeness test. */
export const viewerSources: readonly { readonly en: Catalog; readonly es: Catalog }[] = SOURCES;
