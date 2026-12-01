// What each update channel announces. Run by the channels workflow once a release is published:
//   node scripts/update-channels.mjs publish <folder>   the folder holds release.json (`gh release view
//                                                       --json tagName,body,assets`), the .sig files and
//                                                       the current beta.json / stable.json, if any
//   node scripts/update-channels.mjs block <folder> <version>
// The channel files that changed are written to <folder>/out.
import { existsSync, mkdirSync, readFileSync, writeFileSync } from 'node:fs';
import { join } from 'node:path';
import { pathToFileURL } from 'node:url';
import { androidVersionCode } from './release-version.mjs';

const CHANNELS = ['beta', 'stable'];

/** The installer each platform expects; the app also requires this name in the signature. */
export function installerNames(version) {
  return { 'windows-x86_64': `VibeDeck_${version}_x64-setup.exe`, android: `VibeDeck_${version}_android.apk` };
}

/** The version code orders releases the same way semantic versioning does. */
const newer = (a, b) => androidVersionCode(a) > androidVersionCode(b);

export function manifestOf(release, signatures) {
  const version = release.tagName.replace(/^v/, '');
  androidVersionCode(version);
  const platforms = {};
  for (const [platform, name] of Object.entries(installerNames(version))) {
    const asset = release.assets.find((item) => item.name === name);
    if (!asset || !signatures[name]) throw new Error(`The release lacks ${name} or its .sig`);
    platforms[platform] = { url: asset.url, size: asset.size, signature: signatures[name].trim() };
  }
  return { version, notes: release.body ?? '', blocked: [], platforms };
}

/**
 * The channel files to rewrite. Beta users get betas and stable releases, stable users only stable
 * ones, and a channel never goes back to an older release.
 */
export function publish(manifest, current) {
  const targets = manifest.version.includes('-') ? ['beta'] : CHANNELS;
  const changed = {};
  for (const channel of targets) {
    const before = current[channel];
    if (before && newer(before.version, manifest.version)) continue;
    changed[channel] = { ...manifest, blocked: before?.blocked ?? [] };
  }
  return changed;
}

/** Withdraws a version: apps throw away a download of it and stop offering it. */
export function block(version, current) {
  androidVersionCode(version);
  const changed = {};
  for (const channel of CHANNELS) {
    const before = current[channel];
    if (before) changed[channel] = { ...before, blocked: [...new Set([...(before.blocked ?? []), version])] };
  }
  return changed;
}

function main([command, folder, version]) {
  const read = (name) => (existsSync(join(folder, name)) ? readFileSync(join(folder, name), 'utf8') : null);
  const current = Object.fromEntries(CHANNELS.map((channel) => [channel, JSON.parse(read(`${channel}.json`) ?? 'null')]));
  let changed;
  if (command === 'block') {
    changed = block(version, current);
  } else if (command === 'publish') {
    const release = JSON.parse(read('release.json'));
    const names = Object.values(installerNames(release.tagName.replace(/^v/, '')));
    const signatures = Object.fromEntries(names.map((name) => [name, read(`${name}.sig`)]));
    changed = publish(manifestOf(release, signatures), current);
  } else {
    throw new Error('Use: publish <folder> | block <folder> <version>');
  }
  mkdirSync(join(folder, 'out'), { recursive: true });
  for (const [channel, manifest] of Object.entries(changed)) {
    writeFileSync(join(folder, 'out', `${channel}.json`), `${JSON.stringify(manifest, null, 2)}\n`);
    console.log(`${channel}: ${manifest.version}`);
  }
  if (!Object.keys(changed).length) console.log('No channel changes.');
}

if (process.argv[1] && import.meta.url === pathToFileURL(process.argv[1]).href) main(process.argv.slice(2));
