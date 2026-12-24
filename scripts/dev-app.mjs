import {spawn} from 'node:child_process';
import {existsSync, readdirSync, readFileSync, statSync} from 'node:fs';
import {connect} from 'node:net';
import {join, resolve} from 'node:path';
import {crateSources, devCliState, newestMtime, writeDevCliStamp} from './dev-cli-fresh.mjs';
import {importerFresh} from './importer-fresh.mjs';

// Fast desktop dev start. `npm run tauri dev` serialises the dev server and the
// desktop build behind the npm and tauri-cli layers and rebuilds the CLI sidecar
// on every launch. Here the dev server and the desktop build run at the same
// time, and an unchanged build is launched directly instead of through cargo.
//
// No TAURI_ENV_* is fabricated for the cargo child: tauri-build folds those into
// the crate fingerprint, so a slightly different set would rebuild the desktop
// crate on every switch between this entry point and `tauri dev`.

const root = process.cwd();
const started = Date.now();
const elapsed = () => Date.now() - started;
const DESKTOP_SOURCE = new RegExp('(?:^|/)(?:src|capabilities)/|Cargo[.](?:toml|lock)$|tauri[^/]*[.]conf[.]json$');
const slash = path => path.replaceAll('\\', '/');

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

function desktopSources() {
  const files = [];
  const walk = dir => {
    let entries;
    try { entries = readdirSync(dir, {withFileTypes: true}); } catch { return; }
    for (const entry of entries) {
      const path = join(dir, entry.name);
      if (entry.isDirectory()) {
        if (entry.name !== 'target') walk(path);
      } else if (DESKTOP_SOURCE.test(slash(path))) {
        files.push(path);
      }
    }
  };
  walk(join(root, 'src-tauri'));
  return files;
}

// The CLI sidecar and the importer bundle are gates, not builds.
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

const exe = join(cargoTargetDir(), 'debug', process.platform === 'win32' ? 'sag-desktop.exe' : 'sag-desktop');
// protocol/build.rs hashes these crates into SAG_BUILD_ID, so the desktop binary
// goes stale when any of them change, not only when src-tauri changes.
const fresh = existsSync(exe) && statSync(exe).mtimeMs >= Math.max(newestMtime(desktopSources()), newestMtime(crateSources()));

const script = JSON.parse(readFileSync(join(root, 'package.json'), 'utf8')).scripts.dev.split(/\s+/);
const vite = spawn(process.execPath, [join(root, 'node_modules/vite/bin/vite.js'), ...script.slice(script.indexOf('vite') + 1)], {stdio: 'inherit', cwd: root});

const desktopBuild = fresh
  ? Promise.resolve(0)
  : run('cargo', ['build', '--no-default-features'], {cwd: join(root, 'src-tauri')});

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

const app = spawn(exe, [], {stdio: 'inherit', cwd: root});
const stop = () => { app.kill(); vite.kill(); };
for (const signal of ['SIGINT', 'SIGTERM']) process.on(signal, stop);
app.on('exit', code => { vite.kill(); process.exit(code ?? 0); });
