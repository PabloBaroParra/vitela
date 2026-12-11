import { describe, expect, it } from 'vitest';
import { LOCALES } from '@vitela/viewer';
import { localeOfPath, localizePath, PATH_LOCALES, splitLocale } from './localePath';
import { pageLocale } from './pageLocale';

describe('PATH_LOCALES', () => {
  it("is every language Vitela's interface is written in", () => {
    expect([...PATH_LOCALES].sort()).toEqual([...LOCALES].sort());
  });
});

describe('splitLocale', () => {
  it('takes a language prefix off a path, leaving the app path', () => {
    expect(splitLocale('/es/edit')).toEqual({ locale: 'es', path: '/edit' });
    expect(splitLocale('/en/pdf-to-image')).toEqual({ locale: 'en', path: '/pdf-to-image' });
  });

  it("reads a language's home with or without its slash", () => {
    expect(splitLocale('/es/')).toEqual({ locale: 'es', path: '/' });
    expect(splitLocale('/es')).toEqual({ locale: 'es', path: '/' });
    expect(splitLocale('/en/index.html')).toEqual({ locale: 'en', path: '/index.html' });
  });

  it('leaves an unprefixed path, or an unknown language, as it is', () => {
    expect(splitLocale('/')).toEqual({ locale: null, path: '/' });
    expect(splitLocale('/edit')).toEqual({ locale: null, path: '/edit' });
    expect(splitLocale('/fr/edit')).toEqual({ locale: null, path: '/fr/edit' });
    expect(splitLocale('/espanol')).toEqual({ locale: null, path: '/espanol' });
    expect(splitLocale('/ES/edit')).toEqual({ locale: null, path: '/ES/edit' });
  });
});

describe('localeOfPath', () => {
  it("is the prefix's language, or null without one", () => {
    expect(localeOfPath('/es/sign')).toBe('es');
    expect(localeOfPath('/en/')).toBe('en');
    expect(localeOfPath('/sign')).toBeNull();
  });
});

describe('localizePath', () => {
  it("puts an app path under a language's prefix; home is the prefix's folder", () => {
    expect(localizePath('/edit', 'es')).toBe('/es/edit');
    expect(localizePath('/', 'en')).toBe('/en/');
  });

  it('is the app path itself without a language', () => {
    expect(localizePath('/edit', null)).toBe('/edit');
    expect(localizePath('/', null)).toBe('/');
  });

  it('replaces a prefix the path already has, so it can be applied twice', () => {
    expect(localizePath('/es/edit', 'es')).toBe('/es/edit');
    expect(localizePath('/en/edit', 'es')).toBe('/es/edit');
    expect(localizePath('/es/', null)).toBe('/');
  });
});

describe('pageLocale', () => {
  it("is the URL's language when it has one, whatever the browser prefers", () => {
    expect(pageLocale('/es/edit', ['en-US'])).toBe('es');
    expect(pageLocale('/en/', ['es-ES', 'es'])).toBe('en');
  });

  it("follows the browser's preferences on an unprefixed path", () => {
    expect(pageLocale('/edit', ['es-MX'])).toBe('es');
    expect(pageLocale('/', ['de-DE'])).toBe('en');
  });
});
