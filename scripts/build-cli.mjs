import {spawnSync} from 'node:child_process';
import {copyFileSync, existsSync, mkdirSync, statSync, writeFileSync} from 'node:fs';
import {join, resolve} from 'node:path';
import {fileURLToPath} from 'node:url';
import {isPreparedQpdf, prepareQpdf} from './prepare-qpdf.mjs';
import {isPreparedPdfium, preparePdfium} from './prepare-pdfium.mjs';
import {buildWebAssets} from './build-web-assets.mjs';

// Cargo resolves an explicit target directory relative to the invocation cwd.
// Keep the existing standalone CLI location when no shared directory is set.
export function resolveCliTargetDir(root = process.cwd(), env = process.env) {
  return resolve(root, env.CARGO_TARGET_DIR || 'cli/target');
}

export function cliBuildPlan({debug = false, env = process.env, platform = process.platform, cwd = process.cwd()} = {}) {
  const target = debug ? undefined : env.TAURI_ENV_TARGET_TRIPLE;
  const windows = target ? target.includes('windows') : platform === 'win32';
  const name = windows ? 'sag.exe' : 'sag';
  const destination = resolve(cwd, debug ? 'src-tauri/bin/development' : 'src-tauri/bin');
  return {
    debug, target, windows, name, destination,
    source: join(resolveCliTargetDir(cwd, env), ...(target ? [target] : []), debug ? 'debug' : 'release', name),
    args: ['build', '--locked', ...(debug ? [] : ['--release']), '--manifest-path', 'cli/Cargo.toml', ...(target ? ['--target', target] : []), ...(env.SAG_CARGO_TIMINGS==='1'?['--timings']:[])],
  };
}

// The debug CLI is ~83 MB and a running dev session locks it: only replace the
// artifact when cargo actually produced something newer.
export function isCurrentArtifact(source, destination) {
  if (!existsSync(destination)) return false;
  const from = statSync(source);
  const to = statSync(destination);
  return from.size === to.size && to.mtimeMs >= from.mtimeMs;
}

export function buildCli({debug = false, env = process.env, platform = process.platform, cwd = process.cwd(), run = spawnSync} = {}) {
  const plan = cliBuildPlan({debug, env, platform, cwd});
  const build = run('cargo', plan.args, {stdio: 'inherit', cwd, env});
  if (build.status !== 0) return build.status ?? 1;
  mkdirSync(plan.destination, {recursive: true});
  const binary = join(plan.destination, plan.name);
  if (!isCurrentArtifact(plan.source, binary)) {
    try {
      copyFileSync(plan.source, binary);
    } catch (error) {
      if (error.code !== 'EBUSY' && error.code !== 'EPERM') throw error;
      process.stderr.write(`warning: ${binary} is busy (a dev session is running); keeping the existing binary\n`);
      return 0;
    }
  }
  if (platform === 'darwin' && !plan.windows) {
    const sign = run('codesign', ['--force', '--sign', env.APPLE_SIGNING_IDENTITY || '-', binary], {stdio: 'inherit', cwd, env});
    if (sign.status !== 0) return sign.status ?? 1;
  }
  if (!plan.target) {
    const identity = run(binary, ['--build-info'], {encoding: 'utf8', cwd, env});
    if (identity.status !== 0) throw new Error('Unable to verify SAG build identity');
    const metadata = JSON.parse(identity.stdout);
    if (metadata.channel !== (debug ? 'development' : 'release')) throw new Error('SAG artifact channel does not match the build');
    writeFileSync(join(plan.destination, 'build-identity.json'), JSON.stringify(metadata, null, 2) + '\n');
  }
  return 0;
}

if (process.argv[1] && resolve(process.argv[1]) === fileURLToPath(import.meta.url)) {
  const debug = process.argv.includes('--debug');
  // A prepared sidecar payload is reused as is: re-verifying it re-downloads on
  // checksum drift and re-extracts on every start, for bits that are already
  // installed next to the CLI binary.
  const qpdfDestination = resolve('src-tauri/bin', debug ? 'development/qpdf' : 'qpdf');
  if (!debug || !isPreparedQpdf(qpdfDestination)) await prepareQpdf(qpdfDestination);
  const pdfiumDestination = resolve('src-tauri/bin', debug ? 'development/pdfium' : 'pdfium');
  if (!debug || !isPreparedPdfium(pdfiumDestination)) {
    await preparePdfium(pdfiumDestination, debug ? `${process.arch}-${process.platform}` : undefined);
  }
  const env = {...process.env};
  // Development CLI builds skip the embedded web bundle: the desktop window is
  // served by vite, and toggling SAG_WEB_DIST forces sag-core to recompile on
  // every launch, invalidating the cache the desktop build then has to rebuild.
  if (!debug || env.SAG_CLI_WEB_ASSETS === '1') env.SAG_WEB_DIST = buildWebAssets();
  process.exitCode = buildCli({debug, env});
}
