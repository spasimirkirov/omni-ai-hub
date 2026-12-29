# Stage 0: Safety net. Implementation plan

> **For agentic workers:** REQUIRED SUB-SKILL: Use superpowers:subagent-driven-development (recommended) or superpowers:executing-plans to implement this plan task-by-task. Steps use checkbox (`- [ ]`) syntax for tracking.

**Goal:** Make it impossible to break Pal Engine unnoticed while the app is turned into Omni AI Hub.

**Architecture:** A Node test starts the built file exactly as Pal Engine does. A separate script checks the release package. CI runs the tests on Windows, Linux and macOS.

**Tech Stack:** Node 22 (`node:test`, no new npm packages), Rust stable, GitHub Actions, cargo-deny, keyring 4.x (only in the trial).

**Spec:** `docs/superpowers/specs/2026-12-28-omni-ai-hub-design.md`, sections 2, 4 and 7.

## Global Constraints

- The behaviour and the name of the app do not change in this stage. The version stays 0.5.0.
- `plugin_name` is exactly `LM API Manager`.
- Every release has exactly one `.zip`.
- MIT license; no GPL, LGPL or AGPL dependencies.
- The tests do not touch the real settings: always a temporary folder in `LM_PROVIDER_HOME`.
- Code, comments and commit messages are in English, as before.

## Review Focus

1. Pal Engine crashes without closing stdin: the server stops by itself (Task 1, `exits when the parent dies`).
2. The token reaches the log: never (Task 1, `never prints the token`).
3. A missing or short token: exit with code 2, no `ready` line (Task 1).
4. A second `.zip` in a release, for example a portable version: the check stops publishing (Task 2).
5. A damaged `providers.json`: the server still starts, with 0 providers (Task 1, `starts with a broken file`).

---

### Task 1: Contract test for the start by Pal Engine

**Files:**
- Create: `tests/pal-contract.test.mjs`
- Modify: `package.json` (scripts)

**Interfaces:**
- Consumes: env `OMNI_EXE`; by default `src-tauri/target/debug/lm-api-manager` (+ `.exe` on Windows).
- Produces: `npm run test:contract` = `node --test tests/pal-contract.test.mjs`.

- [ ] **Step 1: A helper in the test file**

`start({ token, args = ['--serve', '--parent-pid', String(process.pid)], file })` creates a temporary
folder, optionally writes `file` as `providers.json`, and starts the program with `stdio: 'pipe'` and env
`PAL_ENGINE_SESSION_TOKEN`, `LM_PROVIDER_HOME`. It returns
`{ child, ready: Promise<object>, exited: Promise<number>, stderr: () => string }`.
`ready` rejects after 20 s. `t.after` stops the process and deletes only that temporary folder.

- [ ] **Step 2: The tests**

```js
const TOKEN = 'T'.repeat(43);

test('prints one ready line and answers with the token', async (t) => {
  const s = start(t, { token: TOKEN });
  const ready = await s.ready;
  assert.equal(ready.event, 'ready');
  assert.equal(ready.protocol, 1);
  assert.equal(ready.version, manifest.version);
  assert.ok(Number.isInteger(ready.port) && ready.port > 0 && ready.port <= 65535);
  const url = `http://127.0.0.1:${ready.port}`;
  const auth = { Authorization: `Bearer ${TOKEN}` };
  assert.equal((await fetch(`${url}/health`, { headers: auth })).status, 200);
  assert.equal((await fetch(`${url}/health`)).status, 401);
  assert.equal((await fetch(`${url}/health`, { headers: { ...auth, Origin: 'https://example.com' } })).status, 403);
  assert.deepEqual(await (await fetch(`${url}/v1/models`, { headers: auth })).json(),
    { object: 'list', data: [], errors: [] });
});

