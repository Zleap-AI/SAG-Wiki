import test from 'node:test';
import assert from 'node:assert/strict';
import {mkdirSync, writeFileSync, utimesSync, rmSync} from 'node:fs';
import {mkdtempSync} from 'node:fs';
import {tmpdir} from 'node:os';
import {join} from 'node:path';
import {devCliState, writeDevCliStamp, gitHead} from './dev-cli-fresh.mjs';
import {importerFresh} from './importer-fresh.mjs';

const HEAD = 'a'.repeat(40);
const WINDOWS = process.platform === 'win32';
const CLI_NAME = WINDOWS ? 'sag.exe' : 'sag';
const QPDF_NAME = WINDOWS ? 'qpdf.exe' : 'qpdf';
const PDFIUM_NAME = WINDOWS ? 'pdfium.dll' : process.platform === 'darwin' ? 'libpdfium.dylib' : 'libpdfium.so';
const MARKER = 'src-tauri/bin/development/dev-cli-stamp.json';
const OLD = new Date('2024-01-01T00:00:00Z');
const NEW = new Date('2024-06-01T00:00:00Z');

function at(path, mtime) {
  utimesSync(path, mtime, mtime);
}

function touch(path, mtime = NEW, content = '') {
  mkdirSync(join(path, '..'), {recursive: true});
  writeFileSync(path, content);
  at(path, mtime);
}

function fixture(t) {
  const root = mkdtempSync(join(tmpdir(), 'sag-dev-'));
  t.after(() => rmSync(root, {recursive: true, force: true}));
  mkdirSync(join(root, '.git/refs/heads'), {recursive: true});
  writeFileSync(join(root, '.git/HEAD'), 'ref: refs/heads/main\n');
  writeFileSync(join(root, '.git/refs/heads/main'), HEAD + '\n');
  touch(join(root, 'cli/src/main.rs'), OLD);
  touch(join(root, 'core/src/lib.rs'), OLD);
  return root;
}

function withArtifact(root, mtime = NEW) {
  const development = join(root, 'src-tauri/bin/development');
  touch(join(development, CLI_NAME), mtime);
  touch(join(development, 'qpdf/bin', QPDF_NAME), OLD);
  touch(join(development, 'qpdf/licenses/LICENSE'), OLD);
  touch(join(development, 'pdfium', PDFIUM_NAME), OLD);
  return development;
}

test('gitHead reads the branch ref without spawning git', t => {
  const root = fixture(t);
  assert.equal(gitHead(root), HEAD);
  writeFileSync(join(root, '.git/HEAD'), 'b'.repeat(40) + '\n');
  assert.equal(gitHead(root), 'b'.repeat(40));
});

test('a prepared artifact with a matching stamp and no newer source is fresh', t => {
  const root = fixture(t);
  withArtifact(root);
  writeDevCliStamp({root});
  const state = devCliState(root);
  assert.equal(state.fresh, true, state.reason);
});

test('the artifact is stale when a crate source is newer than it', t => {
  const root = fixture(t);
  withArtifact(root);
  writeDevCliStamp({root});
  touch(join(root, 'core/src/retrieval.rs'), new Date('2024-07-01T00:00:00Z'));
  assert.equal(devCliState(root).reason, 'rust sources changed');
});

test('a new commit alone keeps the artifact and a missing payload does not', t => {
  const root = fixture(t);
  withArtifact(root);
  writeDevCliStamp({root});
  writeFileSync(join(root, '.git/refs/heads/main'), 'c'.repeat(40) + '\n');
  assert.equal(devCliState(root).fresh, true, 'a commit that touches no crate source must not rebuild');

  const other = fixture(t);
  withArtifact(other);
  rmSync(join(other, 'src-tauri/bin/development/pdfium', PDFIUM_NAME));
  assert.equal(devCliState(other).reason, 'sidecar payload missing');
});

test('an untracked-but-present artifact without a stamp rebuilds once', t => {
  const root = fixture(t);
  withArtifact(root);
  assert.equal(devCliState(root).reason, 'no stamp');
});

test('the importer bundle is skipped only while its outputs are newer than its inputs', t => {
  const root = mkdtempSync(join(tmpdir(), 'sag-importer-'));
  t.after(() => rmSync(root, {recursive: true, force: true}));
  touch(join(root, 'importer/frame.ts'), OLD);
  touch(join(root, 'third-party/obsidian-importer/src/formats/apple-notes/descriptor.ts'), OLD);
  assert.equal(importerFresh(root), false);
  touch(join(root, 'importer/generated-protobuf.js'), NEW);
  touch(join(root, 'public/importer/frame.js'), NEW);
  touch(join(root, 'public/importer/frame.html'), OLD);
  assert.equal(importerFresh(root), true);
  touch(join(root, 'importer/frame.ts'), new Date('2024-08-01T00:00:00Z'));
  assert.equal(importerFresh(root), false);
});
