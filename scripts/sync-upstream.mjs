import {execFileSync} from 'node:child_process';
import {appendFileSync, unlinkSync, writeFileSync} from 'node:fs';
import {resolve} from 'node:path';

// Weekly silent upstream sync: fast-forward main from up-proxy, then rebase a clean dev onto it.
const root = process.cwd();
const logFile = resolve(root, '.git/sync-upstream.log');
const env = {...process.env, GIT_TERMINAL_PROMPT: '0'};
const git = (args) => execFileSync('git', args, {cwd: root, env, encoding: 'utf8', timeout: 120000, stdio: ['ignore', 'pipe', 'pipe']}).trim();
const log = (msg) => appendFileSync(logFile, `[${new Date().toISOString()}] ${msg}\n`);
const marker = resolve(root, '.git/upstream-sync.json');
const writeMarker = (reason) => writeFileSync(marker, JSON.stringify({time: new Date().toISOString(), reason, command: 'git rebase main'}, null, 2));
const clearMarker = () => { try { unlinkSync(marker); } catch {} };

try {
  log('start');
  git(['fetch', 'up-proxy', 'main']);
  const branch = git(['rev-parse', '--abbrev-ref', 'HEAD']);
  if (branch === 'main') git(['merge', '--ff-only', 'up-proxy/main']);
  else git(['branch', '-f', 'main', 'up-proxy/main']);
  const dirty = git(['status', '--porcelain', '-uno']);
  if (branch === 'dev' && !dirty) {
    try {
      git(['rebase', 'main']);
      log('rebased dev onto main');
    } catch (e) {
      try { git(['rebase', '--abort']); } catch {}
      const reason = String(e.stderr || e.message).slice(0, 300);
      log('rebase conflict, dev rolled back: ' + reason);
      writeMarker(reason);
    }
  } else if (branch === 'dev') {
    log('dev dirty, skipped rebase');
  }
  clearMarker();
  log('ok main=' + git(['log', '-1', '--format=%h %s', 'main']));
} catch (e) {
  const reason = String(e.stderr || e.message).slice(0, 300);
  log('error: ' + reason);
  writeMarker(reason);
  process.exitCode = 1;
}
