// Every route is a static page the build writes (src/features/seo/pages.ts),
// which Cloudflare Pages serves at its clean URL. A rule in public/_redirects
// for one of them would shadow it ("redirects are always followed, regardless
// of whether or not an asset matches"), and a catch-all would hand unknown
// paths the shell instead of 404.html.

import { describe, expect, it } from 'vitest';
import redirects from '../../../public/_redirects?raw';
import { seoPages } from '../seo/pages';
import { TOOLS } from './tools';

const rules = redirects
  .split(/\r?\n/)
  .map((line) => line.trim())
  .filter((line) => line !== '' && !line.startsWith('#'))
  .map((line) => line.split(/\s+/));

describe('public/_redirects', () => {
  it('rewrites no page route, so each is served by its own static page', () => {
    const routes = new Set(['/', ...seoPages().map((page) => page.path)]);
    for (const tool of TOOLS) expect(routes.has(tool.path), tool.path).toBe(true);
    expect(rules.filter((rule) => routes.has(rule[0]!))).toEqual([]);
  });

  it('has no catch-all, so 404.html still answers unknown paths', () => {
    expect(rules.some((rule) => rule[0]?.includes('*') || rule[0]?.includes(':'))).toBe(false);
  });
});
