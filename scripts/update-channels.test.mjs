import { describe, expect, it } from 'vitest';
import { block, installerNames, manifestOf, publish } from './update-channels.mjs';

function release(version) {
  const names = Object.values(installerNames(version));
  return {
    release: { tagName: `v${version}`, body: 'notes', assets: names.map((name) => ({ name, size: 10, url: `https://example.test/${name}` })) },
    signatures: Object.fromEntries(names.map((name) => [name, 'signature\n'])),
  };
}
const manifest = (version) => {
  const { release: data, signatures } = release(version);
  return manifestOf(data, signatures);
};

describe('update channels', () => {
  it('builds the manifest from the published files', () => {
    const built = manifest('0.1.0-beta.3');
    expect(built.platforms.android).toEqual({ url: 'https://example.test/VibeDeck_0.1.0-beta.3_android.apk', size: 10, signature: 'signature' });
    expect(Object.keys(built.platforms)).toEqual(['windows-x86_64', 'android']);
  });

  it('refuses a release without a signed installer for each platform', () => {
    const { release: data, signatures } = release('0.1.0');
    expect(() => manifestOf(data, { ...signatures, 'VibeDeck_0.1.0_android.apk': null })).toThrow();
    expect(() => manifestOf({ ...data, assets: [] }, signatures)).toThrow();
  });

  it('keeps betas out of the stable channel and offers stable releases to both', () => {
    expect(Object.keys(publish(manifest('0.1.0-beta.3'), {}))).toEqual(['beta']);
    expect(Object.keys(publish(manifest('0.1.0'), {}))).toEqual(['beta', 'stable']);
  });

  it('never moves a channel back', () => {
    const current = { beta: manifest('0.2.0-beta.1'), stable: manifest('0.1.0') };
    expect(publish(manifest('0.1.1'), current)).toEqual({ stable: manifest('0.1.1') });
    expect(publish(manifest('0.1.0-beta.9'), current)).toEqual({});
  });

  it('remembers withdrawn versions through later releases', () => {
    const blocked = block('0.1.0-beta.3', { beta: manifest('0.1.0-beta.3') });
    expect(blocked.beta.blocked).toEqual(['0.1.0-beta.3']);
    expect(blocked.stable).toBeUndefined();
    expect(publish(manifest('0.1.0-beta.4'), blocked).beta.blocked).toEqual(['0.1.0-beta.3']);
  });
});
