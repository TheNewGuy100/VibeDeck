// One version, written in four places. This checks they agree (and, on a tag, that the tag does too):
//   node scripts/release-version.mjs [vX.Y.Z[-beta.N|-rc.N]]
// With GITHUB_OUTPUT set it also exports `version` and `prerelease` for the release workflow.
import { appendFileSync, readFileSync } from 'node:fs';
import { pathToFileURL } from 'node:url';

const VERSION = /^(\d+)\.(\d+)\.(\d+)(?:-(beta|rc)\.(\d+))?$/;

/**
 * Android orders builds by this integer alone, so every release needs its own and a higher one:
 * major*1000000 + minor*10000 + patch*100 + stage, where beta.N is N (1-49), rc.N is 50+N and the
 * stable release is 99.
 */
export function androidVersionCode(version) {
  const match = VERSION.exec(version);
  if (!match) throw new Error(`'${version}' is not X.Y.Z, X.Y.Z-beta.N or X.Y.Z-rc.N`);
  const [major, minor, patch] = match.slice(1, 4).map(Number);
  const [stage, number] = [match[4], Number(match[5])];
  if (major > 2000 || minor > 99 || patch > 99) throw new Error(`'${version}' does not fit the version code`);
  if (stage && (number < 1 || number > (stage === 'beta' ? 49 : 48))) {
    throw new Error(`'${version}': beta goes from 1 to 49 and rc from 1 to 48`);
  }
  const suffix = stage === 'beta' ? number : stage === 'rc' ? 50 + number : 99;
  return major * 1_000_000 + minor * 10_000 + patch * 100 + suffix;
}

/** Lists everything that disagrees with `package.json`; empty when the release is consistent. */
export function versionProblems({ packageVersion, tauriVersion, cargoVersion, versionCode, tag }) {
  const problems = [];
  const expect = (label, actual, wanted) => {
    if (actual !== wanted) problems.push(`${label} is ${actual}, expected ${wanted}`);
  };
  expect('tauri.conf.json version', tauriVersion, packageVersion);
  expect('Cargo.toml version', cargoVersion, packageVersion);
  expect('tauri.conf.json bundle.android.versionCode', versionCode, androidVersionCode(packageVersion));
  if (tag) expect('the tag', tag.replace(/^v/, ''), packageVersion);
  return problems;
}

function main() {
  const text = (path) => readFileSync(new URL(`../${path}`, import.meta.url), 'utf8');
  const packageVersion = JSON.parse(text('package.json')).version;
  const config = JSON.parse(text('src-tauri/tauri.conf.json'));
  const problems = versionProblems({
    packageVersion,
    tauriVersion: config.version,
    cargoVersion: /^version\s*=\s*"([^"]+)"/m.exec(text('src-tauri/Cargo.toml'))?.[1],
    versionCode: config.bundle?.android?.versionCode,
    tag: process.argv[2],
  });
  if (problems.length) {
    console.error(problems.join('\n'));
    process.exit(1);
  }
  console.log(`${packageVersion} (Android ${androidVersionCode(packageVersion)})`);
  if (process.env.GITHUB_OUTPUT) {
    appendFileSync(process.env.GITHUB_OUTPUT, `version=${packageVersion}\nprerelease=${packageVersion.includes('-')}\n`);
  }
}

if (process.argv[1] && import.meta.url === pathToFileURL(process.argv[1]).href) main();
