import {spawn} from 'node:child_process';
import {readFileSync} from 'node:fs';
import {connect} from 'node:net';
import {join} from 'node:path';
import {devCliState, writeDevCliStamp} from './dev-cli-fresh.mjs';
import {importerFresh} from './importer-fresh.mjs';

// Fast desktop dev start. `tauri dev` serialises the dev server and the desktop
// build behind the npm and tauri-cli layers, and rebuilds the CLI sidecar on
// every launch. Here the dev server and `cargo run` start together, and the CLI
// and importer are only built when their sources moved.
//
// The TAURI_ENV_* variables mirror what the Tauri CLI exports: tauri-build makes
// them part of the crate fingerprint, so passing them keeps this entry point and
// `npm run tauri dev` on the same build cache instead of thrashing it.

const root = process.cwd();
const started = Date.now();
const elapsed = () => Date.now() - started;
// eslint-disable-next-line no-unused-vars
const arch = {x64: 'x86_64', arm64: 'aarch64'}[process.arch] || process.arch;
const platform = {win32: 'windows', darwin: 'macos'}[process.platform] || 'linux';
const env = {
  ...process.env,
  TAURI_ENV_DEBUG: 'true',
  TAURI_ENV_PLATFORM: platform,
  TAURI_ENV_ARCH: arch,
  TAURI_ENV_FAMILY: ['windows', 'linux'].includes(platform) ? 'desktop' : 'unix',
  TAURI_ENV_TARGET_TRIPLE: process.env.TAURI_ENV_TARGET_TRIPLE || `${arch}-${platform === 'windows' ? 'pc-windows-msvc' : platform === 'macos' ? 'apple-darwin' : 'unknown-linux-gnu'}`,
};

function run(command, args, options = {}) {
  return new Promise(done => {
    const child = spawn(command, args, {stdio: 'inherit', cwd: root, env, ...options});
    child.on('exit', (code, signal) => done(code ?? (signal ? 1 : 0)));
  });
}

const cli = devCliState(root);
if (!cli.fresh) {
  console.log(`dev CLI: ${cli.reason}; rebuilding`);
  const code = await run(process.execPath, ['scripts/build-cli.mjs', '--debug']);
  if (code !== 0) process.exit(code);
  writeDevCliStamp({root, newestSource: cli.newestSource});
}
if (!importerFresh(root)) {
  const code = await run(process.execPath, ['scripts/build-importer.mjs']);
  if (code !== 0) process.exit(code);
}
console.log(`prepare ${elapsed()} ms`);

const script = JSON.parse(readFileSync(join(root, 'package.json'), 'utf8')).scripts.dev.split(/\s+/);
const vite = spawn(process.execPath, [join(root, 'node_modules/vite/bin/vite.js'), ...script.slice(script.indexOf('vite') + 1)], {stdio: 'inherit', cwd: root, env});

const desktop = spawn('cargo', ['run', '--no-default-features'], {stdio: 'inherit', cwd: join(root, 'src-tauri'), env});

// Start the window only once the dev server answers, so the first paint is not a
// connection error page.
const portReady = new Promise(done => {
  const attempt = () => {
    const socket = connect({host: '127.0.0.1', port: 1420}, () => { socket.end(); done(); });
    socket.on('error', () => setTimeout(attempt, 50));
  };
  attempt();
});
const desktopUp = new Promise(done => desktop.on('exit', code => done(code ?? 1)));

await portReady;
console.log(`vite ready ${elapsed()} ms`);
const code = await desktopUp;
vite.kill();
process.exit(code);
