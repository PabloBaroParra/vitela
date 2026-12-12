import { describe, expect, it } from 'vitest';
import { resolveRoute } from './route';
import { TOOLS } from './tools';

describe('resolveRoute', () => {
  it('resolves the root to the home page', () => {
    expect(resolveRoute('/')).toEqual({ kind: 'home' });
    expect(resolveRoute('')).toEqual({ kind: 'home' });
    expect(resolveRoute('/index.html')).toEqual({ kind: 'home' });
  });

  it('resolves every tool path to its tool', () => {
    for (const tool of TOOLS) {
      expect(resolveRoute(tool.path)).toEqual({ kind: 'tool', tool });
    }
  });

  it('resolves /unlock to Unlock PDF, which lands in the Protect mode next to Protect', () => {
    const route = resolveRoute('/unlock');
    expect(route).toMatchObject({ kind: 'tool', tool: { id: 'unlock', category: 'security', mode: 'protect', web: true } });
  });

  it('resolves /images-to-pdf to Images to PDF, a Convert tool whose PDF opens in Organize', () => {
    const route = resolveRoute('/images-to-pdf');
    expect(route).toMatchObject({
      kind: 'tool',
      tool: { id: 'images-to-pdf', category: 'convert', mode: 'organize', icon: 'image', web: true },
    });
  });

  it('tolerates a trailing slash', () => {
    const route = resolveRoute('/edit/');
    expect(route.kind === 'tool' && route.tool.id).toBe('edit');
    expect(resolveRoute('/view//')).toMatchObject({ kind: 'tool', tool: { id: 'view' } });
  });

  it('resolves a page under a language prefix as the same page', () => {
    expect(resolveRoute('/es/')).toEqual({ kind: 'home' });
    expect(resolveRoute('/en')).toEqual({ kind: 'home' });
    for (const tool of TOOLS) {
      expect(resolveRoute(`/es${tool.path}`)).toEqual({ kind: 'tool', tool });
      expect(resolveRoute(`/en${tool.path}/`)).toEqual({ kind: 'tool', tool });
    }
  });

  it('knows only the prefixes of the languages Vitela speaks, and only one', () => {
    expect(resolveRoute('/fr/edit')).toEqual({ kind: 'not-found' });
    expect(resolveRoute('/es/es/edit')).toEqual({ kind: 'not-found' });
  });

  it('reports anything else as not found', () => {
    expect(resolveRoute('/nope')).toEqual({ kind: 'not-found' });
    expect(resolveRoute('/edit/more')).toEqual({ kind: 'not-found' });
    expect(resolveRoute('/EDIT')).toEqual({ kind: 'not-found' });
  });

  it('gives every tool a unique, rooted path', () => {
    const paths = TOOLS.map((tool) => tool.path);
    expect(new Set(paths).size).toBe(paths.length);
    for (const path of paths) expect(path).toMatch(/^\/[a-z0-9-]+$/);
  });
});
