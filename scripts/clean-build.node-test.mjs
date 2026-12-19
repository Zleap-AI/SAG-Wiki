// Run with node --test; covers scripts/clean-build.mjs.
import { test } from 'node:test';
import assert from 'node:assert/strict';
import { execFileSync } from 'node:child_process';
import { existsSync, mkdirSync, mkdtempSync, rmSync, writeFileSync } from 'node:fs';
import { tmpdir } from 'node:os';
import { dirname, join } from 'node:path';
import { fileURLToPath } from 'node:url';

const script = join(dirname(fileURLToPath(import.meta.url)), 'clean-build.mjs');
const run = (...args) => execFileSync(process.execPath, [script, ...args], { encoding: 'utf8' });

function fixture() {
  const root = mkdtempSync(join(tmpdir(), 'sag-clean-'));
  const files = [
    'core/target/debug/sag_core.bin', 'src-tauri/target/debug/app.exe', 'cli/target/debug/sag.exe',
    'node_modules/pkg/index.js', 'docs-site/node_modules/pkg/index.js', 'docs-site/.next/cache/data.bin',
    'dist/index.js', 'src-tauri/bin/development/sag.exe', 'public/importer/frame.js', 'scripts/__pycache__/x.pyc',
    'src/App.svelte', 'core/src/transfer.rs', 'scripts/clean-build.mjs', 'package.json',
  ];
  for (const file of files) {
    const path = join(root, file);
    mkdirSync(dirname(path), { recursive: true });
    writeFileSync(path, file.endsWith('.svelte') || file.endsWith('.rs') || file.endsWith('.json') ? 'source' : 'x'.repeat(64));
  }
  return root;
}
const exists = (root, file) => existsSync(join(root, file));

test('--dry-run lists artifacts and their size without deleting anything', () => {
  const root = fixture();
  try {
    const output = run('--root', root, '--dry-run');
    assert.match(output, /core\/target/);
    assert.match(output, /node_modules/);
    assert.match(output, /可释放约/);
    for (const file of ['core/target/debug/sag_core.bin', 'node_modules/pkg/index.js', 'src/App.svelte', 'scripts/__pycache__/x.pyc']) {
      assert.equal(exists(root, file), true, file);
    }
  } finally { rmSync(root, { recursive: true, force: true }); }
});

test('removes generated artifacts and caches while keeping source files', () => {
  const root = fixture();
  try {
    const output = run('--root', root);
    assert.match(output, /已清理/);
    for (const file of [
      'core/target/debug/sag_core.bin', 'src-tauri/target/debug/app.exe', 'cli/target/debug/sag.exe',
      'node_modules/pkg/index.js', 'docs-site/node_modules/pkg/index.js', 'docs-site/.next/cache/data.bin',
      'dist/index.js', 'src-tauri/bin/development/sag.exe', 'public/importer/frame.js', 'scripts/__pycache__/x.pyc',
    ]) assert.equal(exists(root, file), false, file);
    for (const file of ['src/App.svelte', 'core/src/transfer.rs', 'scripts/clean-build.mjs', 'package.json']) {
      assert.equal(exists(root, file), true, file);
    }
  } finally { rmSync(root, { recursive: true, force: true }); }
});

test('--keep-node-modules keeps dependency folders for a quick restart', () => {
  const root = fixture();
  try {
    const output = run('--root', root, '--keep-node-modules');
    assert.match(output, /保留 node_modules/);
    assert.equal(exists(root, 'node_modules/pkg/index.js'), true);
    assert.equal(exists(root, 'docs-site/node_modules/pkg/index.js'), true);
    assert.equal(exists(root, 'core/target/debug/sag_core.bin'), false);
  } finally { rmSync(root, { recursive: true, force: true }); }
});

test('reports nothing to clean when artifacts are already gone', () => {
  const root = mkdtempSync(join(tmpdir(), 'sag-clean-'));
  try {
    mkdirSync(join(root, 'src'), { recursive: true });
    writeFileSync(join(root, 'src/main.rs'), 'fn main(){}');
    const output = run('--root', root);
    assert.match(output, /没有找到需要清理的编译产物/);
    assert.equal(exists(root, 'src/main.rs'), true);
  } finally { rmSync(root, { recursive: true, force: true }); }
});
