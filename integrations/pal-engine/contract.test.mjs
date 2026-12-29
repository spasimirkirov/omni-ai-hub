// Starts the built program the way Pal Engine does (llm-integration-worker-service.js in
// pal-engine-app) and checks what it relies on: the ready line, the token, how the server ends.
// Needs a build first; OMNI_EXE points at another one.
import assert from 'node:assert/strict';
import { spawn } from 'node:child_process';
import { once } from 'node:events';
import fs from 'node:fs';
import os from 'node:os';
import path from 'node:path';
import readline from 'node:readline';
import test from 'node:test';
import { fileURLToPath } from 'node:url';

const ROOT = path.join(path.dirname(fileURLToPath(import.meta.url)), '../..');
const manifest = JSON.parse(fs.readFileSync(new URL('manifest.json', import.meta.url), 'utf8'));
const NAME = /^name = "(.+)"$/m.exec(fs.readFileSync(path.join(ROOT, 'src-tauri/Cargo.toml'), 'utf8'))[1];
const EXE = process.env.OMNI_EXE
  || path.join(ROOT, 'src-tauri/target/debug', process.platform === 'win32' ? `${NAME}.exe` : NAME);
const TOKEN = 'T'.repeat(43); // 32 random bytes in base64url, as Pal Engine makes them
const READY_MS = 20_000; // READY_TIMEOUT_MS in Pal Engine
const STOP_MS = 3_000; // STOP_GRACE_MS in Pal Engine

function within(promise, ms, what) {
  let timer;
  const late = new Promise((_, reject) => {
    timer = setTimeout(() => reject(new Error(`${what} within ${ms} ms`)), ms);
  });
  return Promise.race([promise, late]).finally(() => clearTimeout(timer));
}

function start(t, { token = TOKEN, args = ['--serve', '--parent-pid', String(process.pid)], file = null } = {}) {
  const home = fs.mkdtempSync(path.join(os.tmpdir(), 'omni-contract-'));
  if (file !== null) fs.writeFileSync(path.join(home, 'providers.json'), file);
  const child = spawn(EXE, args, {
    env: { ...process.env, PAL_ENGINE_SESSION_TOKEN: token, LM_PROVIDER_HOME: home },
    stdio: ['pipe', 'pipe', 'pipe'],
    windowsHide: true,
  });
  let stdout = '';
  let stderr = '';
  child.stdout.on('data', (chunk) => { stdout += chunk; });
  child.stderr.on('data', (chunk) => { stderr += chunk; });
  child.stdin.on('error', () => {});
  const exited = once(child, 'close').then(([code]) => code);
  exited.catch(() => {}); // a failed spawn is reported by whoever waits for it
  const ready = () => within(new Promise((resolve, reject) => {
    readline.createInterface({ input: child.stdout }).on('line', (line) => {
      let message = null;
      try { message = JSON.parse(line); } catch { return; }
      if (message?.event === 'ready') resolve(message);
    });
    child.once('exit', (code) => reject(new Error(`Exited (code ${code}) before the ready line`)));
    child.once('error', reject);
  }), READY_MS, 'No ready line');
  t.after(async () => {
    if (child.exitCode === null && child.signalCode === null) child.kill();
    await exited.catch(() => {});
    fs.rmSync(home, { recursive: true, force: true });
  });
  return { home, child, ready, exited, stdout: () => stdout, stderr: () => stderr };
}

const get = (port, route, headers = { Authorization: `Bearer ${TOKEN}` }) =>
  fetch(`http://127.0.0.1:${port}${route}`, { headers });

test('prints one ready line and answers with the token', async (t) => {
  const server = start(t);
  const ready = await server.ready();
  assert.equal(ready.protocol, 1);
  assert.equal(ready.version, manifest.version);
  assert.ok(Number.isInteger(ready.port) && ready.port > 0 && ready.port <= 65535);
  assert.equal((await get(ready.port, '/health')).status, 200);
  assert.equal((await get(ready.port, '/health', {})).status, 401);
  const origin = { Authorization: `Bearer ${TOKEN}`, Origin: 'https://example.com' };
  assert.equal((await get(ready.port, '/health', origin)).status, 403);
  assert.deepEqual(await (await get(ready.port, '/v1/models')).json(), { object: 'list', data: [], errors: [] });
  assert.equal(server.stdout().trim().split('\n').length, 1);
});

test('exits with 0 when stdin closes, before Pal Engine would kill it', async (t) => {
  const server = start(t);
  await server.ready();
  server.child.stdin.end();
  assert.equal(await within(server.exited, STOP_MS, 'No exit after stdin closed'), 0);
});

test('exits when the parent dies, even with stdin open', { skip: process.platform !== 'win32' }, async (t) => {
  const parent = spawn(process.execPath, ['-e', 'setInterval(() => {}, 1000)'], { stdio: 'ignore', windowsHide: true });
  t.after(() => parent.kill());
  await once(parent, 'spawn');
  const server = start(t, { args: ['--serve', '--parent-pid', String(parent.pid)] });
  await server.ready();
  parent.kill();
  assert.equal(await within(server.exited, 5_000, 'No exit after the parent died'), 0);
});

test('refuses a missing or short token', async (t) => {
  for (const token of ['', 'x'.repeat(31)]) {
    const server = start(t, { token });
    assert.equal(await within(server.exited, READY_MS, 'No exit without a token'), 2);
    assert.equal(server.stdout(), '');
  }
});

test('never prints the token', async (t) => {
  const server = start(t);
  const { port } = await server.ready();
  await get(port, '/v1/models');
  await get(port, '/health', { Authorization: 'Bearer wrong' });
  server.child.stdin.end();
  await within(server.exited, STOP_MS, 'No exit after stdin closed');
  assert.ok(server.stderr().includes('Listening'), 'the log is read');
  assert.ok(!(server.stderr() + server.stdout()).includes(TOKEN));
});

test('starts with a broken provider file and leaves it as it was', async (t) => {
  const server = start(t, { file: '{oops' });
  const { port } = await server.ready();
  assert.equal((await (await get(port, '/health')).json()).providers, 0);
  assert.equal(fs.readFileSync(path.join(server.home, 'providers.json'), 'utf8'), '{oops');
});

test('--version prints the manifest version', async (t) => {
  const program = start(t, { args: ['--version'] });
  assert.equal(await within(program.exited, READY_MS, 'No exit after --version'), 0);
  assert.equal(program.stdout().trim(), manifest.version);
});
