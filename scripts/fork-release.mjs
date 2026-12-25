// Fork release: sign the built installer, write latest-v2.json and publish a GitHub release.
// Docs: docs/FORK-RELEASE.md
import assert from 'node:assert/strict';
import {existsSync, readFileSync, readdirSync} from 'node:fs';
import {execFileSync} from 'node:child_process';
import {homedir} from 'node:os';
import {join, resolve} from 'node:path';
import {parseArgs} from 'node:util';
import {packageUpdates} from './package-updates.mjs';

const root = resolve(import.meta.dirname, '..');
const repo = process.env.UPDATE_REPO || 'Yourstandby/SAG-Wiki';
const {values} = parseArgs({options: {
 version: {type: 'string'}, exe: {type: 'string'}, 'portable-zip': {type: 'string'}, macos: {type: 'string'}, macosIntel: {type: 'string'}, notes: {type: 'string'}, 'dry-run': {type: 'boolean'},
}});
const windows = values['portable-zip'] ?? values.exe;
assert.ok(windows, 'usage: node scripts/fork-release.mjs --portable-zip <portable.zip> [--exe <NSIS setup.exe>] [--version x.y.z] [--notes notes.md]');
const version = values.version ?? JSON.parse(readFileSync(join(root, 'package.json'), 'utf8')).version;
const keyPath = process.env.TAURI_SIGNING_PRIVATE_KEY && existsSync(process.env.TAURI_SIGNING_PRIVATE_KEY)
 ? process.env.TAURI_SIGNING_PRIVATE_KEY
 : join(homedir(), '.tauri', 'sag-wiki-fork.key');
assert.ok(existsSync(keyPath), `Signing key not found: ${keyPath}`);
process.env.TAURI_SIGNING_PRIVATE_KEY = keyPath;
const output = join(root, 'releases', version, 'updates');
packageUpdates({version, windows, macos: values.macos, macosIntel: values.macosIntel, notes: values.notes ? readFileSync(resolve(values.notes), 'utf8') : '', output, repo});
const assets = readdirSync(output).map(name => join(output, name));
assert.ok(assets.some(file => file.endsWith('latest-v2.json')), 'latest-v2.json missing');
if (values['dry-run']) { console.log(JSON.stringify({version, repo, output, assets}, null, 2)); process.exit(0); }
const tag = `v${version}`;
const exists = (() => { try { execFileSync('gh', ['release', 'view', tag, '--repo', repo], {stdio: 'ignore'}); return true; } catch { return false; } })();
const args = exists
 ? ['release', 'upload', tag, ...assets, '--repo', repo, '--clobber']
 : ['release', 'create', tag, ...assets, '--repo', repo, '--title', tag, '--notes', values.notes ? readFileSync(resolve(values.notes), 'utf8') : `Fork release ${version}`, '--latest', '--target', execFileSync('git', ['rev-parse', 'HEAD'], {encoding: 'utf8'}).trim()];
execFileSync('gh', args, {stdio: 'inherit'});
console.log(`Published ${tag} to ${repo} (${assets.length} assets)`);
