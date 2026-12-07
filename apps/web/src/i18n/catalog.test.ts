import { describe, expect, it } from 'vitest';
import { paramsOf, type Message } from '@vitela/viewer';
import { appCatalogs, appSources } from './catalog';

describe('the app catalog', () => {
  const en: Record<string, Message> = appCatalogs.en;
  const es: Record<string, Message> = appCatalogs.es;

  it('has exactly the English keys in Spanish', () => {
    expect(Object.keys(es).sort()).toEqual(Object.keys(en).sort());
  });

  it('gives every Spanish message the params and the kind of its English one', () => {
    for (const key of Object.keys(en)) {
      expect(typeof es[key], key).toBe(typeof en[key]);
      expect(paramsOf(es[key]!), key).toEqual(paramsOf(en[key]!));
    }
  });

  it('has no empty Spanish message', () => {
    for (const [key, message] of Object.entries(es)) {
      const texts = typeof message === 'string' ? [message] : [message.one, message.other];
      for (const text of texts) expect(text.trim(), key).not.toBe('');
    }
  });

  it('never defines one key in two files', () => {
    const keys = appSources.flatMap((source) => Object.keys(source.en));
    expect(new Set(keys).size).toBe(keys.length);
  });
});
