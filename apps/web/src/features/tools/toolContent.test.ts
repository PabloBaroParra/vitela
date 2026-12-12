import { describe, expect, it } from 'vitest';
import { en, es } from '../../i18n/messages/toolContent';
import { TOOL_CONTENT, toolContentOf } from './toolContent';
import { TOOLS } from './tools';

describe('the tool content', () => {
  it('gives every tool an intro and three questions, each with an answer', () => {
    for (const tool of TOOLS) {
      const content = toolContentOf(tool);
      expect(content.intro, tool.id).toMatch(/^toolContent\./);
      expect(content.faqs, tool.id).toHaveLength(3);
      for (const faq of content.faqs) {
        expect(en[faq.question], faq.question).toMatch(/\?$/);
        expect(es[faq.question], faq.question).toMatch(/^¿.*\?$/);
        expect(en[faq.answer].length, faq.answer).toBeGreaterThan(0);
      }
    }
  });

  it('uses every message once, so no tool repeats another one', () => {
    const keys = Object.values(TOOL_CONTENT).flatMap((content) => [
      content.intro,
      ...content.faqs.flatMap((faq) => [faq.question, faq.answer]),
    ]);
    expect(new Set(keys).size).toBe(keys.length);
    const used = new Set<string>(keys);
    for (const key of Object.keys(en)) if (!key.endsWith('Title')) expect(used.has(key), key).toBe(true);
  });

  it('keeps every message plain text: the static pages print it as is', () => {
    for (const catalog of [en, es]) for (const [key, text] of Object.entries(catalog)) expect(text, key).not.toContain('{');
  });
});
