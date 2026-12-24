// Run with node --test; kept outside Vitest's *.test.* discovery pattern.
import assert from 'node:assert/strict';
import {readFileSync, writeFileSync, mkdirSync, mkdtempSync, rmSync} from 'node:fs';
import {tmpdir} from 'node:os';
import {dirname, join} from 'node:path';
import {createHash} from 'node:crypto';
import {generateKeyPairSync} from 'node:crypto';
import test from 'node:test';
import {spawnSync} from 'node:child_process';
import {parse} from 'yaml';
import {verifyUpdate} from './verify-update.mjs';
import {targets, validateStagedArtifacts, validateEnvironment, validateVersions} from './release.mjs';
import {legacyDigest} from './package-updates.mjs';
import * as release from './release.mjs';

const fixture = new URL('../src-tauri/src/update-fixtures/', import.meta.url);
const payload = readFileSync(new URL('SAG-Test.app.tar.gz', fixture));
const publicKey = readFileSync(new URL('public.key', fixture), 'utf8').trim();
const signature = readFileSync(new URL('SAG-Test.app.tar.gz.sig', fixture), 'utf8').trim();

test('verifies the real Tauri signed-version fixture', () => {
  assert.equal(verifyUpdate(payload, signature, publicKey, '9.9.9'), '9.9.9');
});

test('rejects a corrupted package and a different announced version', () => {
  assert.throws(() => verifyUpdate(Buffer.concat([payload, Buffer.from('changed')]), signature, publicKey, '9.9.9'));
  assert.throws(() => verifyUpdate(payload, signature, publicKey, '0.1.9'), /version/i);
});

test('rejects wrong public keys even when the key ID is copied', () => {
  const lines = Buffer.from(publicKey, 'base64').toString().trim().split('\n');
  const record = Buffer.from(lines[1], 'base64');
  const {publicKey: other} = generateKeyPairSync('ed25519');
  other.export({format: 'der', type: 'spki'}).subarray(-32).copy(record, 10);
  lines[1] = record.toString('base64');
  const substituted = Buffer.from(lines.join('\n') + '\n').toString('base64');
  assert.throws(() => verifyUpdate(payload, signature, substituted, '9.9.9'), /signature/i);
});

test('authenticates trusted version comments and the global signature', () => {
  const lines = Buffer.from(signature, 'base64').toString().trim().split('\n');
  const changedComment = [...lines];
  changedComment[2] = changedComment[2].replace('version:9.9.9', 'version:0.1.9');
  assert.throws(() => verifyUpdate(payload, Buffer.from(changedComment.join('\n')).toString('base64'), publicKey, '0.1.9'), /signature/i);
  const global = Buffer.from(lines[3], 'base64');
  global[0] ^= 1;
  lines[3] = global.toString('base64');
  assert.throws(() => verifyUpdate(payload, Buffer.from(lines.join('\n')).toString('base64'), publicKey, '9.9.9'), /signature/i);
});

test('rejects malformed or missing signatures', () => {
  for (const invalid of ['', 'not-base64', Buffer.from('incomplete').toString('base64')]) {
    assert.throws(() => verifyUpdate(payload, invalid, publicKey, '9.9.9'));
  }
});

test('checks current manifests and preserves the published legacy manifest byte for byte', () => {
  assert.match(validateVersions(), /^\d+\.\d+\.\d+$/);
  const legacy = readFileSync(new URL('../config/updates/legacy-latest.json', import.meta.url));
  assert.equal(createHash('sha256').update(legacy).digest('hex'), legacyDigest);
  assert.equal(JSON.parse(legacy).version, '0.1.8');
});

for (const [label, newline] of [['LF', '\n'], ['CRLF', '\r\n']]) {
  test(`accepts consistent release versions with ${label} checkout line endings`, () => {
    const directory = mkdtempSync(join(tmpdir(), 'sag-version-checkout-'));
    const version = JSON.parse(readFileSync(new URL('../package.json', import.meta.url), 'utf8')).version;
    try {
      for (const name of ['package.json', 'package-lock.json', 'src-tauri/tauri.conf.json',
        'cli/Cargo.toml', 'cli/Cargo.lock', 'src-tauri/Cargo.toml', 'src-tauri/Cargo.lock']) {
        const destination = join(directory, name);
        mkdirSync(dirname(destination), {recursive: true});
        const source = readFileSync(new URL(`../${name}`, import.meta.url), 'utf8');
        writeFileSync(destination, source.replace(/\r?\n/g, newline));
      }
      assert.equal(validateVersions(directory), version);
    } finally {
      rmSync(directory, {recursive: true, force: true});
    }
  });
}

