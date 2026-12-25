// Assemble the portable zip (same layout as the installed directory) from a finished Windows build.
// Docs: docs/FORK-RELEASE.md
import assert from 'node:assert/strict';
import {cpSync, existsSync, mkdirSync, readFileSync, rmSync} from 'node:fs';
import {spawnSync} from 'node:child_process';
import {join, resolve} from 'node:path';

const root = resolve(import.meta.dirname, '..');
const version = JSON.parse(readFileSync(join(root, 'package.json'), 'utf8')).version;
const exe = join(root, 'src-tauri', 'target', 'release', 'sag-desktop.exe');
assert.ok(existsSync(exe), `缺少打包产物 ${exe}，先运行 npm run tauri -- build --no-bundle --config src-tauri/tauri.windows.conf.json`);
const conf = JSON.parse(readFileSync(join(root, 'src-tauri', 'tauri.windows.conf.json'), 'utf8'));
const staging = join(root, 'releases', version, 'portable');
rmSync(staging, {recursive: true, force: true});
mkdirSync(staging, {recursive: true});
cpSync(exe, join(staging, 'SAG Wiki.exe'));
for (const [source, destination] of Object.entries(conf.bundle.resources)) {
  const from = join(root, 'src-tauri', source);
  assert.ok(existsSync(from), `缺少资源文件 ${source}`);
  const to = join(staging, destination);
  mkdirSync(join(to, '..'), {recursive: true});
  cpSync(from, to, {recursive: true});
}
const zip = join(root, 'releases', version, `SAG-Wiki-${version}-Windows-x64-portable.zip`);
rmSync(zip, {force: true});
const result = spawnSync('powershell', ['-NoProfile', '-Command', `Compress-Archive -Path '${join(staging, '*')}' -DestinationPath '${zip}' -Force`], {stdio: 'inherit'});
assert.equal(result.status, 0, 'Compress-Archive failed');
console.log(zip);
