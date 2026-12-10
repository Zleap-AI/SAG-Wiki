import {existsSync, readdirSync, statSync} from 'node:fs';
import {join} from 'node:path';

// The desktop dev start used to re-bundle the importer on every launch. The
// outputs only have to change when one of the inputs moved, and that is a
// directory walk, not a build.

const ROOTS = ['importer', 'third-party/obsidian-importer'];
// frame.html is a straight copy whose mtime says nothing about the bundle, so
// it is only required to exist; the two generated files carry the real answer.
const OUTPUTS = ['public/importer/frame.js', 'importer/generated-protobuf.js'];
const COPIES = ['public/importer/frame.html'];
const GENERATED = new Set(['importer/generated-protobuf.js']);

export function importerFresh(root = process.cwd()) {
  if (!OUTPUTS.every(path => existsSync(join(root, path)))) return false;
  if (!COPIES.every(path => existsSync(join(root, path)))) return false;
  const built = Math.min(...OUTPUTS.map(path => statSync(join(root, path)).mtimeMs));
  let newest = 0;
  for (const entry of ROOTS) newest = Math.max(newest, newestInput(join(root, entry), entry, newest));
  return newest > 0 && built > newest;
}

function newestInput(dir, relative, newest) {
  let entries;
  try { entries = readdirSync(dir, {withFileTypes: true}); } catch { return newest; }
  for (const entry of entries) {
    const path = join(dir, entry.name);
    const name = `${relative}/${entry.name}`;
    if (entry.isDirectory()) {
      newest = newestInput(path, name, newest);
    } else if (!GENERATED.has(name)) {
      newest = Math.max(newest, statSync(path).mtimeMs);
    }
  }
  return newest;
}
