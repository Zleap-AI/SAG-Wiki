import {execFileSync, spawn} from 'node:child_process';
import {readFileSync} from 'node:fs';
import {connect} from 'node:net';
import {join, resolve} from 'node:path';
import {importerFresh} from './importer-fresh.mjs';

// Fast desktop dev start. `npm run tauri dev` serialises the dev server and the
// desktop build behind the npm and tauri-cli layers and rebuilds the CLI sidecar
// on every launch. Here the dev server and the desktop build run at the same
// time. Freshness is left to cargo's own fingerprints: an mtime heuristic that
// misses one input leaves a stale binary whose SAG_BUILD_ID no longer matches
// the sidecar, and the app opens with a dead service connection.
//
// No TAURI_ENV_* is fabricated for the cargo child: tauri-build folds those into
// the crate fingerprint, so a slightly different set would rebuild the desktop
// crate on every switch between this entry point and `tauri dev`.

const root = process.cwd();
const started = Date.now();
const elapsed = () => Date.now() - started;

function run(command, args, options = {}) {
  return new Promise(done => {
    const child = spawn(command, args, {stdio: 'inherit', cwd: root, ...options});
    child.on('exit', (code, signal) => done(code ?? (signal ? 1 : 0)));
  });
}

function cargoTargetDir() {
  if (process.env.CARGO_TARGET_DIR) return resolve(root, process.env.CARGO_TARGET_DIR);
  for (const file of ['.cargo/config.toml', '.cargo/config', join(process.env.USERPROFILE || process.env.HOME || '', '.cargo/config.toml')]) {
    try {
      const found = readFileSync(file, 'utf8').match(new RegExp('^\\s*target-dir\\s*=\\s*["\'](.+?)["\']', 'm'));
      if (found) return resolve(found[1]);
    } catch {}
  }
  return join(root, 'src-tauri', 'target');
}

const exe = join(cargoTargetDir(), 'debug', process.platform === 'win32' ? 'sag-desktop.exe' : 'sag-desktop');
const sidecar = join(root, 'src-tauri', 'bin', 'development', process.platform === 'win32' ? 'sag.exe' : 'sag');

// A forced kill of the desktop leaves the dev service holding the sidecar file,
// so the rebuild keeps the old binary and the two builds drift apart.
async function stopDevService() {
  if (process.platform !== 'win32') return;
  const script = "Get-Process -Name sag -ErrorAction SilentlyContinue | Where-Object { $_.Path -eq '" + sidecar.replaceAll("'", "''") + "' } | Stop-Process -Force";
  await run('powershell', ['-NoProfile', '-Command', script]);
}
await stopDevService();

// The CLI build script skips cargo's work and the sidecar copy when nothing
// changed; running it every launch keeps the sidecar in step with the sources.
const cliBuild = await run(process.execPath, ['scripts/build-cli.mjs', '--debug']);
if (cliBuild !== 0) process.exit(cliBuild);

if (!importerFresh(root)) {
  const code = await run(process.execPath, ['scripts/build-importer.mjs']);
  if (code !== 0) process.exit(code);
}
console.log(`prepare ${elapsed()} ms`);

const script = JSON.parse(readFileSync(join(root, 'package.json'), 'utf8')).scripts.dev.split(/\s+/);
const vite = spawn(process.execPath, [join(root, 'node_modules/vite/bin/vite.js'), ...script.slice(script.indexOf('vite') + 1)], {stdio: 'inherit', cwd: root});

const desktopBuild = run('cargo', ['build', '--no-default-features'], {cwd: join(root, 'src-tauri')});

// Wait for the dev server before handing the window a URL to load.
const portReady = new Promise(done => {
  const attempt = () => {
    const socket = connect({host: '127.0.0.1', port: 1420}, () => { socket.end(); done(); });
    socket.on('error', () => setTimeout(attempt, 40));
  };
  attempt();
});

const [build] = await Promise.all([desktopBuild, portReady]);
if (build !== 0) {
  vite.kill();
  process.exit(build);
}
console.log(`ready ${elapsed()} ms`);

// Fail before opening a window that cannot talk to its service.
const buildInfo = file => JSON.parse(execFileSync(file, ['--build-info'], {encoding: 'utf8', cwd: root}));
const desktop = buildInfo(exe);
const service = buildInfo(sidecar);
if (desktop.build_id !== service.build_id) {
  vite.kill();
  console.error(`dev 产物不一致：desktop ${desktop.build_id} / sidecar ${service.build_id}，请重新构建两侧`);
  process.exit(1);
}

const app = spawn(exe, [], {stdio: 'inherit', cwd: root});
const stop = () => { app.kill(); vite.kill(); };
for (const signal of ['SIGINT', 'SIGTERM']) process.on(signal, stop);
app.on('exit', code => { vite.kill(); process.exit(code ?? 0); });
