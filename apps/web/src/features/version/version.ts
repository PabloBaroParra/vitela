// Home's footer: which build of Vitela this is (as the desktop shells'
// home/version.rs). The release tag is the only real version, so a build is
// handed it in `VITELA_VERSION` (vite.config.ts puts it in
// `__VITELA_VERSION__`); any other build says it is a development one
// instead of claiming a number it does not have.

declare const __VITELA_VERSION__: string | undefined;

/** The version this bundle was built as: a release tag's semver, or null for a development build. */
export function buildVersion(raw: string | undefined): string | null {
  const version = raw?.trim().replace(/^v(?=\d)/, '') ?? '';
  return version === '' ? null : version;
}

export const BUILD_VERSION = buildVersion(typeof __VITELA_VERSION__ === 'string' ? __VITELA_VERSION__ : undefined);
