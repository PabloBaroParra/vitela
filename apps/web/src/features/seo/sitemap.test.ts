import { describe, expect, it } from 'vitest';
import robots from '../../../public/robots.txt?raw';
import { TOOLS } from '../tools/tools';
import { seoPages } from './pages';
import { sitemapXml } from './sitemap';

const xml = sitemapXml(seoPages());
const locs = [...xml.matchAll(/<loc>([^<]+)<\/loc>/g)].map((match) => match[1]);

describe('sitemapXml', () => {
  it('lists every language home and tool page, from the registry', () => {
    const expected = ['/en/', '/es/', ...TOOLS.flatMap((tool) => [`/en${tool.path}`, `/es${tool.path}`])].map(
      (path) => `https://vitelapdf.es${path}`,
    );
    expect([...locs].sort()).toEqual(expected.sort());
  });

  it('gives each URL its language versions, the unprefixed page as x-default', () => {
    const entry = xml.slice(xml.indexOf('<loc>https://vitelapdf.es/es/edit</loc>'));
    const first = entry.slice(0, entry.indexOf('</url>'));
    expect(first).toContain('<xhtml:link rel="alternate" hreflang="en" href="https://vitelapdf.es/en/edit"/>');
    expect(first).toContain('<xhtml:link rel="alternate" hreflang="es" href="https://vitelapdf.es/es/edit"/>');
    expect(first).toContain('<xhtml:link rel="alternate" hreflang="x-default" href="https://vitelapdf.es/edit"/>');
  });

  it('is a sitemaps.org urlset with the xhtml namespace', () => {
    expect(xml.startsWith('<?xml version="1.0" encoding="UTF-8"?>\n')).toBe(true);
    expect(xml).toContain('<urlset xmlns="http://www.sitemaps.org/schemas/sitemap/0.9" xmlns:xhtml="http://www.w3.org/1999/xhtml">');
  });
});

describe('public/robots.txt', () => {
  it('allows every crawler everywhere and points at the sitemap', () => {
    const lines = robots.split(/\r?\n/).map((line) => line.trim()).filter((line) => line !== '' && !line.startsWith('#'));
    expect(lines).toEqual(['User-agent: *', 'Allow: /', 'Sitemap: https://vitelapdf.es/sitemap.xml']);
  });
});
