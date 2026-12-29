# Connecting a program with one click

For developers. Any program can work with Omni AI Hub like with every OpenAI-compatible server: an
address and a key the user copies. This page is the shorter way: the user presses **Connect** in your
program, Omni AI Hub asks "Connect Your Program?", and after **Allow** your program gets its own key.

Everything happens on the user's computer, over `127.0.0.1`.

## 1. Find Omni AI Hub

It writes `hub.json` every time its gateway starts, and leaves it there when it closes:

| System | File |
|---|---|
| Windows | `%APPDATA%\OmniAIHub\hub.json` |
| macOS | `~/Library/Application Support/OmniAIHub/hub.json` |
| Linux | `$XDG_CONFIG_HOME/omni-ai-hub/hub.json`, or `~/.config/omni-ai-hub/hub.json` |

```json
{ "app": "Omni AI Hub", "version": "0.6.0", "connect": 1, "port": 16664, "exe": "C:\\…\\omni-ai-hub.exe" }
```

| State | How to tell | What to offer |
|---|---|---|
| Running | `GET http://127.0.0.1:<port>/connect` answers 200 with `"app": "Omni AI Hub"` and `"connect": 1` | Connect |
| Installed, not running | no answer, and the file in `exe` exists | Start and connect |
| Not installed | no `hub.json`, or the file in `exe` is gone | a link to download it |

- Without `hub.json` try port `16664` once. On Windows an app that was installed and never started
  has no `hub.json` yet; its file is `DisplayIcon` (in quotes) in
  `HKCU\Software\Microsoft\Windows\CurrentVersion\Uninstall\Omni AI Hub`.
- Read the port again each time you start: the user can change it. Never store it for good.
- To start it, run `exe` with `--hidden` (it stays in the tray), detached from your program, then ask
  `GET /connect` every half a second for up to 20 seconds. Without `--hidden` its window opens; when
  it is already running that only brings the window up.

## 2. Ask

```http
POST http://127.0.0.1:16664/connect
Content-Type: application/json

{ "id": "your-program", "name": "Your Program" }
```

- `id`: 2 to 40 lowercase letters, digits or dashes. Keep it for ever: connecting again with the same
  `id` keeps the limits the user set and replaces the key.
- `name`: up to 60 characters, shown to the user.

`202` answers `{ "request": "ask-…", "expires_in": 300 }`. The window of Omni AI Hub comes up with the
question. Errors have the OpenAI shape: `400` for a wrong `id` or `name`, `429` when three other
programs are already waiting.

Ask only when the user presses a button, never by yourself at start.

## 3. Fetch the answer

`GET /connect/<request>` once a second:

| `status` | |
|---|---|
| `waiting` | ask again |
| `allowed` | with `api_key` and `app_id`. **Given once:** save the key at once |
| `denied` | the user said no: stop |
| `expired` | five minutes passed, the answer was already fetched, or you asked again |

`DELETE /connect/<request>` takes the question back when the user cancels in your program.

## 4. Use it

Base URL `http://127.0.0.1:<port>/v1`, key `Authorization: Bearer omni-…`. `GET /v1/models` lists what
your program may use:

```json
{ "id": "openai/gpt-5", "owned_by": "OpenAI", "services": ["chat", "vision", "reasoning"] }
```

- `services` are `chat`, `vision`, `reasoning`, `tts`, `images`, `stt`, `embeddings`, `rerank`, `decision`
  and `video`. Leave out the ones you do not know. An `id` without `/` is a name the user made up.
- An empty list means no model is on yet: say so and offer to open Omni AI Hub.
- `401`: the user disconnected your program. Forget the key and show Connect again. `403`
  `app_disabled`: turned off for now, keep the key. `402` `monthly_limit`: the limit was reached. Show
  `error.message`, it is written for people.

## Rules

- **Keep the key in the key store of the system**, never in a plain file, a log or a web page.
- **Send requests from the main process, not from a web page.** Every request with an `Origin` header
  is refused (`403`), so in Electron or Tauri `fetch` in a window does not work.
- Do not read `config.json`: its content can change.
- The question protects against web pages and against a program that asks by mistake. It cannot prove
  who asks: another program of the same user could use your name.

## Being listed in Connections

A program that has connected is listed by itself. The ones that are shown before that, with "installed"
or "not installed", are in `src-tauri/src/programs.rs`.
