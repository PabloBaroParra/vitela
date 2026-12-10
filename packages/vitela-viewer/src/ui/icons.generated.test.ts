/// <reference types="node" />
// @vitest-environment node
// The generated icon data is assets/icons, element for element: a changed
// SVG there must be followed by `npm run icons --workspace @vitela/viewer`.

import { readdirSync, readFileSync } from 'node:fs';
import { fileURLToPath } from 'node:url';
import { describe, expect, it } from 'vitest';
import { ICONS } from './icons.generated';

const dir = fileURLToPath(new URL('../../../../assets/icons', import.meta.url));

function elementsOf(svg: string): [string, Record<string, string>][] {
  return [...svg.matchAll(/<(path|rect|circle|line|polyline|polygon|ellipse)\s([^>]*?)\/>/g)].map((match) => [
    match[1]!,
    Object.fromEntries([...match[2]!.matchAll(/([a-zA-Z][\w-]*)="([^"]*)"/g)].map(([, name, value]) => [name!, value!])),
  ]);
}

describe('shell icons', () => {
  const files = readdirSync(dir).filter((name) => name.endsWith('.svg'));

  it('has one entry per SVG in assets/icons, and no other', () => {
    expect(Object.keys(ICONS).sort()).toEqual(files.map((file) => file.slice(0, -4)).sort());
  });

  it('draws what each SVG draws', () => {
    for (const file of files) {
      const name = file.slice(0, -4) as keyof typeof ICONS;
      expect(ICONS[name], file).toEqual(elementsOf(readFileSync(`${dir}/${file}`, 'utf8')));
    }
  });

  it('keeps the tint token the shells replace, so currentColor can stand in for it', () => {
    for (const file of files) expect(readFileSync(`${dir}/${file}`, 'utf8'), file).toContain('stroke="#000000"');
  });
});
