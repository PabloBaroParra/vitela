// One static page from the built index.html (so its hashed script and
// stylesheet stay right): the page's language, title and description in
// place of the template's, its canonical URL, language versions, link
// preview tags and structured data added to the head, and its text (if
// any: unprefixed pages have none) inside #root. The structured data is a JSON data block (`application/ld+json`),
// which browsers never execute, so the page CSP's `script-src 'self'` has
// nothing to refuse.

import { escapeHtml, OG_IMAGE, SITE_ORIGIN, type SeoPage } from './pages';

/** Replaces the one match of `pattern` in `html`, or throws naming `what`. */
function replaceOnce(html: string, pattern: RegExp, replacement: string, what: string): string {
  const matches = html.match(new RegExp(pattern.source, `${pattern.flags.replace('g', '')}g`));
  if (matches?.length !== 1) throw new Error(`seo: the page template needs exactly one ${what}`);
  return html.replace(pattern, () => replacement);
}

/** JSON for a `<script>` data block: `<` escaped, so no `</script>` can end it early. */
function jsonForScript(value: unknown): string {
  return JSON.stringify(value).replace(/</g, '\\u003c');
}

function headTags(page: SeoPage): string[] {
  const attr = escapeHtml;
  const meta = (key: 'name' | 'property', name: string, content: string) => `<meta ${key}="${name}" content="${attr(content)}" />`;
  const image = `${SITE_ORIGIN}${OG_IMAGE.path}`;
  return [
    `<link rel="canonical" href="${attr(page.url)}" />`,
    ...page.alternates.map((link) => `<link rel="alternate" hreflang="${attr(link.hreflang)}" href="${attr(link.href)}" />`),
    meta('property', 'og:type', 'website'),
    meta('property', 'og:site_name', 'Vitela'),
    meta('property', 'og:title', page.title),
    meta('property', 'og:description', page.description),
    meta('property', 'og:url', page.url),
    meta('property', 'og:locale', page.ogLocale),
    meta('property', 'og:image', image),
    meta('property', 'og:image:width', String(OG_IMAGE.width)),
    meta('property', 'og:image:height', String(OG_IMAGE.height)),
    meta('property', 'og:image:alt', 'Vitela'),
    meta('name', 'twitter:card', 'summary'),
    meta('name', 'twitter:title', page.title),
    meta('name', 'twitter:description', page.description),
    `<script type="application/ld+json">${jsonForScript({ '@context': 'https://schema.org', '@graph': page.jsonLd })}</script>`,
  ];
}

export function renderPage(template: string, page: SeoPage): string {
  let html = template;
  html = replaceOnce(html, /<html lang="[^"]*"/, `<html lang="${escapeHtml(page.lang)}"`, '<html lang>');
  html = replaceOnce(html, /<title>[^<]*<\/title>/, `<title>${escapeHtml(page.title)}</title>`, '<title>');
  html = replaceOnce(
    html,
    /<meta name="description" content="[^"]*"\s*\/?>/,
    `<meta name="description" content="${escapeHtml(page.description)}" />`,
    'meta description',
  );
  html = replaceOnce(html, /\s*<\/head>/, `\n    ${headTags(page).join('\n    ')}\n  </head>`, '</head>');
  html = replaceOnce(html, /<div id="root"><\/div>/, `<div id="root">${page.content}</div>`, 'empty #root');
  return html;
}
