// The static pages the build writes (scripts/seoPlugin.ts), so a crawler,
// or anyone without JavaScript, gets a real page at every route: the home
// page and one per tool the web build runs, each unprefixed (the language
// follows the browser; English for crawlers, x-default) and under each
// language prefix (/es/…, /en/…). Every page has its own title, description,
// canonical URL, language versions and structured data. A prefixed page also
// has, inside #root, the words the app itself shows on that route, the
// tool's intro and questions included (React
// replaces them on mount); an unprefixed one keeps #root empty, since the
// app may speak another language there (and the service worker serves the
// unprefixed home for every route), so no English text flashes first.
//
// Files are named the way Cloudflare Pages serves them at the clean URL
// with a 200 and no redirect: `/es/edit` is es/edit.html, `/es/` is
// es/index.html (Pages answers `/es/index.html` and `/es/edit.html` with a
// redirect to those, and `/es` with one to `/es/`).
//
// Pure and free of runtime imports from the packages, so Vite's config can
// load it in Node; the registry (TOOLS) is the only list of routes.

import type { Locale } from '@vitela/viewer';
import * as homeMessages from '../../i18n/messages/home';
import * as seoMessages from '../../i18n/messages/seo';
import * as toolContentMessages from '../../i18n/messages/toolContent';
import * as toolsMessages from '../../i18n/messages/tools';
import { localizePath, PATH_LOCALES } from '../locale/localePath';
import { toolContentOf } from '../tools/toolContent';
import { TOOLS, type Tool, type ToolId } from '../tools/tools';

/** Where the site is served; every canonical and alternate URL is under it. */
export const SITE_ORIGIN = 'https://vitelapdf.es';

/** The picture link previews show: the app icon the PWA build copies (scripts/pwaPlugin.ts). */
export const OG_IMAGE = { path: '/icons/vitela-512.png', width: 512, height: 512 } as const;

/** The language an unprefixed page is written in: what a crawler renders the app in. */
const DEFAULT_LOCALE: Locale = 'en';

/** Open Graph's language_TERRITORY tags. */
const OG_LOCALES: Record<Locale, string> = { en: 'en_US', es: 'es_ES' };

type SeoKey = keyof typeof seoMessages.en;

/** Each tool's title and description keys (seo.ts); a new tool fails to compile until it has them. */
const TOOL_SEO: Record<ToolId, { readonly title: SeoKey; readonly description: SeoKey }> = {
  view: { title: 'seo.viewTitle', description: 'seo.viewDescription' },
  merge: { title: 'seo.mergeTitle', description: 'seo.mergeDescription' },
  split: { title: 'seo.splitTitle', description: 'seo.splitDescription' },
  organize: { title: 'seo.organizeTitle', description: 'seo.organizeDescription' },
  rotate: { title: 'seo.rotateTitle', description: 'seo.rotateDescription' },
  compress: { title: 'seo.compressTitle', description: 'seo.compressDescription' },
  edit: { title: 'seo.editTitle', description: 'seo.editDescription' },
  annotate: { title: 'seo.annotateTitle', description: 'seo.annotateDescription' },
  forms: { title: 'seo.formsTitle', description: 'seo.formsDescription' },
  watermark: { title: 'seo.watermarkTitle', description: 'seo.watermarkDescription' },
  sign: { title: 'seo.signTitle', description: 'seo.signDescription' },
  protect: { title: 'seo.protectTitle', description: 'seo.protectDescription' },
  unlock: { title: 'seo.unlockTitle', description: 'seo.unlockDescription' },
  'pdf-to-image': { title: 'seo.pdfToImageTitle', description: 'seo.pdfToImageDescription' },
  'images-to-pdf': { title: 'seo.imagesToPdfTitle', description: 'seo.imagesToPdfDescription' },
};

const HOME_SEO = { title: 'seo.homeTitle', description: 'seo.homeDescription' } as const;

/** The SEO message keys of the home page (`null`) or a tool's: the static page's and the app's tab title alike. */
export function seoKeysOf(tool: Pick<Tool, 'id'> | null): { readonly title: SeoKey; readonly description: SeoKey } {
  return tool ? TOOL_SEO[tool.id] : HOME_SEO;
}

const MESSAGES = {
  en: { ...homeMessages.en, ...toolsMessages.en, ...seoMessages.en, ...toolContentMessages.en },
  es: { ...homeMessages.es, ...toolsMessages.es, ...seoMessages.es, ...toolContentMessages.es },
} as const;

type MessageKey = keyof (typeof MESSAGES)['en'];

/** One message, which must be plain text (no plural forms, no parameters). */
function text(locale: Locale, key: MessageKey): string {
  const message: unknown = MESSAGES[locale][key];
  if (typeof message !== 'string' || message.includes('{')) throw new Error(`seo: ${key} is not plain text`);
  return message;
}

export interface Alternate {
  readonly hreflang: string;
  readonly href: string;
}

/** A schema.org node, as JSON-LD. */
export type JsonLd = { readonly '@type': string } & Readonly<Record<string, unknown>>;

