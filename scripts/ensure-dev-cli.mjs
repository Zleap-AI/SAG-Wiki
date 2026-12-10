import {spawnSync} from 'node:child_process';
import {devCliState, writeDevCliStamp} from './dev-cli-fresh.mjs';

// beforeDevCommand entry point: reuse the development CLI whenever it already
// matches the sources, and only fall back to the full build (cargo, QPDF, PDFium,
// 83 MB artifact copy) when it does not.
if (process.argv.includes('--check')) {
  const state = devCliState();
  console.log(state.fresh ? 'dev CLI up to date' : `dev CLI stale: ${state.reason}`);
  process.exit(0);
}

const started = Date.now();
const {fresh, reason, newestSource} = devCliState();
if (fresh) {
  console.log(`dev CLI up to date (${Date.now() - started} ms)`);
} else {
  console.log(`dev CLI: ${reason}; rebuilding`);
  const build = spawnSync(process.execPath, ['scripts/build-cli.mjs', '--debug'], {stdio: 'inherit'});
  if (build.status !== 0) process.exit(build.status ?? 1);
  writeDevCliStamp({newestSource});
  console.log(`dev CLI rebuilt in ${Date.now() - started} ms`);
}
