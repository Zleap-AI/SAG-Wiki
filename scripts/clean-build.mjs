#!/usr/bin/env node
// Remove regenerable build artifacts from this repository to reclaim disk space.
// Usage: npm run clean            (or: node scripts/clean-build.mjs [--dry-run] [--keep-node-modules] [--root <dir>])
import { lstat, readdir, rm } from 'node:fs/promises';
import { existsSync } from 'node:fs';
import { dirname, join, relative, resolve, sep } from 'node:path';
import { fileURLToPath } from 'node:url';

const scriptRoot = resolve(dirname(fileURLToPath(import.meta.url)), '..');
const args = process.argv.slice(2);
const flag = name => args.includes(name);
function option(name) {
  const index = args.indexOf(name);
  return index >= 0 ? args[index + 1] : undefined;
}
if (flag('--help') || flag('-h')) {
  console.log(`用法：node scripts/clean-build.mjs [选项]

清理可重新生成的编译产物和缓存（Rust target 目录、node_modules、前端与文档站构建输出、
浏览器扩展构建输出、生成的 importer 文件、src-tauri/bin 下的内置 CLI 等）。

选项：
  --dry-run              只列出将清理的目录和大小，不删除任何文件
  --keep-node-modules    保留各 node_modules，清理后无需重新 npm ci
  --root <目录>          指定要清理的仓库根目录，默认为当前仓库
  -h, --help             显示本帮助`);
  process.exit(0);
}

const root = resolve(option('--root') ?? scriptRoot);
const dryRun = flag('--dry-run');
const keepNodeModules = flag('--keep-node-modules');

const RUST_TARGETS = ['target', 'core/target', 'cli/target', 'src-tauri/target', 'protocol/target', 'client/target'];
const BUILD_OUTPUTS = [
  'dist', 'dist-web', 'dist-bench', 'dist-docs', 'docs/dist',
  'docs-site/.next', 'docs-site/.source', 'docs-site/qa', 'docs-site/public/docs-version.json',
  'browser-extension/dist', 'browser-extension/build', 'src-tauri/clipper', 'src-tauri/gen',
  'src-tauri/bin', 'public/importer', 'importer/generated-protobuf.js', 'importer/schema.json',
  'releases', 'release-artifacts', 'release-compile', 'signed-release-artifacts',
  '.cache', '.ruff_cache', 'qa',
];
const NODE_MODULES = ['node_modules', 'docs-site/node_modules', 'browser-extension/node_modules'];

async function findPythonCaches(dir, found = []) {
  let entries;
  try { entries = await readdir(dir, { withFileTypes: true }); } catch { return found; }
  for (const entry of entries) {
    if (!entry.isDirectory()) continue;
    if (['node_modules', 'target', '.git', 'dist', 'dist-web'].includes(entry.name)) continue;
    const path = join(dir, entry.name);
    if (entry.name === '__pycache__') { found.push(relative(root, path)); continue; }
    await findPythonCaches(path, found);
  }
  return found;
}

async function measure(path) {
  let info;
  try { info = await lstat(path); } catch { return 0; }
  if (!info.isDirectory() || info.isSymbolicLink()) return info.size;
  let total = info.size;
  for (const entry of await readdir(path, { withFileTypes: true }).catch(() => [])) {
    total += await measure(join(path, entry.name));
  }
  return total;
}

function human(bytes) {
  if (bytes < 1024) return `${bytes} B`;
  const units = ['KB', 'MB', 'GB', 'TB'];
  let value = bytes;
  let unit = -1;
  do { value /= 1024; unit++; } while (value >= 1024 && unit < units.length - 1);
  return `${value.toFixed(value >= 100 ? 0 : 1)} ${units[unit]}`;
}

const display = path => path.split(sep).join('/');
const targets = [...RUST_TARGETS, ...BUILD_OUTPUTS, ...(keepNodeModules ? [] : NODE_MODULES), ...(await findPythonCaches(root))];
const seen = new Set();
const rows = [];
const failures = [];
let totalBytes = 0;
let freedBytes = 0;
let keptNodeModules = false;

for (const rel of targets) {
  const absolute = resolve(root, rel);
  if (absolute !== root && !absolute.startsWith(root + sep)) continue;
  if (seen.has(absolute)) continue;
  seen.add(absolute);
  if (!existsSync(absolute)) continue;
  const size = await measure(absolute);
  totalBytes += size;
  const name = display(rel);
  if (dryRun) {
    rows.push({ name, size, status: '可删除' });
    continue;
  }
  try {
    await rm(absolute, { recursive: true, force: true, maxRetries: 3, retryDelay: 200 });
    freedBytes += size;
    rows.push({ name, size, status: '已删除' });
  } catch (error) {
    rows.push({ name, size, status: '失败' });
    failures.push({ name, error });
  }
}
if (keepNodeModules) keptNodeModules = true;

rows.sort((left, right) => right.size - left.size);
for (const row of rows) {
  console.log(`${row.status}  ${human(row.size).padStart(9)}  ${row.name}`);
}

if (dryRun) {
  console.log(`\n共 ${rows.length} 项，可释放约 ${human(totalBytes)}（--dry-run，未删除任何文件）`);
} else if (!rows.length) {
  console.log('没有找到需要清理的编译产物。');
} else {
  console.log(`\n已清理 ${rows.length - failures.length} 项，释放约 ${human(freedBytes)}（清理前共 ${human(totalBytes)}）`);
  if (keptNodeModules) console.log('已按 --keep-node-modules 保留 node_modules。');
  if (failures.length) {
    console.error(`\n${failures.length} 项删除失败（文件可能被运行中的程序占用）：`);
    for (const failure of failures) console.error(`  ${failure.name}: ${failure.error.message}`);
    console.error('请先退出 SAG Wiki、运行 sag service stop 并结束 npm run tauri dev 后重试。');
    process.exitCode = 1;
  } else if (rows.some(row => row.name === 'node_modules' || row.name.endsWith('/target'))) {
    console.log('重新开始开发：npm ci（如已删除 node_modules），然后 npm run tauri dev 或 npm run build:cli:dev。');
  }
}
