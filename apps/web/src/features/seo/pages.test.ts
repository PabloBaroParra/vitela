import { describe, expect, it } from 'vitest';
import { en as seoEn, es as seoEs } from '../../i18n/messages/seo';
import { en as toolsEn, es as toolsEs } from '../../i18n/messages/tools';
import { en as contentEn, es as contentEs } from '../../i18n/messages/toolContent';
import { toolContentOf } from '../tools/toolContent';
import { TOOLS } from '../tools/tools';
import { resolveRoute } from '../tools/route';
import { localeOfPath } from '../locale/localePath';
import { SITE_ORIGIN, seoPages } from './pages';

const pages = seoPages();
const escape = (text: string) => text.replace(/&/g, '&amp;').replace(/</g, '&lt;').replace(/>/g, '&gt;').replace(/"/g, '&quot;');
const byPath = (path: string) => pages.find((page) => page.path === path)!;

describe('the SEO messages', () => {
  it('keep every title within 60 characters and every description within 155', () => {
    for (const catalog of [seoEn, seoEs]) {
      for (const [key, text] of Object.entries(catalog)) {
        if (key.endsWith('Title')) expect(text.length, `${key}: ${text}`).toBeLessThanOrEqual(60);
        if (key.endsWith('Description')) expect(text.length, `${key}: ${text}`).toBeLessThanOrEqual(155);
      }
    }
  });
});

describe('seoPages', () => {
  it("puts each tool's intro and questions, as the app shows them, inside a prefixed page's #root", () => {
    for (const tool of TOOLS) {
      const content = toolContentOf(tool);
      for (const [prefix, messages] of [['/es', contentEs], ['/en', contentEn]] as const) {
        const html = byPath(`${prefix}${tool.path}`).content;
        expect(html).toContain(`<p>${escape(messages[content.intro])}</p>`);
        for (const faq of content.faqs) {
          expect(html).toContain(`<h3>${escape(messages[faq.question])}</h3>`);
          expect(html).toContain(`<p>${escape(messages[faq.answer])}</p>`);
        }
        expect(html).toContain(`<h2>${escape(messages['toolContent.howTitle'])}</h2>`);
        expect(html).toContain(`<h2>${escape(messages['toolContent.faqTitle'])}</h2>`);
      }
      expect(byPath(tool.path).content).toBe('');
    }
  });

  it('has a home and one page per tool, unprefixed and under each language', () => {
    const expected = ['/', '/en/', '/es/', ...TOOLS.flatMap((tool) => [tool.path, `/en${tool.path}`, `/es${tool.path}`])];
    expect(pages.map((page) => page.path).sort()).toEqual(expected.sort());
  });

  it('writes each page where Cloudflare Pages serves it at its clean URL, without a redirect', () => {
    expect(byPath('/').file).toBe('index.html');
    expect(byPath('/edit').file).toBe('edit.html');
    expect(byPath('/es/').file).toBe('es/index.html');
    expect(byPath('/en/pdf-to-image').file).toBe('en/pdf-to-image.html');
    for (const page of pages) {
      const served = page.path.endsWith('/') ? `${page.path}index.html` : `${page.path}.html`;
      expect(`/${page.file}`, page.path).toBe(served);
    }
  });

  it('routes every page in the app, in its language', () => {
    for (const page of pages) {
      expect(resolveRoute(page.path).kind, page.path).not.toBe('not-found');
      expect(page.lang, page.path).toBe(localeOfPath(page.path) ?? 'en');
    }
  });

  it('canonicalises each page to its own absolute URL', () => {
    for (const page of pages) expect(page.url, page.path).toBe(`${SITE_ORIGIN}${page.path}`);
    expect(SITE_ORIGIN).toBe('https://vitelapdf.es');
  });

  it('gives every page of one route the same hreflang set: es, en and the unprefixed x-default', () => {
    expect(byPath('/es/edit').alternates).toEqual([
      { hreflang: 'en', href: 'https://vitelapdf.es/en/edit' },
      { hreflang: 'es', href: 'https://vitelapdf.es/es/edit' },
      { hreflang: 'x-default', href: 'https://vitelapdf.es/edit' },
    ]);
    expect(byPath('/').alternates).toEqual(byPath('/en/').alternates);
    expect(byPath('/es/').alternates.find((link) => link.hreflang === 'x-default')?.href).toBe('https://vitelapdf.es/');
  });

  it("titles each page with its language's SEO messages, and the unprefixed ones in English", () => {
    expect(byPath('/es/edit').title).toBe(seoEs['seo.editTitle']);
    expect(byPath('/en/edit').title).toBe(seoEn['seo.editTitle']);
    expect(byPath('/edit').description).toBe(seoEn['seo.editDescription']);
    expect(byPath('/es/').title).toBe(seoEs['seo.homeTitle']);
    const titles = pages.filter((page) => page.lang === 'es').map((page) => page.title);
    expect(new Set(titles).size).toBe(titles.length);
  });

  it("shows the app's own words for the route as a prefixed page's text: the tool's name and description", () => {
    expect(byPath('/es/merge').content).toContain(`<h1>${toolsEs['tools.mergeName']}</h1>`);
    expect(byPath('/es/merge').content).toContain(toolsEs['tools.mergeDescription']);
    expect(byPath('/en/merge').content).toContain(`<h1>${toolsEn['tools.mergeName']}</h1>`);
  });

  // An unprefixed page's language follows the browser, so English text there
  // would flash for everyone else; the service worker also serves `/` for
  // every route.
  it('leaves the unprefixed pages without text: the app fills #root in the browser\'s language', () => {
    for (const page of pages.filter((each) => localeOfPath(each.path) === null)) expect(page.content, page.path).toBe('');
  });

  it("links the home page's tools, and a tool's way home, under the page's own prefix", () => {
    expect(byPath('/es/').content).toContain('href="/es/edit"');
    expect(byPath('/en/').content).toContain('href="/en/edit"');
    expect(byPath('/es/edit').content).toContain('href="/es/"');
  });

  it('writes pages only for the tools this web build can run', () => {
    const appOnly = { ...TOOLS.find((tool) => tool.id === 'sign')!, web: false };
    const some = seoPages(TOOLS.map((tool) => (tool.id === 'sign' ? appOnly : tool)));
    expect(some.some((page) => page.path.endsWith('/sign'))).toBe(false);
    expect(some.find((page) => page.path === '/en/')!.content).not.toContain('/en/sign"');
  });

  it('describes Vitela as a free web application in the structured data, and the home as a website', () => {
    const home = byPath('/es/');
    expect(home.jsonLd.map((item) => item['@type'])).toEqual(['WebSite', 'WebApplication']);
    const app = byPath('/en/sign').jsonLd.find((item) => item['@type'] === 'WebApplication')!;
    expect(app).toMatchObject({
      name: 'Vitela',
      url: 'https://vitelapdf.es/en/sign',
      operatingSystem: 'Any',
      inLanguage: 'en',
      offers: { '@type': 'Offer', price: '0' },
    });
  });
});
