import { describe, expect, it } from 'vitest';
import { buildVersion } from './version';

describe('buildVersion', () => {
  it("is a release tag's semver, without the v", () => {
    expect(buildVersion('v0.1.0-beta.8')).toBe('0.1.0-beta.8');
    expect(buildVersion(' 1.2.3 ')).toBe('1.2.3');
  });

  it('is none for a build given no version', () => {
    expect(buildVersion(undefined)).toBeNull();
    expect(buildVersion('')).toBeNull();
    expect(buildVersion('  ')).toBeNull();
  });
});
