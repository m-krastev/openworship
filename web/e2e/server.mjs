// Starts OpenWorship (the cargo debug build) for the end-to-end tests, on a fresh synthetic data
// folder in the temp dir, and removes that folder when it stops. Playwright runs this as its
// webServer and stops it when the tests are done.
//
//   node e2e/server.mjs            (port 4404, or OW_E2E_PORT)
//
// Never the real OpenLP folder: the data comes from e2e/fixture/build.mjs. OpenLP's own settings
// (Planning Center credentials) are switched off, the app data (login, backups) goes to the temp
// folder too, and the projector window is never opened.
import { spawn, spawnSync } from 'node:child_process';
import { createHash } from 'node:crypto';
import fs from 'node:fs';
import http from 'node:http';
import net from 'node:net';
import os from 'node:os';
import path from 'node:path';
import { fileURLToPath } from 'node:url';
import { buildFixture } from './fixture/build.mjs';

const here = path.dirname(fileURLToPath(import.meta.url));
const repo = path.resolve(here, '..', '..');
const port = process.env.OW_E2E_PORT || '4404';
const exe = path.join(repo, 'target', 'debug', process.platform === 'win32' ? 'openworship.exe' : 'openworship');

if (!process.env.OW_E2E_SKIP_CARGO) {
  const r = spawnSync('cargo', ['build', '--quiet'], { cwd: repo, stdio: 'inherit' });
  if (r.status !== 0) process.exit(r.status ?? 1);
}
if (!fs.existsSync(path.join(repo, 'web', 'dist', 'index.html'))) {
  console.error('web/dist is missing: run `npm run build` first (npm run test:e2e does).');
  process.exit(1);
}

const root = fs.mkdtempSync(path.join(os.tmpdir(), 'ow-e2e-'));
const data = buildFixture(path.join(root, 'Data'));
const appData = path.join(root, 'app');
fs.mkdirSync(appData);
fs.mkdirSync(path.join(root, 'home'));
fs.mkdirSync(path.join(root, 'tmp'));
// Where the tests can find the folder (to check files the server wrote); the tests keep the
// starting settings next to it.
fs.writeFileSync(path.join(here, '.data-dir'), data);
fs.rmSync(path.join(here, '.baseline.json'), { force: true });

const env = { ...process.env };
for (const k of ['PCO_APP_ID', 'PCO_SECRET', 'PCO_BASE_URL', 'OPENWORSHIP_DATA_DIR', 'OPENWORSHIP_PORT']) delete env[k];
Object.assign(env, {
  OPENWORSHIP_APP_DATA_DIR: appData,
  // The caches (scaled pictures, pages, thumbnails) go to the temp folder as well.
  HOME: path.join(root, 'home'),
  // And the browsers' profiles: they have the same names for every OpenWorship on this computer.
  TMPDIR: path.join(root, 'tmp'),
  XDG_CACHE_HOME: path.join(root, 'home', '.cache'),
  OPENWORSHIP_OPENLP_SETTINGS: 'off',
  // File > Open: what the system's file dialog "answers" (helpers.js, pickFile).
  OPENWORSHIP_TEST_PICKER: path.join(root, 'pick.txt'),
  OPENWORSHIP_DISPLAY_BROWSER: process.platform === 'win32' ? 'cmd /c rem' : path.join(root, 'browser.sh'),
  RUST_LOG: env.RUST_LOG || 'warn'
});

// The projector's browser never opens a window here: it notes its process id and arguments
// (web-pages.spec.js) and ends, or, for a web page over the slides, stays until it is closed. With
// a program named in real-browser.txt (web-control.spec.js) that one opens the page, without a window.
fs.writeFileSync(
  path.join(root, 'browser.sh'),
  `#!/bin/sh\necho "$$ $*" >> "${root}/browser.log"\ncase "$1" in --app=http://127.0.0.1:${port}/*) exit 0;; esac\nreal="${root}/real-browser.txt"\n[ -s "$real" ] && exec "$(cat "$real")" --headless=new --use-mock-keychain "$@"\nexec sleep 300\n`,
  { mode: 0o755 }
);

// mpv without a picture or sound, so the tests never open a window over someone's screen:
// OW_E2E_MPV, or the package's copy. Without either the player tests are skipped.
// The stand-in then answers --version and nothing else: one that fails that too would be passed
// over for an mpv installed on this computer, with its window and sound (src/mpv.rs, find_mpv).
const mpv = [
  process.env.OW_E2E_MPV,
  path.join(repo, 'dist', 'openworship-darwin-arm64', 'mpv.app', 'Contents', 'MacOS', 'mpv'),
  '/usr/bin/mpv'
].find((p) => p && fs.existsSync(p));
env.OPENWORSHIP_MPV = path.join(root, 'mpv.sh');
fs.writeFileSync(
  env.OPENWORSHIP_MPV,
  // One that writes a video's thumbnail to a file has no window or sound of its own.
  mpv ? `#!/bin/sh\ncase " $* " in *" --vo=image "*) exec "${mpv}" "$@";; esac\ncase " $* " in *" --sub-font=ends-in-a-service "*" --input-ipc-server="*) exit 1;; esac\nexec "${mpv}" "$@" --no-config --vo=null --ao=null\n` : '#!/bin/sh\n[ "$1" = --version ]\n',
  { mode: 0o755 }
);

