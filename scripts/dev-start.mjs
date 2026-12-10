import {spawn} from 'node:child_process';
import {readFileSync} from 'node:fs';
import {join} from 'node:path';
import {devCliState, writeDevCliStamp} from './dev-cli-fresh.mjs';
import {importerFresh} from './importer-fresh.mjs';

// Single entry point for the desktop dev start. npm is bypassed on purpose: on
// Windows every npm/node spawn costs a few hundred milliseconds, and the launch
// path used to spend three of them on layers that only decide "nothing changed".

const root = process.cwd();
const started = Date.now();

function run(command, args) {
  return new Promise(done => {
    const child = spawn(command, args, {stdio: 'inherit', cwd: root});
    child.on('exit', (code, signal) => done(code ?? (signal ? 1 : 0)));
  });
}

const {fresh, reason, newestSource} = devCliState(root);
if (!fresh) {
  console.log(`dev CLI: ${reason}; rebuilding`);
  const code = await run(process.execPath, ['scripts/build-cli.mjs', '--debug']);
  if (code !== 0) process.exit(code);
  writeDevCliStamp({root, newestSource});
}
const cliDone = Date.now() - started;

if (!importerFresh(root)) {
  const code = await run(process.execPath, ['scripts/build-importer.mjs']);
  if (code !== 0) process.exit(code);
}
console.log(`dev prepare: cli ${cliDone} ms, importer ${Date.now() - started} ms`);

// Start vite with the arguments `npm run dev` would have used, with no npm in
// between; the dev script stays the single source of truth for the flags.
const script = JSON.parse(readFileSync(join(root, 'package.json'), 'utf8')).scripts.dev.split(/\s+/);
const args = script.slice(script.indexOf('vite') + 1);
const vite = spawn(process.execPath, [join(root, 'node_modules/vite/bin/vite.js'), ...args], {stdio: 'inherit', cwd: root});
for (const signal of ['SIGINT', 'SIGTERM']) process.on(signal, () => vite.kill(signal));
vite.on('exit', (code, signal) => process.exit(code ?? (signal ? 1 : 0)));
