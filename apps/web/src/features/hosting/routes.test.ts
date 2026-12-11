import { describe, expect, it } from 'vitest';
import redirects from '../../../public/_redirects?raw';
import { parseRedirects, routeFor } from './routes';

const files = new Set(['/index.html', '/404.html', '/sw.js', '/assets/index-abc.js', '/edit.html', '/es/index.html', '/es/edit.html']);
const isFile = (path: string) => files.has(path);

describe('parseRedirects', () => {
  it('reads public/_redirects as no rules: every page is a static file', () => {
    expect(parseRedirects(redirects)).toEqual([]);
  });

  it('defaults a rule without a status to a 302, as Cloudflare does', () => {
    expect(parseRedirects('# a comment\n\n/old /new\n')).toEqual([{ from: '/old', to: '/new', status: 302 }]);
  });
});

describe('routeFor (the deployed site, as Cloudflare Pages answers)', () => {
  const rules = parseRedirects(redirects);

  it('serves each page at its clean URL: a folder is its index.html, a name its .html', () => {
    expect(routeFor(rules, '/', isFile)).toEqual({ kind: 'file', path: '/index.html' });
    expect(routeFor(rules, '/edit', isFile)).toEqual({ kind: 'file', path: '/edit.html' });
    expect(routeFor(rules, '/es/', isFile)).toEqual({ kind: 'file', path: '/es/index.html' });
    expect(routeFor(rules, '/es/edit', isFile)).toEqual({ kind: 'file', path: '/es/edit.html' });
  });

  it('redirects every other spelling of a page to its clean URL, as Pages does', () => {
    expect(routeFor(rules, '/es', isFile)).toEqual({ kind: 'redirect', to: '/es/', status: 307 });
    expect(routeFor(rules, '/es/edit/', isFile)).toEqual({ kind: 'redirect', to: '/es/edit', status: 307 });
    expect(routeFor(rules, '/edit.html', isFile)).toEqual({ kind: 'redirect', to: '/edit', status: 307 });
    expect(routeFor(rules, '/es/index.html', isFile)).toEqual({ kind: 'redirect', to: '/es/', status: 307 });
    expect(routeFor(rules, '/index.html', isFile)).toEqual({ kind: 'redirect', to: '/', status: 307 });
  });

  it('never redirects to a protocol-relative URL: leading slashes collapse to one', () => {
    expect(routeFor(rules, '//edit/', isFile)).toEqual({ kind: 'redirect', to: '/edit', status: 307 });
    expect(routeFor(rules, '//es', isFile)).toEqual({ kind: 'redirect', to: '/es/', status: 307 });
  });

  it('applies a 200 rewrite to the file at its target', () => {
    expect(routeFor(parseRedirects('/old /edit 200'), '/old', isFile)).toEqual({ kind: 'file', path: '/edit.html' });
  });

  it('serves a file that exists as itself', () => {
    expect(routeFor(rules, '/sw.js', isFile)).toEqual({ kind: 'file', path: '/sw.js' });
    expect(routeFor(rules, '/assets/index-abc.js', isFile)).toEqual({ kind: 'file', path: '/assets/index-abc.js' });
  });

  it('answers any other path with 404.html, never the shell', () => {
    expect(routeFor(rules, '/no-such-page', isFile)).toEqual({ kind: 'notFound', path: '/404.html' });
    // A stale hashed asset must not get HTML under the immutable cache rule.
    expect(routeFor(rules, '/assets/index-old.js', isFile)).toEqual({ kind: 'notFound', path: '/404.html' });
    expect(routeFor(rules, '/assets/', isFile)).toEqual({ kind: 'notFound', path: '/404.html' });
    expect(routeFor(rules, '/fr/edit', isFile)).toEqual({ kind: 'notFound', path: '/404.html' });
  });

  it('redirects where a rule says to', () => {
    expect(routeFor(parseRedirects('/old /new 301'), '/old', isFile)).toEqual({ kind: 'redirect', to: '/new', status: 301 });
  });
});