// LibreOffice's stand-in: the PDF a test put next to its presentation ("talk.odp.pdf").
env.OPENWORSHIP_SOFFICE = path.join(root, 'soffice.sh');
fs.writeFileSync(
  env.OPENWORSHIP_SOFFICE,
  '#!/bin/sh\nfor a; do doc=$a; done\nwhile [ $# -gt 0 ]; do [ "$1" = --outdir ] && out=$2; shift; done\nname=$(basename "$doc")\ncp "$doc.pdf" "$out/${name%.*}.pdf"\n',
  { mode: 0o755 }
);

// Planning Center: the mock (scripts/pco_mock.py, app id "mock-app", secret "mock-secret"), so
// nothing the tests do can reach the real Planning Center.
// A free port picked by the system: other test servers on this computer use the ports near 4404.
const pcoPort = await new Promise((resolve) => {
  const srv = net.createServer().listen(0, '127.0.0.1', () => {
    const p = srv.address().port;
    srv.close(() => resolve(String(p)));
  });
});
const pco = spawn('python3', ['-I', path.join(repo, 'scripts', 'pco_mock.py'), pcoPort], { stdio: 'ignore' });
env.PCO_BASE_URL = `http://127.0.0.1:${pcoPort}/services/v2`;
process.on('exit', () => pco.kill());

// GitHub's "latest release" (src/updates.rs), so no test asks the real one: it answers with what
// release.json holds ({ status, body }; helpers.js, githubRelease), else 404, and notes each request.
const github = http.createServer((req, res) => {
  fs.appendFileSync(path.join(root, 'release-requests.jsonl'), `${JSON.stringify({ url: req.url, headers: req.headers })}\n`);
  let answer = { status: 404, body: '{}' };
  try { answer = JSON.parse(fs.readFileSync(path.join(root, 'release.json'), 'utf8')); } catch {}
  res.writeHead(answer.status, { 'Content-Type': 'application/json' }).end(answer.body);
});
await new Promise((resolve) => github.listen(0, '127.0.0.1', resolve));
env.OPENWORSHIP_UPDATES_URL = `http://127.0.0.1:${github.address().port}/latest`;

// yt-dlp (src/youtube): a stand-in that "downloads" a test picture and tone (scripts/ytdlp_mock.py),
// and a GitHub that has it, with a runtime, so no test asks the real ones. There is none on this
// computer until a test gets it with the button.
const sha256 = (text) => createHash('sha256').update(text).digest('hex');
const ytdlp = `#!/bin/sh\nexec python3 -I '${path.join(repo, 'scripts', 'ytdlp_mock.py')}' "$@"\n`;
const qjs = '#!/bin/sh\necho 42\n';
const releases = http.createServer((req, res) => {
  const name = req.url.split('/').pop();
  if (name === 'latest') return res.end('{"tag_name":"2026.12.12"}');
  if (name === 'SHA2-256SUMS') return res.end(['yt-dlp.exe', 'yt-dlp_macos', 'yt-dlp_linux'].map((n) => `${sha256(ytdlp)}  ${n}\n`).join(''));
  setTimeout(() => res.end(name.startsWith('qjs') ? qjs : ytdlp), 600);
});
await new Promise((resolve) => releases.listen(0, '127.0.0.1', resolve));
Object.assign(env, {
  OPENWORSHIP_YTDLP: path.join(root, 'none'),
  OPENWORSHIP_YTDLP_RELEASES: `http://127.0.0.1:${releases.address().port}`,
  OPENWORSHIP_QJS_SHA256: sha256(qjs)
});

const child = spawn(exe, ['--data-dir', data, '--port', port, '--host', '127.0.0.1', '--no-open', '--no-tray'], { env, stdio: 'inherit' });
console.log(`[e2e] OpenWorship pid ${child.pid} on port ${port}, data ${data}`);

let stopping = false;
function stop(code = 0) {
  if (stopping) return;
  stopping = true;
  if (child.exitCode == null) child.kill('SIGTERM');
  const done = () => {
    fs.rmSync(root, { recursive: true, force: true });
    fs.rmSync(path.join(here, '.data-dir'), { force: true });
    fs.rmSync(path.join(here, '.baseline.json'), { force: true });
    process.exit(code);
  };
  if (child.exitCode != null) done();
  else {
    child.once('exit', done);
    setTimeout(() => { child.kill('SIGKILL'); done(); }, 3000).unref();
  }
}
child.on('exit', (code) => { if (!stopping) { console.error(`[e2e] server exited (${code})`); stop(code ?? 1); } });
for (const sig of ['SIGINT', 'SIGTERM', 'SIGHUP']) process.on(sig, () => stop(0));
