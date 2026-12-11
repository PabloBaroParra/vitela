// Which file the deployed site answers a path with, the way Cloudflare Pages
// routes it: public/_redirects first, then the static files with Pages'
// clean URLs (`/es/edit` is es/edit.html, `/es/` is es/index.html, and the
// other spellings, `/es/edit.html`, `/es/edit/`, `/es`, `/es/index.html`,
// redirect to those), else 404.html with a 404 status. `vite preview` routes
// through this (scripts/hostRoutes.ts): left to itself it would answer an
// unknown path with the shell, as a single-page app, which the deployed site
// never does. Pure, so Vitest pins it against the real file (routes.test.ts).
//
// Only what the site uses is read: exact source paths in _redirects (no
// splats or placeholders). The clean-URL redirects are 307s, as Cloudflare's
// asset server documents them.

export interface RedirectRule {
  readonly from: string;
  readonly to: string;
  readonly status: number;
}

export type Route =
  | { readonly kind: 'file'; readonly path: string }
  | { readonly kind: 'redirect'; readonly to: string; readonly status: number }
  | { readonly kind: 'notFound'; readonly path: '/404.html' };

export function parseRedirects(text: string): RedirectRule[] {
  return text
    .split(/\r?\n/)
    .map((line) => line.trim())
    .filter((line) => line !== '' && !line.startsWith('#'))
    .map((line) => {
      const [from = '', to = '', status] = line.split(/\s+/);
      return { from, to, status: status ? Number(status) : 302 };
    });
}

/** How the site answers `pathname`; `isFile` says whether the build has a file at a path. */
export function routeFor(rules: readonly RedirectRule[], requested: string, isFile: (path: string) => boolean): Route {
  // `//edit/` would redirect to `//edit`, another host: leading slashes collapse to one.
  const pathname = requested.replace(/^\/{2,}/, '/');
  const rule = rules.find((candidate) => candidate.from === pathname);
  if (rule && rule.status !== 200) return { kind: 'redirect', to: rule.to, status: rule.status };
  if (rule) return cleanUrl(rule.to, isFile) ?? NOT_FOUND;
  return cleanUrl(pathname, isFile) ?? NOT_FOUND;
}

const NOT_FOUND = { kind: 'notFound', path: '/404.html' } as const;

const redirect = (to: string): Route => ({ kind: 'redirect', to, status: 307 });

/** Pages' static serving with clean URLs, or null when no file answers `path`. */
function cleanUrl(path: string, isFile: (path: string) => boolean): Route | null {
  if (path.endsWith('/')) {
    if (isFile(`${path}index.html`)) return { kind: 'file', path: `${path}index.html` };
    const bare = path.slice(0, -1);
    return bare !== '' && isFile(`${bare}.html`) ? redirect(bare) : null;
  }
  if (path.endsWith('/index.html') && isFile(path)) return redirect(path.slice(0, -'index.html'.length));
  if (path.endsWith('.html') && isFile(path)) return redirect(path.slice(0, -'.html'.length));
  if (isFile(path)) return { kind: 'file', path };
  if (isFile(`${path}.html`)) return { kind: 'file', path: `${path}.html` };
  if (isFile(`${path}/index.html`)) return redirect(`${path}/`);
  return null;
}
