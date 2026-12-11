import { describe, expect, it } from 'vitest';
import source from '../../../index.html?raw';
import { en as seoEn } from '../../i18n/messages/seo';
import { renderPage } from './html';
import { seoPages } from './pages';

const TEMPLATE = `<!doctype html>
<html lang="en" class="vitela">
  <head>
    <meta charset="utf-8" />
    <title>Vitela</title>
    <meta name="description" content="Fallback" />
    <script type="module" crossorigin src="/assets/index-abc.js"></script>
    <link rel="stylesheet" crossorigin href="/assets/index-abc.css">
  </head>
  <body>
    <div id="root"></div>
  </body>
</html>
`;

const page = seoPages().find((candidate) => candidate.path === '/es/edit')!;
const html = renderPage(TEMPLATE, page);

describe('renderPage', () => {
  it("sets the page's language, title and description in place of the template's", () => {
    expect(html).toContain('<html lang="es" class="vitela">');
    expect(html).toContain(`<title>${page.title}</title>`);
    expect(html).toContain(`<meta name="description" content="${page.description}" />`);
    expect(html).not.toContain('Fallback');
    expect(html.match(/<title>/g)).toHaveLength(1);
  });

  it("keeps the build's hashed script and stylesheet", () => {
    expect(html).toContain('<script type="module" crossorigin src="/assets/index-abc.js"></script>');
    expect(html).toContain('href="/assets/index-abc.css"');
  });

  it('links the canonical URL and every language version', () => {
    expect(html).toContain('<link rel="canonical" href="https://vitelapdf.es/es/edit" />');
    expect(html).toContain('<link rel="alternate" hreflang="en" href="https://vitelapdf.es/en/edit" />');
    expect(html).toContain('<link rel="alternate" hreflang="x-default" href="https://vitelapdf.es/edit" />');
  });

  it('describes the page for link previews with the app icon', () => {
    expect(html).toContain('<meta property="og:url" content="https://vitelapdf.es/es/edit" />');
    expect(html).toContain('<meta property="og:locale" content="es_ES" />');
    expect(html).toContain('<meta property="og:image" content="https://vitelapdf.es/icons/vitela-512.png" />');
    expect(html).toContain('<meta name="twitter:card" content="summary" />');
  });

  it('embeds the structured data as a JSON data block, never as executable script', () => {
    const blocks = [...html.matchAll(/<script type="application\/ld\+json">([^<]*)<\/script>/g)];
    expect(blocks).toHaveLength(1);
    expect(JSON.parse(blocks[0]![1]!)).toMatchObject({ '@context': 'https://schema.org' });
    // The only other script is the build's own, by src: no inline code for the CSP to refuse.
    const inline = [...html.matchAll(/<script(?![^>]*\bsrc=)([^>]*)>/g)].map((match) => match[1]);
    expect(inline).toEqual([' type="application/ld+json"']);
  });

  it("puts the page's text inside #root, for React to replace on mount", () => {
    expect(html).toContain(`<div id="root">${page.content}</div>`);
  });

  it('leaves the unprefixed home empty inside #root: the shell the service worker serves for every route', () => {
    const home = seoPages().find((candidate) => candidate.path === '/')!;
    expect(renderPage(source, home)).toContain('<div id="root"></div>');
  });

  it('escapes what it writes into the markup', () => {
    const tricky = { ...page, title: 'A <b> & "c"', description: '<script>', jsonLd: [{ '@type': 'X', name: '</script><script>' }] };
    const out = renderPage(TEMPLATE, tricky);
    expect(out).toContain('<title>A &lt;b&gt; &amp; &quot;c&quot;</title>');
    expect(out).toContain('content="&lt;script&gt;"');
    expect(out).not.toContain('</script><script>');
  });

  it("fills the app's own index.html, whose fallback head is the English home's", () => {
    for (const each of seoPages()) expect(() => renderPage(source, each), each.path).not.toThrow();
    expect(source).toContain(`<title>${seoEn['seo.homeTitle']}</title>`);
    expect(source).toContain(`<meta name="description" content="${seoEn['seo.homeDescription']}" />`);
  });

  it('refuses a template it cannot fill, rather than ship a page without its head', () => {
    expect(() => renderPage(TEMPLATE.replace('<div id="root"></div>', ''), page)).toThrow(/root/);
    expect(() => renderPage(TEMPLATE.replace(/<meta name="description"[^>]*>/, ''), page)).toThrow(/description/);
  });
});
