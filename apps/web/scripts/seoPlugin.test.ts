// @vitest-environment node
// The build writes a static page for every route and the sitemap, from the
// index.html Vite built (so the hashed assets stay right).

import { describe, expect, it } from 'vitest';
import config from '../vite.config.ts';
import { seoPages } from '../src/features/seo/pages.ts';
import { seo } from './seoPlugin.ts';

const BUILT = `<!doctype html>
<html lang="en" class="vitela">
  <head>
    <title>Vitela</title>
    <meta name="description" content="Fallback" />
    <script type="module" crossorigin src="/assets/index-abc.js"></script>
  </head>
  <body>
    <div id="root"></div>
  </body>
</html>
`;

type Asset = { type: 'asset'; fileName: string; source: string | Uint8Array };

function build(bundle: Record<string, Asset>) {
  const emitted: Record<string, string> = {};
  const plugin = seo();
  const hook = plugin.generateBundle as { handler: (this: unknown, options: unknown, bundle: unknown) => void };
  hook.handler.call(
    { emitFile: ({ fileName, source }: { fileName: string; source: string }) => void (emitted[fileName] = source) },
    {},
    bundle,
  );
  return emitted;
}

const icon: Asset = { type: 'asset', fileName: 'icons/vitela-512.png', source: new Uint8Array() };

describe('seo (Vite plugin)', () => {
  it("is one of the app's Vite plugins, for builds only, after the others have emitted", () => {
    const plugins = (config.plugins ?? []).flat().filter((plugin) => plugin && typeof plugin === 'object' && 'name' in plugin);
    const plugin = plugins.find((candidate) => (candidate as { name: string }).name === 'vitela-seo') as ReturnType<typeof seo>;
    expect(plugin).toBeDefined();
    expect(plugin.apply).toBe('build');
    expect((plugin.generateBundle as { order: string }).order).toBe('post');
  });

  it('writes every page but the home over the built shell, and the sitemap', () => {
    const bundle = { 'index.html': { type: 'asset', fileName: 'index.html', source: BUILT } as Asset, 'icons/vitela-512.png': icon };
    const emitted = build(bundle);
    const pages = seoPages();
    expect(Object.keys(emitted).sort()).toEqual([...pages.filter((page) => page.file !== 'index.html').map((page) => page.file), 'sitemap.xml'].sort());
    expect(emitted['es/edit.html']).toContain('<html lang="es"');
    expect(emitted['es/edit.html']).toContain('src="/assets/index-abc.js"');
    expect(emitted['sitemap.xml']).toContain('<loc>https://vitelapdf.es/es/edit</loc>');
    // The unprefixed home is the built index.html itself, given its head and text.
    expect(bundle['index.html'].source).toContain('<link rel="canonical" href="https://vitelapdf.es/" />');
  });

  it('fails the build without the shell or the link-preview icon', () => {
    expect(() => build({ 'icons/vitela-512.png': icon })).toThrow(/index\.html/);
    expect(() => build({ 'index.html': { type: 'asset', fileName: 'index.html', source: BUILT } })).toThrow(/vitela-512/);
  });
});
