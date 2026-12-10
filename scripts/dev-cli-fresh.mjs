import {existsSync, readdirSync, readFileSync, statSync, writeFileSync} from 'node:fs';
import {join, resolve} from 'node:path';

// Starting the desktop in development must not pay for a CLI rebuild that would
// produce the same binary. Everything here exists to answer one question in a
// few milliseconds: is src-tauri/bin/development/sag.exe still the artifact of
// the sources currently on disk? Git subprocesses are avoided on purpose - each
// one costs more than this whole check on Windows.

const STAMP = 'src-tauri/bin/development/dev-cli-stamp.json';
const CRATES = ['cli', 'core', 'protocol', 'client'];
const SOURCE = /\.(rs|toml|lock)$/;
const SKIP_DIRS = new Set(['target', 'node_modules', '.git', 'bin']);

export function gitHead(root = process.cwd()) {
  try {
    const head = readFileSync(join(root, '.git/HEAD'), 'utf8').trim();
    if (!head.startsWith('ref: ')) return head;
    return readFileSync(join(root, '.git', head.slice(5)), 'utf8').trim();
  } catch {
    return '';
  }
}

export function crateSources(root = process.cwd()) {
  const files = [];
  for (const crate of CRATES) walk(join(root, crate), files);
  return files;
}

function walk(dir, files) {
  let entries;
  try { entries = readdirSync(dir, {withFileTypes: true}); } catch { return; }
  for (const entry of entries) {
    const path = join(dir, entry.name);
    if (entry.isDirectory()) {
      if (!SKIP_DIRS.has(entry.name)) walk(path, files);
    } else if (SOURCE.test(entry.name)) {
      files.push(path);
    }
  }
}

export function newestMtime(paths) {
  let newest = 0;
  for (const path of paths) {
    try { newest = Math.max(newest, statSync(path).mtimeMs); } catch {}
  }
  return newest;
}

export function devCliPaths(root = process.cwd()) {
  const development = resolve(root, 'src-tauri/bin/development');
  return {
    artifact: join(development, process.platform === 'win32' ? 'sag.exe' : 'sag'),
    qpdf: join(development, 'qpdf'),
    pdfium: join(development, 'pdfium'),
    stamp: resolve(root, STAMP),
  };
}

function payloadReady(paths) {
  const qpdfBinary = join(paths.qpdf, 'bin', process.platform === 'win32' ? 'qpdf.exe' : 'qpdf');
  const library = {win32: 'pdfium.dll', darwin: 'libpdfium.dylib'}[process.platform] || 'libpdfium.so';
  return existsSync(qpdfBinary) && existsSync(join(paths.qpdf, 'licenses')) && existsSync(join(paths.pdfium, library));
}

export function devCliState(root = process.cwd()) {
  const paths = devCliPaths(root);
  const newestSource = newestMtime(crateSources(root));
  const reason = (() => {
    if (!existsSync(paths.artifact)) return 'artifact missing';
    if (!payloadReady(paths)) return 'sidecar payload missing';
    if (!existsSync(paths.stamp)) return 'no stamp';
    let stamp;
    try { stamp = JSON.parse(readFileSync(paths.stamp, 'utf8')); } catch { return 'stamp unreadable'; }
    // A new commit is not a reason to rebuild: a checkout rewrites the mtime of
    // every file it touches, so real source changes surface as a newer source
    // below. Commits that only touch scripts or docs keep the artifact current.
    if (stamp.newestSource !== newestSource) return 'rust sources changed';
    if (statSync(paths.artifact).mtimeMs < newestSource) return 'artifact older than sources';
    return '';
  })();
  return {fresh: reason === '', reason, paths, newestSource};
}

export function writeDevCliStamp({root = process.cwd(), newestSource} = {}) {
  const paths = devCliPaths(root);
  const state = {head: gitHead(root), newestSource: newestSource ?? newestMtime(crateSources(root))};
  writeFileSync(paths.stamp, JSON.stringify(state, null, 2) + '\n');
  return state;
}