test('requires both platforms from one commit and detects tampered transfer artifacts', () => {
  const directory = mkdtempSync(join(tmpdir(), 'sag-release-'));
  const version = '0.1.9';
  const commit = 'a'.repeat(40);
  const bytes = Buffer.from('isolated artifact transfer fixture');
  const checksum = createHash('sha256').update(bytes).digest('hex');
  try {
    for (const platform of Object.keys(targets)) {
      const path = join(directory, platform);
      mkdirSync(path);
      const names = platform !== 'windows'
        ? [`SAG-Wiki-${version}-macOS-${platform === 'macos-intel' ? 'x86_64' : 'arm64'}.dmg`, `SAG-Wiki-${version}-macOS-${platform === 'macos-intel' ? 'x86_64' : 'arm64'}.app.tar.gz`]
        : [`SAG-Wiki-${version}-Windows-x64-setup.exe`];
      for (const name of names) writeFileSync(join(path, name), bytes);
      writeFileSync(join(path, 'metadata.json'), JSON.stringify({schema: 1, version, commit, platform, target: targets[platform], build_identity: {version, channel: 'release'}, files: Object.fromEntries(names.map(name => [name, checksum]))}));
    }
    assert.equal(Object.keys(validateStagedArtifacts(directory, version, commit)).length, 3);
    assert.throws(() => validateStagedArtifacts(directory, version, 'b'.repeat(40)), /same release commit/);
    const windows = join(directory, 'windows', `SAG-Wiki-${version}-Windows-x64-setup.exe`);
    writeFileSync(windows, 'corrupted after upload');
    assert.throws(() => validateStagedArtifacts(directory, version, commit), /checksum/);
    writeFileSync(windows, bytes);
    rmSync(join(directory, 'windows'), {recursive: true});
    assert.throws(() => validateStagedArtifacts(directory, version, commit));
  } finally {
    rmSync(directory, {recursive: true, force: true});
  }
});

test('requires unattended releases while preserving strict tag and admin restrictions', () => {
  const environment = {can_admins_bypass: false, deployment_branch_policy: {custom_branch_policies: true, protected_branches: false}, protection_rules: []};
  const policies = [{type: 'tag', name: 'v*'}];
  assert.doesNotThrow(() => validateEnvironment(environment, policies));
  assert.doesNotThrow(() => validateEnvironment({...environment, protection_rules: [{type: 'wait_timer', wait_timer: 0}, {type: 'required_reviewers', reviewers: []}]}, policies));
  assert.throws(() => validateEnvironment({...environment, can_admins_bypass: true}, policies), /bypass/);
  for (const rule of [{type: 'required_reviewers', reviewers: [{}]}, {type: 'wait_timer', wait_timer: 1}, {type: 'custom_protection'}]) {
    assert.throws(() => validateEnvironment({...environment, protection_rules: [rule]}, policies));
  }
  assert.throws(() => validateEnvironment(environment, [{type: 'branch', name: 'main'}]));
  assert.throws(() => validateEnvironment(environment, [...policies, {type: 'branch', name: '*'}]));
  assert.throws(() => validateEnvironment(environment, []));
});

test('accepts only notarized final macOS artifacts tied to the original tested payload', () => {
  const directory = mkdtempSync(join(tmpdir(), 'sag-apple-release-'));
  const version = '0.2.4';
  const commit = 'a'.repeat(40);
  const names = [`SAG-Wiki-${version}-macOS-arm64.dmg`, `SAG-Wiki-${version}-macOS-arm64.app.tar.gz`];
  const original = {schema: 1, version, commit, platform: 'macos', target: targets.macos,
    build_identity: {version, channel: 'release'}, files: Object.fromEntries(names.map(name => [name, 'b'.repeat(64)]))};
  const bytes = Buffer.from('final signed and stapled app fixture');
  const files = Object.fromEntries(names.map(name => [name, createHash('sha256').update(bytes).digest('hex')]));
  const signed = {...original, files, source_files: original.files, apple_signing: {
    team_id: 'ABCDEFGHIJ', app_notarization_id: '11111111-1111-4111-8111-111111111111',
    dmg_notarization_id: '22222222-2222-4222-8222-222222222222',
  }};
  const save = metadata => writeFileSync(join(directory, 'metadata.json'), JSON.stringify(metadata));
  try {
    for (const name of names) writeFileSync(join(directory, name), bytes);
    save(signed);
    assert.deepEqual(release.validateSignedMacOSArtifacts(directory, original), signed);
    for (const patch of [
      {apple_signing: undefined}, {apple_signing: {...signed.apple_signing, team_id: ''}},
      {apple_signing: {...signed.apple_signing, app_notarization_id: 'not-accepted'}},
      {source_files: files}, {commit: 'c'.repeat(40)},
      {build_identity: {...original.build_identity, channel: 'development'}},
    ]) {
      save({...signed, ...patch});
      assert.throws(() => release.validateSignedMacOSArtifacts(directory, original));
    }
    save(signed);
    writeFileSync(join(directory, names[0]), 'tampered after notarization');
    assert.throws(() => release.validateSignedMacOSArtifacts(directory, original), /checksum/);
  } finally { rmSync(directory, {recursive: true, force: true}); }
});

