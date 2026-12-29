# Omni AI Hub: design and staged plan

Date: 2026-12-28 · Status: **approved; stages 0–7 are written (0.6.0) and wait for the owner to try them** · Based on: `lm-api-manager` 0.5.0

Decisions marked **[proposed]** are suggestions that were not part of the requirements.

## 1. Goal

One desktop app that keeps the user's API keys and gives all of their programs one local address for
all AI models.

**Measure of success:** from starting the installer to the first answer through the router in under
60 seconds, with an API key at hand.

**Not now:** MCP, skills, guardrails, OAuth subscriptions, access from other computers, a cloud
version, a mobile version. Running GGUF models ourselves comes after 1.0 (see section 7).

**It would be a failure if** the user had to understand routing, ports or JSON before getting a first
answer, or if an update broke an existing installation in Pal Engine.

## 2. Rules for the whole project

- Rust, Tauri 2, Axum, React. TypeScript (strict) and Tailwind for the interface.
- Windows, Linux and macOS. Every change is built and tested on all three in CI.
- MIT license. Only the publicly described features of LocalRouter are looked at. Its code is not
  opened during development, not copied and not translated. New dependencies must be compatible with
  MIT (checked with `cargo-deny` in CI).
- A key is never written to a file, a database or a log, and never returned to the app's page.
- Content (messages, pictures, audio, video, the text of provider errors) is not stored.
- The server listens on `127.0.0.1` only.
- One crate with modules, no workspace. A crate is split off only when there is a proven need.

## 3. Chosen approach

| Approach | For | Against |
|---|---|---|
| **A. Grow the existing code (chosen)** | Working providers, protections and tests; Pal Engine stays compatible | Pal Engine must first be separated from the core |
| B. A new app, the old one stays separate | A clean start | Two code bases and two places for keys |
| C. A separate background server (daemon) and a UI | Works without a window | Installing a service, IPC, more ways to fail; exactly the complexity we avoid |

With A the server runs **inside the app's process**. Closing the window leaves it in the tray.

## 4. Compatibility with Pal Engine

Omni AI Hub is independent software: Pal Engine is one of the programs that use it. Everything made
for Pal Engine is in `integrations/pal-engine/` and `src-tauri/src/pal.rs`.

Checked in the code of `pal-engine-app` (`integration-updater-service.js`, `official-integrations.js`,
`llm-integration-worker-service.js`):

| What Pal Engine relies on | Rule for us |
|---|---|
| The name in the manifest must be `LM API Manager` | `plugin_name` **does not change** until Pal Engine releases a version with the new name in `INTEGRATION_PREVIOUS_NAMES` and `DOWNLOADABLE_INTEGRATIONS` |
| Takes the **first** `.zip` of the latest release | Every release has **exactly one** `.zip`: the plugin. CI checks this |
| Reads `releases/latest` | Betas are published as pre-releases, so they do not reach Pal Engine |
| Reads `executable` from the manifest | The file may become `OmniAiHub.exe` |
| Starts `--serve --parent-pid N`, passes `PAL_ENGINE_SESSION_TOKEN`, waits up to 20 s for a `ready` line | The mode stays as it is: random port, stops when stdin closes |
| Opens the settings with `--settings` | Opens the window; if the app is already running, shows that one |
| Knows the services `chat, vision, tts, images, stt` | With `--serve`, `/v1/models` returns only these five |

**Omni AI Hub has a repository of its own** (decided on 2026-12-29; the first plan was to rename the old
one). `lm-api-manager` stays as it is, because Pal Engine looks for downloads and updates there. The
rules above about the `.zip` and `releases/latest` therefore apply to that repository, not to this one.

The installed app and the plugin can run at the same time and share settings and statistics. Formats
therefore change only by addition, and an older version does not overwrite a file from a newer one.

## 5. Architecture

```
Apps ────────key omni-…────►  Gateway (Axum, 127.0.0.1:16664)
Pal Engine ──session token─►   │ 1. auth: who is asking and what they may do
Playground ──Tauri command─►   │ 2. route: alias → ordered targets
                               │ 3. send: retry, fallback, cooldown
                               │ 4. adapter: the provider's format
                               └ 5. usage: tokens, cost, time → SQLite
```

