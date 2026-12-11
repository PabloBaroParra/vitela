// dist/sitemap.xml: every language's page of every route (the unprefixed
// pages are their x-default alternates, linked from each entry), with its
// language versions as xhtml:link alternates. Built from seoPages(), so from
// the tool registry: a new tool is in the next build's sitemap.

import { localeOfPath } from '../locale/localePath';
import { escapeHtml, type SeoPage } from './pages';

export function sitemapXml(pages: readonly SeoPage[]): string {
  const entries = pages
    .filter((page) => localeOfPath(page.path) !== null)
    .map((page) => {
      const links = page.alternates.map(
        (link) => `    <xhtml:link rel="alternate" hreflang="${escapeHtml(link.hreflang)}" href="${escapeHtml(link.href)}"/>`,
      );
      return ['  <url>', `    <loc>${escapeHtml(page.url)}</loc>`, ...links, '  </url>'].join('\n');
    });
  return [
    '<?xml version="1.0" encoding="UTF-8"?>',
    '<urlset xmlns="http://www.sitemaps.org/schemas/sitemap/0.9" xmlns:xhtml="http://www.w3.org/1999/xhtml">',
    ...entries,
    '</urlset>',
    '',
  ].join('\n');
}
