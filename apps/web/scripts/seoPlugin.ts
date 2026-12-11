// Vite plugin (production builds only): a static page for every route, so
// crawlers and anyone without JavaScript get each route's own title,
// description, canonical URL, language versions, link preview, structured
// data and, on the prefixed pages, text (src/features/seo). Each page is
// the built index.html (its hashed script and stylesheet included) with that
// page's head and text:
// the unprefixed home replaces index.html itself, every other page is a new
// file where Cloudflare Pages serves it at its clean URL (es/edit.html is
// `/es/edit`). Also writes dist/sitemap.xml. Runs after the other plugins'
// generateBundle (`order: 'post'`), so the PWA's head tags and icons are in.

import type { Plugin } from 'vite';
import { renderPage } from '../src/features/seo/html.ts';
import { OG_IMAGE, seoPages } from '../src/features/seo/pages.ts';
import { sitemapXml } from '../src/features/seo/sitemap.ts';

export function seo(): Plugin {
  return {
    name: 'vitela-seo',
    apply: 'build',
    generateBundle: {
      order: 'post',
      handler(_options, bundle) {
        const shell = bundle['index.html'];
        if (shell?.type !== 'asset' || typeof shell.source !== 'string') throw new Error('vitela-seo: the build has no index.html');
        if (!bundle[OG_IMAGE.path.slice(1)]) throw new Error(`vitela-seo: the link-preview image ${OG_IMAGE.path} is not in the build`);
        const template = shell.source;
        const pages = seoPages();
        for (const page of pages) {
          const html = renderPage(template, page);
          if (page.file === 'index.html') shell.source = html;
          else this.emitFile({ type: 'asset', fileName: page.file, source: html });
        }
        this.emitFile({ type: 'asset', fileName: 'sitemap.xml', source: sitemapXml(pages) });
      },
    },
  };
}