The Playground uses the same steps 2–5 through a Tauri command. Requests with an `Origin` therefore
stay forbidden, and a page in the browser cannot spend the user's credit.

| Module (`src-tauri/src/`) | Responsibility |
|---|---|
| `app/` | window, tray, autostart, updates, Tauri commands |
| `gateway/` | HTTP routes, key checks, one file per kind of request |
| `routing/` | aliases, choice of target, retry, fallback, cooldown; no HTTP, so it can be tested alone |
| `providers/` | provider descriptions and adapters for the non-standard ones |
| `catalog/` | models, capabilities and prices |
| `config/` | settings, migration, saving |
| `secrets/` | the system key store |
| `usage/` | SQLite: recording and reports |
| `pal/` | everything specific to Pal Engine |

### 5.1 Data

| What | Where |
|---|---|
| Settings, providers, aliases, apps | `config.json` (JSON, atomic write) **[proposed]** |
| Statistics and video jobs | `usage.db` (SQLite, WAL) |
| Keys | Windows Credential Manager / macOS Keychain / Linux Secret Service |

Folder: `%APPDATA%\OmniAIHub`, `~/Library/Application Support/OmniAIHub`, `~/.config/omni-ai-hub`.
The settings are not in SQLite, so that damaged statistics can never stop the router.

**Keys by system.** Windows keeps the existing code (`wincred`), because it also reads the old
entries. For macOS and Linux the `keyring` 4.x crate is added. If Linux has no Secret Service, the app
explains what is missing. **There is no silent fallback to a plain text file.**

### 5.2 Migration from 0.5.0

1. When there is no `config.json`, `%APPDATA%\PalEngine\lm-api-manager\providers.json` is read.
2. Providers and ticked models move over with the same `id`, so the models chosen in Pal Engine stay valid.
3. Every key is **copied** to `OmniAIHub:<id>` and read back as a check.
4. The old file and keys **stay**. The existing code moves the key and deletes the old entry; here that
   would break 0.5.0 if Pal Engine still uses it.
5. The migration can safely be repeated. After a partial failure the app shows which key is missing.
6. `LM_PROVIDER_HOME` keeps working alongside the new `OMNI_HUB_HOME`.

### 5.3 Port

`16664` by default **[proposed]**, and it can be changed. If it is taken, the app says so and offers a
free port with one button. **It does not change the port by itself**, because connected programs would
stop working.

### 5.4 Apps and permissions

Every app gets a key `omni-<32 random bytes>`. `config.json` holds only its SHA-256; the key itself is
in the system store, so that "Copy" still works later.

Settings per app: on/off, allowed kinds of models, allowed models or aliases, monthly limit in USD
(optional) **[proposed]**. Everything is allowed by default. `/v1/models` shows only what is allowed.
The key is accepted as `Authorization: Bearer` and as `x-api-key`.

The monthly limit stops new requests when the **known** cost reaches it. Requests with an unknown price
do not count towards it, and the interface says so.

Programs can also ask for a key themselves, and the user answers in the window (decided 2026-12-29):
[docs/connect.md](../../connect.md). The screen Connections holds both kinds and shows which known
programs are on this computer.

### 5.5 Models