export interface SeoPage {
  /** Where in dist/ the page is written. */
  readonly file: string;
  /** The URL path it is served at. */
  readonly path: string;
  /** Its canonical URL: itself, absolute. */
  readonly url: string;
  /** `<html lang>`. */
  readonly lang: Locale;
  readonly ogLocale: string;
  readonly title: string;
  readonly description: string;
  /** The page's language versions: every language, then the unprefixed page as x-default. */
  readonly alternates: readonly Alternate[];
  /** Inner HTML of #root: a prefixed page's own words, as the app shows them; empty on an unprefixed page. */
  readonly content: string;
  readonly jsonLd: readonly JsonLd[];
}

export function escapeHtml(value: string): string {
  return value.replace(/&/g, '&amp;').replace(/</g, '&lt;').replace(/>/g, '&gt;').replace(/"/g, '&quot;');
}

/** The dist/ file Cloudflare Pages serves `path` from, with no redirect. */
function fileOf(path: string): string {
  return path.endsWith('/') ? `${path.slice(1)}index.html` : `${path.slice(1)}.html`;
}

function homeContent(locale: Locale, tools: readonly Tool[]): string {
  const items = tools
    .map(
      (tool) =>
        `<li><a href="${localizePath(tool.path, locale)}">${escapeHtml(text(locale, tool.name))}</a> ${escapeHtml(text(locale, tool.description))}</li>`,
    )
    .join('');
  return (
    `<h1>${escapeHtml(text(locale, 'home.title'))}</h1>` +
    `<p>${escapeHtml(text(locale, 'home.lead'))}</p>` +
    `<h2>${escapeHtml(text(locale, 'home.toolsTitle'))}</h2>` +
    `<ul>${items}</ul>` +
    `<p>${escapeHtml(text(locale, 'home.privacy'))}</p>`
  );
}

/** How the tool works and its questions: what ToolAbout shows below the open action. */
function aboutContent(locale: Locale, tool: Tool): string {
  const { intro, faqs } = toolContentOf(tool);
  const questions = faqs
    .map((faq) => `<h3>${escapeHtml(text(locale, faq.question))}</h3><p>${escapeHtml(text(locale, faq.answer))}</p>`)
    .join('');
  return (
    `<section><h2>${escapeHtml(text(locale, 'toolContent.howTitle'))}</h2><p>${escapeHtml(text(locale, intro))}</p></section>` +
    `<section><h2>${escapeHtml(text(locale, 'toolContent.faqTitle'))}</h2>${questions}</section>`
  );
}

function toolContent(locale: Locale, tool: Tool): string {
  return (
    `<h1>${escapeHtml(text(locale, tool.name))}</h1>` +
    `<p>${escapeHtml(text(locale, tool.description))}</p>` +
    aboutContent(locale, tool) +
    `<p><a href="${localizePath('/', locale)}">${escapeHtml(text(locale, 'tools.seeAll'))}</a></p>` +
    `<p>${escapeHtml(text(locale, 'home.privacy'))}</p>`
  );
}

function webApplication(locale: Locale, url: string, description: string, tool: Tool | null): JsonLd {
  return {
    '@type': 'WebApplication',
    name: 'Vitela',
    url,
    description,
    ...(tool ? { featureList: text(locale, tool.name) } : {}),
    applicationCategory: 'UtilitiesApplication',
    operatingSystem: 'Any',
    browserRequirements: 'Requires JavaScript and WebAssembly',
    inLanguage: locale,
    isAccessibleForFree: true,
    offers: { '@type': 'Offer', price: '0', priceCurrency: 'EUR' },
  };
}

/** Every static page: home and each tool the web build runs, unprefixed and under each language. */
export function seoPages(registry: readonly Tool[] = TOOLS): SeoPage[] {
  const tools = registry.filter((tool) => tool.web);
  const routes: readonly (Tool | null)[] = [null, ...tools];
  const prefixes: readonly (Locale | null)[] = [null, ...PATH_LOCALES];
  return routes.flatMap((tool) => {
    const appPath = tool ? tool.path : '/';
    const alternates: Alternate[] = [
      ...[...PATH_LOCALES].sort().map((locale) => ({ hreflang: locale, href: `${SITE_ORIGIN}${localizePath(appPath, locale)}` })),
      { hreflang: 'x-default', href: `${SITE_ORIGIN}${appPath}` },
    ];
    return prefixes.map((prefix): SeoPage => {
      const locale = prefix ?? DEFAULT_LOCALE;
      const path = localizePath(appPath, prefix);
      const url = `${SITE_ORIGIN}${path}`;
      const keys = seoKeysOf(tool);
      const description = text(locale, keys.description);
      const app = webApplication(locale, url, description, tool);
      return {
        file: fileOf(path),
        path,
        url,
        lang: locale,
        ogLocale: OG_LOCALES[locale],
        title: text(locale, keys.title),
        description,
        alternates,
        content: prefix === null ? '' : tool ? toolContent(prefix, tool) : homeContent(prefix, tools),
        jsonLd: tool ? [app] : [{ '@type': 'WebSite', name: 'Vitela', url, inLanguage: locale }, app],
      };
    });
  });
}