test('release staging locates both standalone and shared-target CLI artifacts', () => {
 const directory = join(tmpdir(), 'release checkout with spaces');
 for (const [platform, target] of Object.entries(targets)) {
  const name = platform === 'windows' ? 'sag.exe' : 'sag';
  assert.deepEqual(release.buildArtifactPaths({directory, platform, target, env:{}}), {
   bundle:join(directory, 'src-tauri/target', target, 'release/bundle'),
   cli:join(directory, 'cli/target', target, 'release', name),
  });
  for (const shared of ['src-tauri/target', join(tmpdir(), 'shared target with spaces')]) {
   const targetDir = shared.startsWith('/') || /^[A-Za-z]:/.test(shared) ? shared : join(directory, shared);
   assert.deepEqual(release.buildArtifactPaths({directory, platform, target, env:{CARGO_TARGET_DIR:shared}}), {
    bundle:join(targetDir, target, 'release/bundle'),
    cli:join(targetDir, target, 'release', name),
   });
  }
 }
});

test('includes a distinct native Intel Mac release target', () => { assert.equal(targets['macos-intel'], 'x86_64-apple-darwin'); });

test('desktop publication dispatches npm on main with the exact release tag and commit', () => {
  const desktop = parse(readFileSync(new URL('../.github/workflows/desktop-release.yml', import.meta.url), 'utf8'));
  const npm = parse(readFileSync(new URL('../.github/workflows/npm-cli-release.yml', import.meta.url), 'utf8'));
  const dispatch = desktop.jobs['dispatch-npm'];
  assert.equal(dispatch.needs, 'publish');
  assert.equal(dispatch.permissions.actions, 'write');
  assert.match(dispatch.steps[0].run, /gh workflow run npm-cli-release\.yml .*--ref main/);
  assert.match(dispatch.steps[0].run, /"tag=\$GITHUB_REF_NAME" .*"commit=\$GITHUB_SHA"/);
  assert.deepEqual(Object.keys(npm.on), ['workflow_dispatch']);
  assert.deepEqual(Object.keys(npm.on.workflow_dispatch.inputs).sort(), ['commit', 'tag']);
  assert.match(npm.jobs.source.if, /github\.ref == 'refs\/heads\/main'/);
});

test('npm verification can retry independently through a delayed latest update', {skip: process.platform === 'win32'}, () => {
  const {jobs} = parse(readFileSync(new URL('../.github/workflows/npm-cli-release.yml', import.meta.url), 'utf8'));
  assert.deepEqual(jobs.verify.needs, ['source', 'publish']);
  const script = jobs.verify.steps[0].run;
  assert.doesNotMatch(script, /npm publish/);
  const verify = (delay, digest) => spawnSync('bash', ['-eo', 'pipefail', '-c', `
    VERSION=1.1.1
    INTEGRITY=sha512-expected
    SECONDS=0
    sleep() { SECONDS=$((SECONDS + $1)); }
    npm() {
      [[ "$1 $2" == "view @zleap-ai/sag@latest" ]] || exit 2
      if (( SECONDS < 15 )); then return 1
      elif (( SECONDS < ${delay} )); then echo '{"version":"1.1.0","dist.integrity":"sha512-old"}'
      else echo '{"version":"1.1.1","dist.integrity":"${digest}"}'
      fi
    }
    ${script}
  `], {encoding: 'utf8', timeout: 10000});
  // 1.1.1 became public 386 seconds after npm accepted the upload.
  const delayed = verify(386, 'sha512-expected');
  assert.equal(delayed.status, 0, delayed.stderr);
  const mismatch = verify(15, 'sha512-different');
  assert.equal(mismatch.status, 1);
  assert.match(mismatch.stdout, /integrity mismatch/i);
  const timeout = verify(3600, 'sha512-expected');
  assert.equal(timeout.status, 1);
  assert.match(timeout.stdout, /timed out/i);
});
