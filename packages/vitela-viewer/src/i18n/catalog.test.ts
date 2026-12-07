import { describe, expect, it } from 'vitest';
import { viewerCatalogs, viewerSources } from './catalog';
import { paramsOf, type Message } from './translate';

describe('the editor catalog', () => {
  it('has exactly the English keys in Spanish', () => {
    expect(Object.keys(viewerCatalogs.es).sort()).toEqual(Object.keys(viewerCatalogs.en).sort());
  });

  it('gives every Spanish message the params and the kind of its English one', () => {
    const en: Record<string, Message> = viewerCatalogs.en;
    const es: Record<string, Message> = viewerCatalogs.es;
    for (const key of Object.keys(en)) {
      const source = en[key]!;
      const translation = es[key]!;
      expect(typeof translation, key).toBe(typeof source);
      expect(paramsOf(translation), key).toEqual(paramsOf(source));
    }
  });

  it('has no empty Spanish message', () => {
    const es: Record<string, Message> = viewerCatalogs.es;
    for (const [key, message] of Object.entries(es)) {
      const texts = typeof message === 'string' ? [message] : [message.one, message.other];
      for (const text of texts) expect(text.trim(), key).not.toBe('');
    }
  });

  it('never defines one key in two feature files', () => {
    const keys = viewerSources.flatMap((source) => Object.keys(source.en));
    expect(new Set(keys).size).toBe(keys.length);
  });

  it('prefixes every key with its feature', () => {
    for (const key of Object.keys(viewerCatalogs.en)) expect(key).toMatch(/^[a-zA-Z]+\.[a-zA-Z0-9.]+$/);
  });
});