- It works like LM Studio (in the owner's words, 2026-12-28): every program calls one address,
  `/v1/models` returns the models, and the program picks from them.
- `/v1/models` returns only the models that are **on**. For a new connection the Hub turns on a few
  recommended ones **[proposed]**; the rest take one click. Migrated connections keep their choice.
- An app can have "Show all" **[proposed]**.
- For an unknown model: a clear error to the program, and a question in the Hub about which model
  should stand behind that name (this creates an alias). Never a silent replacement **[proposed]**.
- The list comes from the provider, is cached and is refreshed in the background. If the provider does
  not answer, the last good list is used.
- A model can be added by hand: name, kinds and optionally a price. What is set by hand wins.
- Capabilities and prices come from: manual setting → provider data → built-in catalogue → a guess from
  the name (capabilities only, never the price).
- The catalogue is a reduced copy of [models.dev](https://github.com/anomalyco/models.dev) (MIT). The
  full file is 7.5 MB with 330 providers, so the build keeps only our providers and the fields we need.

### 5.6 Aliases, fallback and load balancing

An alias is a name such as `fast` or `smart` with ordered targets `provider/model`.

- **In order** (default): the first target that works.
- **Spread evenly**: split by weight; on failure the next one is used.

| Situation | Same target | Next target |
|---|---|---|
| No connection | 1 retry | yes |
| 429, 503 | up to 2 retries, respects `Retry-After` up to 8 s | yes |
| 401, 402, 403, 404 (model) | no | yes, with a visible warning in the app |
| 400, 422 | no | no: the request is wrong |
| 500, 502, 504, timeout | no | chat, embeddings, rerank, decision: yes; pictures, video, audio: no |
| The streamed answer has already started | no | no: the client gets an error |

The last two rows prevent double charges and mixed answers. With a chat fallback after a timeout the
first provider may still charge; the UI says so. A direct `provider/model` is never silently replaced
by another.

- After a failure a target is skipped for 30 s, then twice as long each time, up to 5 min.
- Targets without the needed capability (for example vision for a request with a picture) are skipped.
- The answer carries `x-omni-model` and `x-omni-attempts`.

### 5.7 Kinds of models

| Kind | Endpoint | Note |
|---|---|---|
| Chat, Vision | `POST /v1/chat/completions` | exists |
| Reasoning | the same, with `reasoning_effort` | a property of a chat model, not a separate endpoint |
| TTS, STT, Images | the existing `/v1/audio/*`, `/v1/images/generations` | STT also accepts the standard multipart |
| Embeddings | `POST /v1/embeddings` | OpenAI format |
| Reranking | `POST /v1/rerank` | `query`, `documents`, `top_n` |
| Decision | `POST /v1/systemone`, `POST /v1/decisions` | typed answers: choice, score, noul, box |
| Video | `POST /v1/videos`, `GET /v1/videos/{id}`, `GET /v1/videos/{id}/content` | asynchronous job; `usage.db` remembers the provider and the app |
| For agents **[proposed]** | `POST /v1/responses`, `POST /v1/messages` | see below |

**Decision** here means the System One models (TypeSafe Jev), which LocalRouter also supports. First
providers: TypeSafe and OpenRouter.

**Video** starts with OpenRouter. According to several secondary sources OpenAI shut down its Videos
API on 2026-09-24, so we do not rely on it.

**Responses and Messages** are not in the requirements, but without them the router will not work with
Codex CLI (supports only `responses`) and Claude Code (needs `/v1/messages`). At first we only forward
to providers that support the format directly. Translation between the formats is a separate later task.

### 5.8 Statistics

One row per request: time, app, provider, model, alias, kind, status, error code, number of attempts,
time to first token, total time, tokens (input, output, cached, reasoning), other units (pictures,
seconds, characters), cost and where the price came from. **No content.**

- Cost: reported by the provider → computed from the catalogue → "unknown". An unknown cost is never
  shown as $0. Amounts are stored as whole numbers.
- For streams `stream_options.include_usage` is requested where supported. If the client did not ask
  for it, the extra chunk is not passed on.
- Recording runs on its own thread. A problem with the database neither slows nor fails a request.
- Detailed rows are kept for 90 days, daily totals stay. There is "Delete statistics" and CSV export.

## 6. The first minute

```
┌ 1. Add AI ──────────────────────────────────┐
│  Paste an API key                           │
│  [ sk-or-••••••••••••••••••••••••••••••• ]  │
│  ✓ Recognised: OpenRouter       [Change]    │
│                                             │
│  or:  ● Ollama was found on this computer   │
│       [OpenAI] [Anthropic] [Gemini] [more]  │
│                            [ Continue ]     │
└─────────────────────────────────────────────┘
┌ 2. Done ────────────────────────────────────┐
│  ✓ It works. 5 models are on.               │
│  Address  http://127.0.0.1:16664/v1  [Copy] │
│  Key      omni-••••••••              [Copy] │
│                                             │
│  Connect: [Codex] [Claude Code] [Python] […]│
│  [ Try it here ]   ☐ Start with the computer│
└─────────────────────────────────────────────┘
```

- Recognition uses only the beginning of the key and is confirmed by the user. The key **is not sent
  as a test** to different providers. With an unclear prefix (`sk-`) the user picks from a list.
- The first app "My apps" and its key are created automatically.
- On Windows the installation is for the current user, without administrator rights.
- Aliases, fallback, permissions and limits stay out of sight until the user looks for them.

Home resembles the server screen of LM Studio: state, address, models that are on, latest requests
(without content).

Main menu: **Home · Providers · Models · Connections · Playground · Usage · Settings**.

## 7. Stages

Every stage ends with a working app and green tests on the three systems. Before every stage a separate
detailed plan with tasks and tests is written.

### Stage 0: Safety net · small
- Contract tests for the Pal Engine mode: handshake, token, `Origin`, `/v1/models`, errors, stopping.
- CI for Windows, Linux and macOS; `cargo-deny`; a check for exactly one `.zip`.
- A short trial of Keychain and Secret Service. The tray in GNOME/KDE is checked at the start of
  stage 3, because it needs a real desktop and not a CI machine.

**Done when:** 0.5.0 passes the contract tests and a deliberately broken handshake fails them.

### Stage 1: New name and foundation · medium · depends on 0
- Rename the app and the files; `plugin_name` stays.
- Split into modules and separate `pal/`.
- `config.json`, migration and a key store on the three systems.

**Done when:** a 0.5.0 profile opens with all providers, ticked models and keys; 0.5.0 still works
afterwards; the keys survive a restart on all three systems.

### Stage 2: TypeScript and Tailwind · medium · depends on 1
- TypeScript strict, Tailwind, accessible ready-made components (shadcn/ui, MIT) **[proposed]**.
- `App.jsx` is split by screen; the types of the commands are generated from Rust.
- Navigation for the coming screens; light and dark theme.

**Done when:** everything in the current window works, there is no `.jsx`, and keyboard tests pass too.

### Stage 3: Standalone app · large · depends on 1 and 2 · **first public beta, 0.6**
- Gateway in the app, constant port, tray, autostart, a single instance.
- Apps with keys and permissions.
- The screens of "The first minute", finding Ollama and LM Studio, connection examples, a short chat test.
- Automatic model list, recommended models on, manual models and custom providers.
- `/v1/responses` and `/v1/messages` with direct forwarding.
- Installers: Windows (NSIS), macOS (DMG), Linux (AppImage, deb).

**Done when:** a clean machine reaches a first answer in under 60 s; Codex CLI and Claude Code work; an
app without permission for pictures gets 403; Pal Engine and the app work at the same time.

### Stage 4: Statistics and cost · medium · depends on 3
- `usage.db`, recording, a price catalogue, daily totals, deletion, CSV.
- Usage screen: period, app, provider, model; monthly limit.

**Done when:** the totals match control requests, streams included; chat goes on with a locked or
damaged database; an automatic test proves that text from a request does not reach the disk.

### Stage 5: Aliases, fallback, load balancing · medium · depends on 3 and 4
- The table in 5.6 as tests with fake providers; cooldown; weights.
- A simple editor: a name and a list of models to order. The state of every provider.

**Done when:** the client does not notice that the first provider stopped; every row of the table has a
test; a stream that has started is never switched.

### Stage 6: The other kinds of models · large · depends on 3 and 4
Order: **Reasoning → Embeddings → Reranking → Decision → Video**. Every kind is a separate change with
an adapter, permissions, statistics and price. New providers: TypeSafe, Cohere, xAI.

**Done when:** every kind passes with a fake provider and at least one real request; a video job
survives a restart and cannot be reached by another app.

### Stage 7: Playground · medium · depends on 5 and 6
- A panel for every kind of model; comparison of two chat models **[proposed]**.
- Shows time, tokens, cost and the provider that was used; "Copy as code".
- The history is only in memory and disappears on closing.

**Done when:** every kind can be tried without code and no content stays on the disk.

### Stage 8: Version 1.0 · medium · depends on all
- Automatic updates. The key Tauri uses to verify updates is free and has nothing to do with the paid
  signatures.
- The installers stay without a paid signature (see section 9). For macOS: a free ad-hoc signature
  (`"signingIdentity": "-"`), because Apple Silicon does not run downloaded programs with no signature
  at all.
- Measure the first minute with people who do not know the project; fix what they run into.
- Documentation, CONTRIBUTING, SECURITY, a logo and a page.
- A change in Pal Engine for the new name. `plugin_name` changes only after that has reached users.

### After 1.0
**Local GGUF files.** One more provider, "Files on this computer". The Hub does not run models itself:
it manages `llama-server` from llama.cpp (MIT) as a separate process in router mode (`--models-dir`,
`--models-max`, `--sleep-idle-seconds`). The engine is downloaded when first needed, with a fixed
version and a SHA-256 check. First version: choose a file or folder, start, stop, state. No model
search or download, and no manual settings for GPU layers.

MCP, translation between the agent formats, access from the home network, a server without a window.

### Differences between the plan and 0.6.0

- The TypeScript types of the commands are written by hand in `ui/src/types.ts`, not generated.
- The modules in `src-tauri/src/` are in one folder, without nesting.
- There is no separate "show all models" setting for an app: it sees everything it is allowed to use.
- Not tried: a real paid account, the app on Linux and macOS with a live user, autostart, updating
  through the installer.

## 8. Risks

| Risk | Action |
|---|---|
| GNOME does not show tray icons without an extension | Starting the app again opens the window; Quit is in the app too |
| macOS may ask about Keychain for unsigned versions | Trial in stage 0; accepted, there will be no paid signature |
| Two versions use the same data | Changes only add; the older one does not write over a newer format |
| A provider changes its API | The adapters are separate and have recorded sample answers |
| The catalogue prices go out of date | The source is shown; the cost is marked as approximate |
| The name is close to the product "Omni AI" | Trademark check before publishing; a clear subtitle |

## 9. Decisions waiting for the owner

1. ~~The name~~ **Decided on 2026-12-28: Omni AI Hub** (`omni-ai-hub`, `OmniAIHub`). A trademark check
   remains before publishing: there is a product "Omni AI" with an LLM gateway.
2. ~~Signatures~~ **Decided on 2026-12-28: no paid signatures.** The app is open source and not signed
   for now; the README says so. The free Windows signature from SignPath Foundation remains possible.
3. **Decision.** Confirmation that it means the System One / Jev models.

## 10. Sources

- Code: this repository and `pal-engine-app`.
- [LocalRouter README](https://github.com/LocalRouter/LocalRouter)
- [TypeSafe: System One](https://docs.typesafe.ai/concepts/system-one), [OpenRouter: Jev](https://openrouter.ai/docs/guides/community/jev)
- [OpenRouter: video](https://openrouter.ai/docs/guides/overview/multimodal/video-generation), [embeddings and rerank](https://openrouter.ai/docs/cookbook/evaluate-and-optimize/rag)
- [Claude Code: gateway requirements](https://code.claude.com/docs/en/llm-gateway-protocol), [Codex: configuration](https://developers.openai.com/codex/config-reference)
- [keyring](https://docs.rs/keyring), [Tauri autostart](https://v2.tauri.app/plugin/autostart), [Tauri signing for Windows](https://v2.tauri.app/distribute/sign/windows/), [for macOS](https://v2.tauri.app/distribute/sign/macos/), [Tauri updater](https://v2.tauri.app/plugin/updater/)
- [Tailscale on the GNOME tray](https://tailscale.com/docs/features/client/linux-systray), [SignPath terms](https://signpath.org/terms)
- [Shutdown of the OpenAI Videos API](https://help.make.com/openai-sora-and-video-modules-deprecation-by-september-24-2026) (secondary source)
