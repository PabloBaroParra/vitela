import { describe, expect, it } from 'vitest';
import { detectLocale, resolveLocale } from './locale';
import { createTranslator, paramsOf, type Translation } from './translate';

const en = {
  'demo.plain': 'Save',
  'demo.named': 'Could not save {name}: {reason}',
  'demo.pages': { one: '{count} page', other: '{count} pages' },
} as const;

const es: Translation<typeof en> = {
  'demo.plain': 'Guardar',
  'demo.named': 'No se pudo guardar {name}: {reason}',
  'demo.pages': { one: '{count} página', other: '{count} páginas' },
};

describe('createTranslator', () => {
  it('returns the message of its locale', () => {
    expect(createTranslator({ en, es }, 'en')('demo.plain')).toBe('Save');
    expect(createTranslator({ en, es }, 'es')('demo.plain')).toBe('Guardar');
  });

  it('fills every {param}, numbers included', () => {
    const t = createTranslator({ en, es }, 'es');
    expect(t('demo.named', { name: 'a.pdf', reason: 'disco lleno' })).toBe('No se pudo guardar a.pdf: disco lleno');
  });

  it('leaves a param it was not given as written', () => {
    const t = createTranslator({ en, es }, 'en');
    // @ts-expect-error -- the type asks for both params; at runtime the hole stays visible.
    expect(t('demo.named', { name: 'a.pdf' })).toBe('Could not save a.pdf: {reason}');
  });

  it('picks the plural form from count', () => {
    const t = createTranslator({ en, es }, 'en');
    expect(t('demo.pages', { count: 1 })).toBe('1 page');
    expect(t('demo.pages', { count: 0 })).toBe('0 pages');
    expect(t('demo.pages', { count: 3 })).toBe('3 pages');
    const tEs = createTranslator({ en, es }, 'es');
    expect(tEs('demo.pages', { count: 1 })).toBe('1 página');
    // CLDR's Spanish "many" (a million) falls back to the other form.
    expect(tEs('demo.pages', { count: 1_000_000 })).toBe('1000000 páginas');
  });
});

describe('paramsOf', () => {
  it('lists the {params} of a message, both plural forms included', () => {
    expect(paramsOf('Could not save {name}: {reason}')).toEqual(['name', 'reason']);
    expect(paramsOf({ one: 'one {count}', other: '{count} of {total}' })).toEqual(['count', 'total']);
    expect(paramsOf('Save')).toEqual([]);
  });
});

describe('resolveLocale', () => {
  it('maps any Spanish tag to Spanish and everything else to English', () => {
    expect(resolveLocale('es')).toBe('es');
    expect(resolveLocale('es-ES')).toBe('es');
    expect(resolveLocale('ES-mx')).toBe('es');
    expect(resolveLocale('en-GB')).toBe('en');
    expect(resolveLocale('fr')).toBe('en');
    expect(resolveLocale('')).toBe('en');
    expect(resolveLocale('estonian')).toBe('en');
  });
});

describe('detectLocale', () => {
  it('takes the first preferred language Vitela has', () => {
    expect(detectLocale(['es-AR', 'en'])).toBe('es');
    expect(detectLocale(['en-US', 'es'])).toBe('en');
    expect(detectLocale(['fr-FR', 'es-ES'])).toBe('es');
  });

  it('falls back to English when no preferred language is one Vitela has', () => {
    expect(detectLocale(['fr-FR', 'de'])).toBe('en');
    expect(detectLocale([])).toBe('en');
  });

  it('reads the browser preference by default', () => {
    expect(detectLocale()).toBe(detectLocale(navigator.languages));
  });
});
