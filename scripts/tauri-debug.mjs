import { spawn } from 'node:child_process';
import process from 'node:process';
import { fileURLToPath } from 'node:url';

const port = process.env.VIBEDECK_CDP_PORT || '9222';
const npmCommand = process.platform === 'win32' ? 'npm.cmd' : 'npm';
const additionalArgs = `--remote-debugging-port=${port}`;

// The test build is another app to the system (its own identifier: data, sign-in and WebView folders apart
// from the installed one). `tauri.dev.conf.json` is merged over `tauri.conf.json`.
const devConfig = fileURLToPath(new URL('./tauri.dev.conf.json', import.meta.url));
const quoted = (text) => (/\s/.test(text) ? `"${text}"` : text);

const child = spawn(npmCommand, ['run', 'tauri', '--', 'dev', '--config', quoted(devConfig)], {
  env: {
    ...process.env,
    WEBVIEW2_ADDITIONAL_BROWSER_ARGUMENTS: additionalArgs,
  },
  shell: process.platform === 'win32',
  stdio: 'inherit',
});

console.log('[VibeDeck] Test build "VibeDeck Dev": data in %LOCALAPPDATA%\\com.vibedeck.desktop.dev and %APPDATA%\\com.vibedeck.desktop.dev (npm run dev:clean removes them).');
console.log(`[VibeDeck] Tauri WebView2 remote debugging: http://127.0.0.1:${port}`);
console.log('[VibeDeck] Use Playwright connectOverCDP against this endpoint in development only.');

function stopChild(signal) {
  if (!child.killed) child.kill(signal);
}

process.once('SIGINT', () => stopChild('SIGINT'));
process.once('SIGTERM', () => stopChild('SIGTERM'));

child.once('exit', (code, signal) => {
  process.exitCode = code ?? (signal ? 1 : 0);
});
