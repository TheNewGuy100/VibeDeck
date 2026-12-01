import { describe, expect, it } from 'vitest';
import { androidVersionCode, versionProblems } from './release-version.mjs';

describe('androidVersionCode', () => {
  it('grows with every release', () => {
    const order = ['0.1.0-beta.2', '0.1.0-beta.10', '0.1.0-rc.1', '0.1.0', '0.1.1-beta.1', '0.2.0', '1.0.0'];
    const codes = order.map(androidVersionCode);
    expect(codes).toEqual([...codes].sort((a, b) => a - b));
    expect(new Set(codes).size).toBe(codes.length);
    // The first published betas used 1000 (what Tauri derives from 0.1.0).
    expect(codes[0]).toBeGreaterThan(1000);
  });

  it('refuses what it cannot order', () => {
    for (const version of ['1.0', '0.1.0-alpha.1', '0.1.0-beta.0', '0.1.0-beta.50', '0.1.0-rc.49', '0.100.0']) {
      expect(() => androidVersionCode(version)).toThrow();
    }
  });
});

describe('versionProblems', () => {
  const release = { packageVersion: '0.1.0-beta.2', tauriVersion: '0.1.0-beta.2', cargoVersion: '0.1.0-beta.2', versionCode: 10002 };

  it('accepts a consistent release, with or without the tag', () => {
    expect(versionProblems(release)).toEqual([]);
    expect(versionProblems({ ...release, tag: 'v0.1.0-beta.2' })).toEqual([]);
  });

  it('names what disagrees', () => {
    expect(versionProblems({ ...release, versionCode: 1000, tag: 'v0.1.0' })).toHaveLength(2);
    expect(versionProblems({ ...release, cargoVersion: '0.1.0' })[0]).toContain('Cargo.toml');
  });
});
