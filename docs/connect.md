# Connecting a program with one click

For developers. Any program can work with Omni AI Hub like with every OpenAI-compatible server: an
address and a key the user copies. This page is the shorter way: the user presses **Connect** in your
program, Omni AI Hub asks "Connect Your Program?", and after **Allow** your program gets its own key.

Everything happens on the user's computer, over `127.0.0.1`.

**No program needs the Hub.** It is one provider your program can offer beside its own. Keep what your program has, let the user
choose "Omni AI Hub" for each thing by itself (the chat, the voice, the hearing), and work on without it when it is not there.
[Part 8](#8-voices-and-hearing-from-the-hub) shows this for voices.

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
  and `video`. Leave out the ones you do not know. An `id` without `/` is a name the user made up,
  or one of these words: `chat` is whatever model the user has in use for chat, now and after they change it.
- Show `name`, send `id`. `chat` has the name "Omni AI Hub Default". In 0.9.1 and before these had no `name`: show that text yourself.
- An empty list means no model is on yet: say so and offer to open Omni AI Hub.
- `401`: the user disconnected your program. Forget the key and show Connect again. `403`
  `app_disabled`: turned off for now, keep the key. `402` `monthly_limit`: the limit was reached. Show
  `error.message`, it is written for people.

## 5. See what the Hub gives you

`GET /v1/hub` is one list of everything: what your program can use now, and what could be added.
`404` means an older Hub: update it.

```json
{
  "object": "hub", "version": "0.9.2",
  "abilities": [{ "id": "tts", "model": "tts", "allowed": true, "usable": true, "in_use": "kokoro/kokoro-82m", "own": null, "stand_in": false, "local": true, "problem": null,
    "settings": { "voice": "af_heart" }, "can_set": ["voice", "voices", "language", "speed", "response_format", "instructions"], "languages": ["en", "es"] }],
  "tools": [
    { "id": "web-search", "name": "Web search", "installed": true, "given": true, "status": "ready", "usable": true, "problem": "",
      "tools": [{ "name": "web-search__web_search_exa", "title": "", "about": "…", "input": {}, "asks_user": true }] },
    { "id": "browser", "name": "Browser", "installed": false, "given": false, "status": "not_installed", "usable": false }
  ],
  "providers": [{ "id": "kokoro", "name": "Kokoro", "services": ["tts"], "added": false, "where": "local", "needs_key": false }]
}
```

- **`usable` is the answer to "can I use it now?"** Show or hide things in your program by it.
- `abilities`: ask for `model` and the one the user has chosen answers. `problem` is the last error of that model,
  until it works again. When it is `usable`, `in_use` is the `id` of a model in `GET /v1/models`, never a name the user made up.
- `stand_in` is true when nothing was chosen for `vision` or `decision` and the chat model, which is not made for it,
  would answer: `usable` is false then. In 0.9.0 the field was missing and `usable` was true.
- `own` is the model your program has for itself; null when everybody's choice answers. No such field: an older Hub, without the
  calls of the next part.
- `settings` is what your program has set for itself, `can_set` what it may set (see the next part). `languages` are the short codes
  a voice or a hearing model of this computer knows; null when the Hub does not know. No such fields: an older Hub.
- `tools`: `status` is `ready`, `not_started` (it starts by itself with the first use), `starting`, `downloading`, `set_up` or
  `sign_in` (the user has a step left), `failed` (see `problem`), `off` or `not_installed`.
- `GET /v1/hub?check=true` first starts the tools you were given, so that `status` is what is true now. It can take
  20 seconds: use it on your settings page, not at every start.
- Which models there are: `GET /v1/models`. Which voices: `GET /v1/audio/voices`.

### Choose for your own program, open the Hub

```http
PUT /v1/hub/abilities/chat
{ "model": "ollama-local/gemma4:e4b" }        or        { "model": null }        for everybody's choice again
```

It answers with that ability, as in the list. Only your program changes, never the others. The `id` is one of `GET /v1/models`
with that ability in its `services`. Errors: `400 unknown_model`, `400 invalid_request`, `403 not_allowed` (the user limited your
program), `403 not_a_program` (a key that several programs may share), `404 unknown_ability`. Let the user pick what costs money.

### Settings the Hub remembers for your program

```http
PUT /v1/hub/abilities/tts
{ "model": "supertonic/supertonic-3", "settings": { "voice": "F1", "voices": { "en": "F3" }, "speed": 1.1 } }
```

The Hub knows your program by its key. When a request of yours does not say something, what you have set is used; what the request
says always wins. Nobody else gets your settings. `model` and `settings` can be sent alone or together: then both are kept, or none.
Only what you name changes, `null` takes one away, and `"settings": null` forgets them all.

| Ability | `settings` |
|---|---|
| `tts` | `voice`, `voices` (`{"bg": "…", "en": "…"}`), `language`, `speed`, `response_format`, `instructions` |
| `stt` | `language`, `prompt` |
| `chat`, `vision` | `temperature`, `top_p`, `max_tokens`, `reasoning_effort` (in `/v1/chat/completions`) |
| `images` | `size`, `quality`, `style`, `background`, `output_format`, `negative_prompt`, `steps`, `cfg` |
| `video` | `size`, `seconds` |
| `embeddings`, `rerank` | `dimensions`; `top_n` |

`400 invalid_setting` says what is wrong. A voice is kept for the provider that was in use when you set it: with another one the Hub
chooses again, and your voice is back when that provider is. The user sees all this under Connections and can make the Hub forget it.

### Open the Hub

`POST /v1/hub/open` brings the window of the Hub up, with `{ "page": "program" }` on the settings of your program. It takes the
focus: call it only when the user asked for it.

## 6. Ask for what is missing

```http
POST /v1/hub/requests
{ "tool": "browser" }        or        { "provider": "kokoro" }
```

with an `id` from the list. The window of the Hub asks the user, and after a yes the Hub installs it, turns it on and, for a
tool, gives it to your program. A provider that needs a key opens its page: the user types the key there, never in your program.

`202` answers `{ "request": "123", "status": "waiting" }`; `"status": "done"` without a request means you have it already.
Then `GET /v1/hub/requests/123` every second or two:

| `status` | |
|---|---|
| `waiting` | the user has not answered (five minutes at most) |
| `working` | it is being downloaded or started |
| `needs_user` | a key, a sign-in or a setting is left to do in the Hub |
| `done` | ask `GET /v1/hub` again |
| `failed` | see `problem` |
| `denied`, `expired` | stop, and do not ask again by yourself |

`DELETE` takes the question back. Ask only when the user presses a button.

## 7. Use the shared tools

They speak MCP (Streamable HTTP) at `http://127.0.0.1:<port>/mcp`, without `/v1`, with the same key. Every MCP library can use
it: `tools/list` gives the tools your program was given, `tools/call` uses one. Without a library send JSON-RPC with
`Accept: application/json, text/event-stream`; no session is needed.

1. Put the tools of the Hub and your own in `tools` of the chat request.
2. When the model calls one whose name came from the Hub, send it to `/mcp`; run your own yourself.
3. Give the answer back to the model. A refusal or an error is an answer too (`isError`), written for the model.

The Hub asks the user before a tool is used, unless they chose "Always allow this one" for your program: wait at least three
minutes for an answer. Do not ask a second time yourself.

## 8. Voices and hearing from the Hub

Offer it as one more engine beside your own, one choice for the voice and one for the hearing.

**Can it be used now?** `GET /v1/hub`, then `usable` of `tts` and `stt`. Ask when your program starts (in the background, two seconds
at most), when the user opens your settings, and after a request failed. `local: false` means the text or the recording goes to
the internet: say so, and do not switch to it by yourself.

**Speak**

```http
POST /v1/audio/speech
{ "model": "tts", "input": "Здравей! Как мина денят?", "response_format": "pcm" }
```

- Without `voice` (or with `"auto"`) the Hub sees the language of the text and takes, in this order: your voice for it, your `voice`
  if it speaks it, the user's voice for it, any voice that speaks it. When the model in use does not speak the language and one of its
  backups does, the backup speaks. This works for the voices of this computer, Edge and TikTok (`"auto": true` in
  `GET /v1/audio/voices`); the others need a voice.
- `language` (`"bg"`, `"pt-BR"`) says it for sure. Send it when you know it: two words are hard to tell.
- A person with one voice in all languages: `supertonic/supertonic-3`, whose voices speak 31. A person with a voice of their own in a
  request: name `model` and `voice`.
- `pcm` is 24 kHz, 16 bit, one channel. `mp3` and `pcm` begin with the first sentence: play while you read. To interrupt, close the
  connection.
- Voices: `GET /v1/audio/voices?model=tts`. Each has `language`, or `languages` when it speaks many. Show `note`: it is a condition of
  its licence.

**Hear**

`POST /v1/audio/transcriptions` with `file` and `model=stt`, as with OpenAI. The JSON answer also has `language`, the short code of
what was spoken: `{ "text": "Как мина денят?", "language": "bg" }`. Use it for the answer and its voice. It is missing when the
Hub could not tell.

**When it does not answer, use your own engine**

| What happened | What to do |
|---|---|
| No connection (allow one second for connecting), `502`, `503`, `504` | your own engine for this sentence, and ask `GET /v1/hub` again in a minute |
| `401`, `403`, `402` | your own engine; show `error.message` once |
| `400`, `404` | the request is wrong, or nothing is chosen: your own engine; show `error.message` once |
| The sound stops in the middle | do not say the sentence again from the start |
| Slow the first time | an engine is being downloaded or started. Wait 15 seconds for the first sound, then your own engine; the Hub goes on and is ready later |

Your own engine means one on this computer, or one the user has chosen for this. Never hold your program back for the Hub, and never
start or open it without a press of a button.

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