test('exits with 0 within 3 s when stdin closes', ...);   // STOP_GRACE_MS in Pal Engine
test('exits when the parent dies', { skip: process.platform !== 'win32' }, ...);
test('refuses a missing or short token', ...);            // '' and 'x'.repeat(31): code 2, no ready line
test('never prints the token', ...);                      // stderr after a normal run
test('starts with a broken file', ...);                   // providers.json = '{oops': /health providers === 0
test('--version prints the manifest version', ...);
```

For "parent dies": start `node -e "setInterval(()=>{},1000)"`, pass its PID, then stop that process.
The server is expected to exit within 5 s with stdin still open.

- [ ] **Step 3: Run against the current code**

Run: `npm run ui:build && cargo build --manifest-path src-tauri/Cargo.toml && npm run test:contract`
Expected: all PASS. If one fails, stop: it is a difference between the code and what Pal Engine expects.

- [ ] **Step 4: Proof that the test catches a mistake**

Temporarily change `"event": "ready"` to `"event": "started"` in `server.rs`, build, run the test.
Expected: FAIL with `No ready line`. Undo the change; `git diff --stat src-tauri` is empty.

- [ ] **Step 5: Commit** `test: Pal Engine start-up contract`

### Task 2: Check of the release package

**Files:**
- Create: `scripts/check-release.mjs`, `tests/check-release.test.mjs`
- Modify: `package.json`, `.github/workflows/release.yml`

**Interfaces:**
- Produces: `checkManifest(manifest, versions: string[]): string[]` and `checkAssets(names: string[]): string[]`;
  they return a list of errors, empty on success. CLI: `node scripts/check-release.mjs <dist>`, exit 1 on an error.

- [ ] **Step 1: Tests**

```js
assert.deepEqual(checkAssets(['LmApiManager-0.5.0.zip', 'Setup.exe']), []);
assert.equal(checkAssets(['a.zip', 'b.ZIP']).length, 1);
assert.equal(checkAssets(['Setup.exe']).length, 1);
assert.deepEqual(checkManifest(manifest, ['0.5.0', '0.5.0', '0.5.0']), []);
assert.equal(checkManifest({ ...manifest, plugin_name: 'Omni AI Hub' }, ['0.5.0']).length, 1);
assert.equal(checkManifest(manifest, ['0.5.1']).length, 1);
```

- [ ] **Step 2: Run; Expected: FAIL (the module is missing)**
- [ ] **Step 3: Implementation**

`checkManifest` requires: `plugin_name === 'LM API Manager'`, `plugin_type === 'llm_plugin'`,
`transport` = `http`/`openai`, `commands.serve === '--serve --parent-pid {parent_pid}'`,
`commands.open_settings === '--settings'`, the five services `chat, vision, tts, images, stt`, a non-empty
`executable`, and all versions equal to `manifest.version`. The CLI reads the versions from `package.json`,
`src-tauri/tauri.conf.json` and `src-tauri/Cargo.toml`.

- [ ] **Step 4: Run; Expected: PASS**
- [ ] **Step 5:** In `release.yml` add the step after "Build plugin zip", before publishing. Add
  `test:release` to `package.json`.
- [ ] **Step 6: Commit** `ci: refuse a release Pal Engine cannot install`

### Task 3: Build and tests on the three systems

**Files:**
- Create: `src-tauri/icons/icon.png` (from `icon.ico`, 512×512 RGBA)
- Modify: `src-tauri/tauri.conf.json` (`bundle.icon`), `.github/workflows/tests.yml`, `.cargo/audit.toml`,
  `src-tauri/src/vault.rs` (only `cfg` for code that is for Windows)

- [ ] **Step 1:** `tests.yml`: matrix `windows-latest`, `ubuntu-24.04`, `macos-latest`, `fail-fast: false`.
  For Linux: `libwebkit2gtk-4.1-dev libayatana-appindicator3-dev librsvg2-dev libxdo-dev libssl-dev`.
  `cargo audit` and `npm audit` run once, in a separate job.
- [ ] **Step 2:** Steps for every system: `npm ci`, `npm run ui:build`, `npm test`, `cargo test`,
  `cargo build`, `npm run test:contract`, `npm run test:release`. Add
  `cargo clippy --all-targets -- -D warnings`; existing warnings are fixed without changing behaviour.
- [ ] **Step 3:** Check whether `zbus` in `Cargo.lock` has the fix for RUSTSEC-2026-0724. Update the
  comment in `audit.toml`: Linux is now built, so the "Windows only" argument no longer holds. If the fix
  is missing, remove the exception and update the dependency.
- [ ] **Step 4: Locally on Windows:** the same commands. Expected: PASS.
- [ ] **Step 5: Commit** `ci: test on Windows, Linux and macOS`
- [ ] **Step 6:** Push to a branch with the owner's permission. Expected: the three systems are green.

### Task 4: Licences of the dependencies

**Files:**
- Create: `src-tauri/deny.toml`
- Modify: `.github/workflows/tests.yml`

- [ ] **Step 1:** `deny.toml`, `[licenses] allow`: `MIT`, `Apache-2.0`, `Apache-2.0 WITH LLVM-exception`,
  `BSD-2-Clause`, `BSD-3-Clause`, `ISC`, `Zlib`, `Unicode-3.0`, `MPL-2.0`, `CC0-1.0`, `0BSD`, `Unlicense`,
  `BSL-1.0`, `CDLA-Permissive-2.0`.
- [ ] **Step 2:** Run: `cargo deny --manifest-path src-tauri/Cargo.toml check licenses`. Expected: `licenses ok`.
  A new licence is added only if it is compatible with MIT; GPL, LGPL and AGPL never. Unused ones are removed from the list.
- [ ] **Step 3:** Temporarily remove `MIT` from the list. Expected: FAIL. Put it back.
- [ ] **Step 4:** Add the check to the shared audit job.
- [ ] **Step 5: Commit** `ci: allow only MIT-compatible dependencies`

### Task 5: Trial of the key stores (temporary code)

**Files:**
- Create: `docs/research/2026-12-key-storage.md`
- Temporary: a branch `spike/keyring` with a separate crate; it is not merged.

- [ ] **Step 1:** A small program with `keyring` 4.x: `set`, `get` and `delete` for service `OmniAIHub.Spike` and a
  key of 1200 characters, including `ünïcode`. `set` and `get` are in separate processes.
- [ ] **Step 2:** Run on `macos-latest` and `ubuntu-24.04` (under `dbus-run-session` with an unlocked `gnome-keyring`).
  On Linux also run without Secret Service.
- [ ] **Step 3:** Record for every system: whether it works between processes, the maximum length, the exact error
  without Secret Service, the system packages needed and the chosen feature flags.
- [ ] **Step 4:** Note what remains for a real Mac: whether Keychain asks for every new unsigned version.
- [ ] **Step 5: Commit** only the document: `docs: key storage findings`

---

## In parallel, by the owner

- A trademark check for "Omni AI Hub".
- Applying to SignPath Foundation. The repository must first have the new name and a published signing
  policy, so in practice this happens after stage 1.
- ~~A decision on Apple Developer before 1.0.~~ Decided: no paid signatures.

## The stage is done when

- The three systems are green in CI.
- A broken `ready` line and a second `.zip` fail the checks.
- The document about the keys contains a choice for macOS and Linux.
