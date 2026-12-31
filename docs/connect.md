# Using Omni AI Hub from your program

For developers: everything a program needs, on one page. The Hub is a server on the user's computer (`127.0.0.1`) that speaks
the API of OpenAI. Your program asks for "a chat model" or "a voice", and the one the user has chosen answers, local or online.
Your program needs no keys of providers and no list of models.

**Two ways to get a key**

- **With one click** (parts 1 to 3): the user presses **Connect** in your program, the Hub asks "Connect Your Program?", and
  after **Allow** your program gets a key of its own.
- **By hand**, for scripts and programs that only have a field for an address and a key: in the Hub, **Connections**, make a key
  and copy it. The address is `http://127.0.0.1:16664/v1`. The Hub cannot tell which program uses such a key, so choices and
  settings of its own ([part 5](#change-the-model-from-your-program)) and requests for more (part 6) are not for it.

**What is where**

| You want | Request | Part |
|---|---|---|
| to be connected | `hub.json`, `POST /connect` | [1 to 3](#1-find-omni-ai-hub) |
| to have models loaded when a conversation begins, and out of the memory after it | `/v1/hub/presence` | [5](#say-that-your-program-is-open-and-what-it-needs) |
| to know what can be used now | `GET /v1/hub`, `GET /v1/models` | [4](#4-use-it), [5](#5-see-what-the-hub-gives-you) |
| to let the user change the model, and to keep your voice and settings | `POST /v1/hub/open`, `PUT /v1/hub/abilities/{id}` | [5](#one-choice-for-all-programs) |
| to list, download, load and unload models | `GET /v1/hub/models`, `POST /v1/hub/requests`, `/v1/hub/load`, `/v1/hub/unload` | [6](#6-get-and-control-models) |
| one page in your settings for everything of the Hub | `GET /v1/hub?check=true` and the calls beside it | [5](#a-page-for-the-hub-in-your-settings) |
| a tool or a provider that is not installed yet | `POST /v1/hub/requests` | [6](#tools-and-providers) |
| web search, files, a browser and other tools | `/mcp` | [7](#7-use-the-shared-tools) |
| to speak and to hear | `POST /v1/audio/speech`, `/v1/audio/transcriptions` | [8](#8-voices-and-hearing-from-the-hub) |
| to let the user pick a language, and then a voice that speaks it | `GET /v1/hub/voices` | [8](#every-voice-by-language) |
| chat, and questions about pictures | `POST /v1/chat/completions` | [9](#9-chat-and-vision) |
| a long conversation made shorter | `POST /v1/hub/compact` | [9](#make-a-long-conversation-shorter) |
| to make and change pictures | `POST /v1/images/generations`, `/v1/images/edits` | [10](#10-pictures) |
| to correct what the user wrote | `POST /v1/hub/improve`, `"improve": true` | [10](#10-pictures) |
| to make videos | `POST /v1/videos` | [11](#11-videos) |
| the sizes, steps and limits of a picture or video model, for your own settings page | `GET /v1/hub/models/options` | [10](#what-can-be-set-for-a-model) |
| ready workflows of ComfyUI, with all their files | `GET /v1/hub/workflows`, `POST /v1/hub/requests` | [6](#whole-workflows-of-comfyui) |
| quick decisions, search by meaning | `POST /v1/decisions`, `/v1/embeddings`, `/v1/rerank` | [12](#12-decisions-embeddings-reranking) |
| what an error means | | [13](#13-errors-and-limits) |
| code to copy | | [14](#14-a-whole-example) |

**No program needs the Hub.** It is one provider your program can offer beside its own. Keep what your program has, let the user
choose "Omni AI Hub" for each thing by itself (the chat, the voice, the hearing), and work on without it when it is not there.
[Part 8](#8-voices-and-hearing-from-the-hub) shows this for voices.

**The shortest good way.** In your settings the user picks only "Omni AI Hub". Beside it you show which model is in use (`in_use` of [`GET /v1/hub`](#5-see-what-the-hub-gives-you)) and a
button **Open in Omni AI Hub** ([`POST /v1/hub/open`](#open-the-hub) with `{ "page": "chat" }`). You need no list of models and no settings page for sizes and steps. Ask for `chat`, `vision`, `image`, `video`, `tts` or `stt` as
`model`: a workflow of ComfyUI that the user has chosen answers under the same word.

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
- `privacy` says where the words go, when it is known: `local` (they stay on the user's computers), or what the provider promises, `tee`, `private` or `anonymized`: [what these mean](providers.md#how-private-a-model-is). Missing means not known.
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
  "object": "hub", "version": "0.10.0", "one_choice": true,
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
- `one_choice`: every program gets the same models (see the next part). When it is missing, the Hub is older and each program can have its own.
- `own` is the model your program has for itself; null when everybody's choice answers, so always null with `one_choice`. No such field: an older Hub, without the
  calls of the next part.
- `settings` is what your program has set for itself, `can_set` what it may set (see the next part). `languages` are the short codes
  a voice or a hearing model of this computer knows; null when the Hub does not know. No such fields: an older Hub.
- `tools`: `status` is `ready`, `not_started` (it starts by itself with the first use), `starting`, `downloading`, `set_up` or
  `sign_in` (the user has a step left), `failed` (see `problem`), `off` or `not_installed`.
- The ready tools keep their `id`: `web-search`, `comfyui`, `calendar`, `news`, `files`, `browser`, `mail`. Look for the `id`, and call each tool by the `name` you find in its `tools`.
- `GET /v1/hub?check=true` first starts the tools you were given, so that `status` is what is true now. It can take
  20 seconds: use it on your settings page, not at every start.
- **Test for the fields, not for the version.** What is missing means an older Hub.
- Which models there are: `GET /v1/models`. Which voices: `GET /v1/audio/voices`.

### One choice for all programs

What the user has in use in the Hub answers every program. So two programs never push each other's model out of the graphics card, and the user chooses once. Do not
keep a name of a model in your settings: ask for `chat`, `vision` and so on each time. A request that names a certain model still gets exactly that one, but then the other programs wait while the models change places.

The user can turn this off in the Hub (**Connections**). Then `one_choice` is false, and each program can have models of its own.

### Change the model from your program

```http
PUT /v1/hub/abilities/chat
{ "model": "ollama-local/gemma4:e4b" }        or        { "model": null }        for everybody's choice again
```

It answers with that ability, as in the list. **With `one_choice` this changes the model for every program**, and `null` changes nothing; without it only your program changes. Do it only when the user
pressed something for it; the button **Open in Omni AI Hub** is simpler and shows them everything. The `id` is one of `GET /v1/models`
with that ability in its `services`. Errors: `400 unknown_model`, `400 invalid_request`, `403 not_allowed` (the user limited your
program), `403 not_a_program` (a key that several programs may share), `404 unknown_ability`. Let the user pick what costs money.

### Settings the Hub remembers for your program

The model is the same for all, these are only yours: your character keeps its own voice.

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
| `chat`, `vision` | `temperature`, `top_p`, `max_tokens`, `reasoning_effort`, [`context_length`](#how-much-a-model-reads-context_length) (in `/v1/chat/completions`) |
| `compact` | `keep_tokens`, `compact_threshold`, `target_tokens`, `language`, `instructions` |
| `images` | `size`, `quality`, `style`, `background`, `output_format`, `negative_prompt`, `steps`, `cfg`, `loras`, `improve` |
| `video` | `size`, `seconds`, `fps`, `quick`, `negative_prompt`, `steps`, `cfg`, `loras`, `improve` |
| `embeddings`, `rerank` | `dimensions`; `top_n` |

`400 invalid_setting` says what is wrong. A voice is kept for the provider that was in use when you set it: with another one the Hub
chooses again, and your voice is back when that provider is. The user sees all this under Connections and can make the Hub forget it.

### Open the Hub

`POST /v1/hub/open` brings the window of the Hub up. It takes the focus: call it only when the user asked for it.

| `page` | Opens |
|---|---|
| `chat`, `vision`, `image`, `video`, `tts`, `stt`, `decision`, `embeddings`, `rerank` | where the model for it is chosen: for a button **Open in Omni AI Hub** |
| `tool:calendar`, `tool:` and any `id` from `tools` | that tool: its line, its settings when they are missing, or its installation |
| `tools`, `providers`, `downloads`, `tasks` | that page |
| `program` | the permissions of your program |
| nothing | the window as it is |

**Every button leads to the place it speaks about.** Beside Speech send `tts`, beside Calendar `tool:calendar`, never the bare window: the user pressed it there to do something there.
When the Hub is closed, start it, wait until `GET /health` answers, then send the page; the Hub keeps it until its window is ready.

An older Hub answers `400` to a page it does not know: try `program` then, and at last no page. When your window gets the focus again, ask `GET /v1/hub` for the new `in_use`.

### A page for the Hub in your settings

The user should not have to look for things in two programs. Give the Hub one tab of its own, filled from `GET /v1/hub?check=true` when it opens and when your window gets the focus again:

| Part | Shows | Does |
|---|---|---|
| Connection | connected or not, the version | connect, **Open in Omni AI Hub**, disconnect |
| Models | one row for each of `abilities` that you use: `in_use`, `problem` | the choice is `PUT /v1/hub/abilities/{id}`. With `one_choice` say beside it that it changes for every program |
| Voice and hearing | your own `settings`, the voices by language | the same call with `settings` |
| Tools | **every** entry of `tools`: name, `about`, `status`, a switch that shows `given` | on: `POST /v1/hub/requests` with `{ "tool": id }`; the user says yes once in the Hub. Off: `DELETE /v1/hub/tools/{id}` |

- Build the list of tools from the answer, not from ids you know: then a tool that the user adds to the Hub later is there by itself.
- `DELETE /v1/hub/tools/{id}` answers `204`. It takes the tool, and "Always allow", only from your program; the Hub and the others keep it. `404`: an older Hub, open its page `program` instead.
- `set_up` and `sign_in` mean that a step is left for the user: show **Open in Omni AI Hub**, which sends `tool:` and the `id`. Keys and passwords are typed only there.
- What is switched on here must also reach your model: put the tools of `/mcp` in its request ([part 7](#7-use-the-shared-tools)), and let it take enough steps. A browser needs about 15 for one thing.
- When a tool of the Hub and one of your own do the same, offer the model one of them.

### Say that your program is open, and what it needs

The Hub keeps a model in memory while a program needs it, and gives the memory back when none does. For that it has to know two things: that you are open, and when a conversation begins and ends.

```http
GET /v1/hub/presence                                      hold it open while your program runs
PUT /v1/hub/presence   { "needs": ["chat", "stt", "tts"] }     each time that changes; [] when you are idle
```

**The connection** is an event stream (`text/event-stream`) that only says `: here` every 15 seconds. Read it and throw it away. When it closes, the Hub knows that your
program is gone, also after a crash, so there is nothing to send at the end.

- Open it once your program is connected, with **no time limit for reading**, one for the whole program. It closed? The Hub was closed or started again: find it again, open a new
  one and send your needs again, not more often than every few seconds. Never start the Hub for it.
- `404`: an older Hub, do without. `405` to `PUT`: it knows only the connection. `403 not_a_program`: a key that several programs may share.

**What you need** is the whole list each time, with the `id`s of `abilities`. `204` is the answer; `409 not_open`: hold the connection first.

| Moment | Send |
|---|---|
| Your program starts, or nothing happens | `{ "needs": [] }` |
| A spoken conversation begins: a button, a wake word, a call | `{ "needs": ["chat", "stt", "tts"] }` |
| It ends: hung up, "stop", or silence for as long as you decide | `{ "needs": [] }` |
| A written conversation | nothing, or `["chat"]` while the user writes in it |
| A picture or a video | nothing: the request says it. `["images"]` only while the user makes one after another |

- **What begins is loaded at once**, so that the first word does not wait. When you will ask for a certain voice or model, name it, so that this one is loaded: `"models": ["supertonic/supertonic-3"]`.
- While it is on your list a model stays, also when nobody says a word for an hour.
- **What ends leaves 20 seconds later**, unless another open program needs it. What is at work is never cut off.
- A single request outside of your list is always answered. Its model stays five minutes after it for chat, two for voices, hearing, pictures and videos.
- Models for decisions, embeddings and reranking are small: they stay while your program is open.
- **Listen for a wake word with something of your own**, not with `stt` of the Hub: else the hearing model never rests.
- A program that never sends `needs` keeps what it has used until it closes. One without a connection keeps it for as long as the user has set under **Hardware Usage**, "Leave the memory when idle".
- Models the Hub was never asked for are not touched. With "One model for each thing" turned off, those in Ollama and LM Studio are left alone.

### When several programs ask at once

Nobody is refused: the Hub puts the questions in a line, and yours waits until its turn comes. You do nothing for it.

- Chat models on this computer take turns. Questions for the same model go on together, as many as its engine answers at once (Ollama one, unless `OLLAMA_NUM_PARALLEL` says more; LM Studio four). Another model
  waits until the one before has finished its answers; only then does the Hub change them. An answer is never cut off for somebody else.
- The program that had its turn longest ago comes first, so one that sends twenty questions does not stand before the others.
- Pictures and videos wait in ComfyUI in the same way, one after another. Voices, hearing, decisions and embeddings wait for nobody, so a spoken conversation goes on. Online models are not in the line.
- **Give a question time.** The first word comes after the wait: set no limit under a few minutes for it. `GET /v1/hub/tasks` says `"state": "waiting"` while it stands in the line: show "Waiting for its turn".
- `503 server_busy` comes only after ten minutes in the line, or when a hundred wait. Try again later.
- **Read the answer to its end, or close the connection.** Closing it frees the place at once, also while you wait.

## 6. Get and control models

As with Ollama or LM Studio, but one way for all of them: your program can show every model that can be had, have one downloaded,
load it, unload it and say how much it reads. `404` for `/v1/hub/models` means an older Hub.

### What there is

`GET /v1/hub/models` lists what runs on this computer: what is here already, and what can be downloaded.

```json
{ "object": "list", "may_download": false,
  "engines": { "ollama": { "answers": true, "any_name": true }, "lmstudio": { "answers": false, "any_name": true }, "comfyui": { "answers": true, "any_name": false }, "hub": { "answers": true, "any_name": false } },
  "data": [{ "id": "piper/piper", "object": "model", "name": "Piper", "about": "…", "services": ["tts"], "languages": ["bg", "de", "en"], "engine": "hub",
    "size": 63200000, "fit": "fits", "installed": false, "model": null, "usable": false }] }
```

| Filter | |
|---|---|
| `?service=` | `chat`, `vision`, `tts`, `stt`, `image`, `video`, `decision`, `embeddings` |
| `?language=` | `bg`: voices and hearing that know it, and those that do not say |
| `?search=` | words in the name or the text |
| `?installed=` | `true` or `false` |

- `id` is what you ask for below. `model` is what you send in a request; null until it is on in the Hub. `usable`: your program can use it now.
- `size` is in bytes, 0 when not known. `fit` is `fits`, `slower` (a part goes to the memory of the computer), `too_big` or `""`.
- `any_name`: that program takes names that are not in the list too: `ollama/<name>` for everything in [Ollama's library](https://ollama.com/library),
  `lmstudio/<name>` for LM Studio's. `answers` is false when it is not running or not installed: tell the user to start it.
- `may_download`: the user has allowed your program to download without a question.

### Find more on Hugging Face

`GET /v1/hub/models/find?search=qwen&service=chat` looks on Hugging Face for models that Ollama and LM Studio can run.

```json
{ "object": "list", "next": "…", "data": [{ "id": "hf.co/unsloth/Qwen3-4B-GGUF", "name": "Qwen3 4B", "by": "unsloth", "downloads": 120000, "license": "apache-2.0",
  "context": 40960, "parameters": 4022468096, "services": ["chat"], "best": "Q4_K_M",
  "sizes": [{ "tag": "Q4_K_M", "size": 2514000000, "fit": "fits" }] }] }
```

- `service` is `chat`, `vision` or `embeddings`; `order=newest` puts the new ones first; `fits=true` gives only those that fit whole on the graphics card. For the next page send `next` back as `&next=…`; empty means that was all.
- To download one: `"model": "ollama/"` or `"lmstudio/"` + `id` + `":"` + a `tag`, so `ollama/hf.co/unsloth/Qwen3-4B-GGUF:Q4_K_M`. `best` is the tag for this computer.
- `size` here is counted, not exact, and `fit` leaves room for a conversation of 8K tokens. Models whose makers ask for an account first are left out. `502` means Hugging Face does not answer.

### Models with scores

`GET /v1/hub/models/rated` lists chat models with two scores, so that your user sees which one stayed clever after its refusals were taken out.

```json
{ "object": "list", "read_at": 1798700000, "source": "all-uncensored-ai by 51bodila (MIT), scores from the UGI Leaderboard", "source_page": "https://…", "scores_page": "https://…",
  "data": [{ "id": "hf.co/mradermacher/gemma-3-12b-it-abliterated-GGUF", "name": "gemma 3 12b it abliterated", "by": "grimjim", "uncensored": true,
    "knows": 18.65, "free": 39.32, "answers": 9.1, "original": "", "original_knows": null, "services": ["chat", "vision"], "best": "Q4_K_M",
    "sizes": [{ "tag": "Q4_K_M", "size": 7300000000, "fit": "fits" }] }] }
```

- `knows` (NatInt) is knowledge and reasoning, `free` (UGI) how freely it answers, `answers` how many questions of 10 it does not refuse; null = not measured.
- `uncensored` means only that it refuses less. `original` and `original_knows`: the model it was made from, where the list has it.
- The list belongs to others: show `source` where you show it. The Hub reads it once a week. The scores say nothing about tools or pictures, and the licence is on the `page` of the model.
- Download one like those above: `"ollama/"` or `"lmstudio/"` + `id` + `":"` + `tag`.

### Download

```http
POST /v1/hub/requests
{ "model": "ollama/gemma4:e4b" }        or        { "model": "piper/piper", "language": "bg" }
```

For Piper every voice is a file of its own, for Pocket TTS every language: say the `language`, or the `voice`, to have the right one. The Hub downloads it, adds what
is missing (such as Ollama as a provider) and turns the model on. It is not put in use for anybody: choose it with
[`PUT /v1/hub/abilities/{id}`](#change-the-model-from-your-program), or let the user do it.

**The user is asked in the window of the Hub**, and can answer **Always allow**: from then on models and voices for this computer come
without a question, until the user turns it off in Connections. A model that is too big for the computer is refused.

`202` answers `{ "request": "123", "status": "waiting" }`, or `working` when no question is needed. `"status": "done"` with
`"request": null` means it is here already. Then ask `GET /v1/hub/requests/123` every second or two:

```json
{ "request": "123", "status": "working", "problem": "", "progress": { "done": 1200000000, "size": 6580000000, "waiting": false, "note": "", "can_stop": true } }
{ "request": "123", "status": "done", "problem": "", "model": "ollama-local/gemma4:e4b" }
```

- `progress` is there only while something is being downloaded. `size` can be 0 at first. `waiting`: another download goes first.
- `model` at the end is the name for your requests.
- `DELETE /v1/hub/requests/123` takes the question back, or stops the download. LM Studio's own cannot be stopped from outside (`can_stop` is false).

Errors: `400 unknown_model`, `too_big`, `unknown_language` or `invalid_voice`; `503 engine_not_running` (Ollama or LM Studio does not answer).
Your program cannot delete models: the user does that.

### Whole workflows of ComfyUI

ComfyUI brings many ready workflows: upscale a picture, change its background, turn it into a video, and so on. The Hub sets one up with everything
it needs, and then it is a model like any other. `GET /v1/hub/workflows?task=image-to-video&search=wan` lists those that can be had.
`service` is `images` or `video`; `task` is `text-to-image`, `image-edit`, `upscale`, `controlnet`, `inpaint-outpaint`, `text-to-video`, `image-to-video` or
`first-last-frame`. Every filter may be left out:

```json
{ "object": "list", "data": [{ "id": "comfyui/ready/video_wan2_2_14B_i2v", "name": "Wan 2.2 14B Image to Video", "about": "…", "service": "video", "task": "image-to-video", "tags": ["Image to Video", "Wan2.2"],
  "pictures": 1, "size": 38010460570, "missing": 9500000000, "fit": "slower", "have": false, "model": null }] }
```

- `pictures` is how many it cannot do without. `size` is all of its files, `missing` about how much of that is not on this computer yet (0: only to be turned on).
  `model` is what you send in a request; null until it is set up.
- `GET /v1/hub/workflows/picture?id=comfyui/ready/video_wan2_2_14B_i2v` gives a small picture (WebP) for your list. It asks for your key, as every request does.
- To have one: `POST /v1/hub/requests` with `{ "model": "comfyui/ready/video_wan2_2_14B_i2v" }`, exactly as for a [download](#download). The user is asked; the answer, the progress and
  `DELETE` are the same. At the end `model` is its name, such as `comfyui/workflow/Wan 2.2 14B Image to Video`.
- An empty list means that the user has no ComfyUI on this computer yet, or one that brings no workflows. Only workflows that take words and pictures are in it, and none that need nodes of others. The window of the Hub has a bigger catalogue, with those of the community, for the user to choose from.

### Load, unload, what is loaded

```http
POST /v1/hub/load      { "model": "ollama-local/gemma4:e4b", "context_length": 16384 }
POST /v1/hub/unload    { "model": "ollama-local/gemma4:e4b" }
GET  /v1/hub/loaded
```

- `load` answers when the model is in memory, which can take a minute. You do not have to call it: a question loads the model by itself.
  Call it when the user opens a chat, so that the first answer is quick. `model` can also be a word such as `chat` or `tts`.
- `load` and `unload` are for models that are on and run on this computer (`400 not_local` for the others). `409 busy`: it is answering somebody now.
- `loaded` gives `data` with `model`, `name`, `program`, `about`, `card_bytes` and `ram_bytes`, and `card` with `total` and `used`. `model` is null for one that
  is not yours to use.
- A model may run on another computer of the user: its provider has a name of its own, such as `ollama-2/gemma4:e4b`, and is used in the same way. `load` and
  `unload` reach it there; `loaded` shows only this computer.
- The memory is shared by all programs: the Hub makes room by itself when another model is needed.
- **While ComfyUI makes a picture or a video on this computer** the models of Ollama and LM Studio, the voices and the hearing leave the card, except one
  that is answering, and are loaded again as soon as it is ready. You do nothing for it. A question meanwhile is answered, but slowly: better wait with it. Voices and
  hearing that the user has set to Automatic answer from the processor meanwhile.

### What you have asked for and is not ready yet

```http
GET    /v1/hub/tasks
DELETE /v1/hub/tasks/17
```

- `data` has `id`, `kind` (`chat`, `images`, `video`, `tts`…), `model`, `state`, `started_at` and `seconds`. `state` is `waiting` while [it stands in the line](#when-several-programs-ask-at-once), then
  `running`. Only your own tasks are in it, never those of other programs.
- `progress` is there while ComfyUI makes a picture or a video, else `null`: see [how far it is](#how-far-it-is).
- `DELETE` stops one. The user can do the same under **Active Tasks**. The request then ends with `400` and the code `stopped`: do not send it again by yourself. An answer that is being written simply
  ends without its last event, and a video becomes `failed`.
- A video of an online provider is not in the list once the provider has taken it: ask `GET /v1/videos/{id}` for it.

### How much a model reads: `context_length`

In tokens, 512 to 2000000. For one request it goes into the body of `/v1/chat/completions`; for all of yours, into your settings:

```http
PUT /v1/hub/abilities/chat
{ "settings": { "context_length": 16384 } }
```

- **Ollama:** the Hub keeps an entry of its own there, `omni-context/…`, with the same files, so it takes no place on the disk. The `model` in the answer
  is that entry; `x-omni-model` has the name you know.
- **LM Studio:** a model that is loaded with less is loaded again.
- **Online providers** have no such setting: it is left out.
- Bigger takes more memory and is slower. Two programs with different sizes make the model load again each time they take turns, so set it only when you need it.

### Tools and providers

```http
POST /v1/hub/requests
{ "tool": "browser" }        or        { "provider": "kokoro" }
```

with an `id` from `GET /v1/hub`. The window of the Hub asks the user, and after a yes the Hub installs it, turns it on and, for a
tool, gives it to your program. A provider that needs a key opens its page: the user types the key there, never in your program.
**Always allow** covers providers that run on this computer, never a tool or one that is online.

The answers are the same as for a model. Ask `GET /v1/hub/requests/123` every second or two:

| `status` | |
|---|---|
| `waiting` | the user has not answered (five minutes at most) |
| `working` | it is being downloaded or started |
| `needs_user` | a key, a sign-in or a setting is left to do in the Hub |
| `done` | ask `GET /v1/hub` again |
| `failed` | see `problem` |
| `denied`, `expired` | stop, and do not ask again by yourself |

Ask only when the user presses a button.

## 7. Use the shared tools

They speak MCP (Streamable HTTP) at `http://127.0.0.1:<port>/mcp`, without `/v1`, with the same key. Every MCP library can use
it: `tools/list` gives the tools your program was given, `tools/call` uses one. Without a library send JSON-RPC with
`Accept: application/json, text/event-stream`; no session is needed.

1. Put the tools of the Hub and your own in `tools` of the chat request.
2. When the model calls one whose name came from the Hub, send it to `/mcp`; run your own yourself.
3. Give the answer back to the model. A refusal or an error is an answer too (`isError`), written for the model.

The Hub asks the user before a tool is used, unless they chose "Always allow this one" for your program: wait at least three
minutes for an answer. Do not ask a second time yourself.

**Show the sources.** A model may leave out where the news or a page of a search comes from, or write a link wrong. So the answer of
`tools/call` has them apart, read by the Hub from the tool itself:

```json
{ "content": [{ "type": "text", "text": "…" }],
  "_meta": { "omni-ai-hub/sources": [{ "title": "…", "url": "https://…", "from": "BBC News", "published": "Thu 31 Dec 09:12" }] } }
```

Put them under the answer as links. `published` is `""` when it is not known, and there is no `_meta` when the tool gave no links.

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
- **If the voice fails**, also one your request names, its backups speak, and after them Pocket TTS, which comes with the Hub, or Piper for a
  language that is not here in Pocket TTS. `x-omni-model` says who spoke. So do not build a fallback of your own (from 0.11.0).
- `language` (`"bg"`, `"pt-BR"`) says it for sure. Send it when you know it: two words are hard to tell.
- A person with one voice in all languages: `supertonic/supertonic-3`, whose voices speak 31. Characters: `kitten/kitten-tts-2-mini`, with a
  grandmother, an officer, a blues singer and others. A person with a voice of their own in a request: name `model` and `voice`.
- `pcm` is 24 kHz, 16 bit, one channel. `mp3` and `pcm` begin with the first sentence: play while you read. To interrupt, close the
  connection.
- Voices: `GET /v1/audio/voices?model=tts`. Each has `language`, or `languages` when it speaks many. Show `note`: it is a condition of
  its licence.

### Every voice, by language

The user knows the languages, not the makers of voices. `GET /v1/hub/voices?language=bg` lists the voices of **all** voice models that are on:

```json
{ "object": "list",
  "data": [{ "id": "F1", "name": "F1", "gender": "female", "languages": ["bg", "de", "en"], "model": "supertonic/supertonic-3",
    "provider": "Supertonic", "local": true, "free": true, "installed": true }],
  "silent": [{ "model": "elevenlabs/eleven_v3", "message": "ElevenLabs did not answer in time." }] }
```

- To speak with one send its `model`, its `id` as `voice`, and the `language`. This changes nothing for the other programs.
- `languages` are short codes, and null when nobody says what the voice speaks. Such voices stay in the list with every `language`: show them apart.
- `local: false` means that the text goes to the internet, `free: false` that it may cost money. `installed: false`: it is downloaded with the first sentence.
- `silent`: models whose voices could not be listed now. The others are there.
- Voices that are not on this computer yet: `GET /v1/hub/models?service=tts&language=bg` ([part 6](#6-get-and-control-models)).
- `404` means an older Hub: use `GET /v1/audio/voices`, which knows only the model in use.

### A voice from a recording

Only MOSS copies a voice on this computer; Pocket TTS, Kokoro, Piper, Supertonic, Kitten, Edge and TikTok speak with their own voices. With MOSS (`moss/moss-tts-nano`, [install it](#download) if it is missing) your program can have voices of its own:

```http
POST /v1/audio/voices            multipart: name, file (5 to 20 seconds of one person speaking), consent=true
→ { "id": "own-1a2b3c4d", "name": "Mira", … }

DELETE /v1/audio/voices/own-1a2b3c4d
```

- Only your program sees and uses it. It speaks the 20 languages of MOSS.
- **`consent=true` means that the person whose voice it is agrees.** Ask your user for that each time; never send it by yourself.
- The recording is not kept. `400` when it is no sound or the consent is missing, `409 not_installed` without MOSS.

### Hear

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

## 9. Chat and vision

`POST /v1/chat/completions` takes and answers what OpenAI's does: `messages`, `stream`, `tools`, `temperature`, `response_format`
and the rest go on to the model as you send them. What a model does not know, its provider ignores or refuses.

```http
POST /v1/chat/completions
{ "model": "chat", "stream": true, "messages": [{ "role": "user", "content": "Hello!" }] }
```

**`model`, everywhere**

| You send | Who answers |
|---|---|
| nothing, or a word: `chat`, `vision`, `image`, `tts`, `stt`, `decision`, `embeddings`, `rerank`, `video` | what your program has chosen for it, else what the user has. If it fails, its backups |
| `ollama-local/gemma4:e4b`, an `id` of `GET /v1/models` | only this one. It is never quietly swapped for another, except a voice that cannot speak ([Pocket TTS or Piper](#8-voices-and-hearing-from-the-hub) does). If it is gone from the Hub, a connected program gets what the user has in use, for chat, pictures and hearing (with `one_choice`; `404` before 0.11.0) |
| a name the user made up, such as `fast` | the models the user put behind it |

- The answer's header `x-omni-model` says which model it was, `x-omni-attempts` how many were asked.
- **A stream** is `data: {…}` lines that end with `data: [DONE]`. Without that last line the answer was cut: say so. To stop it, close
  the connection. For the tokens used send `"stream_options": { "include_usage": true }`.
- **A model that thinks** sends its thoughts first, in `reasoning` (some providers: `reasoning_content`) beside an empty `content`. Show
  that it is thinking. A small one sometimes stops there: an empty answer is possible, above all after a tool. Then ask once or twice more with
  a last message such as *"Your last answer was empty. Call the tool, or answer in words."*, for Ollama also with `"reasoning_effort": "none"`.
- **Pictures:** put them in the message, and the model for vision answers by itself, also when you ask for `chat`. Send the picture
  itself, not a link: a model on this computer cannot open one.

```json
{ "messages": [{ "role": "user", "content": [
  { "type": "text", "text": "What is in this picture?" },
  { "type": "image_url", "image_url": { "url": "data:image/jpeg;base64,/9j/4AAQ…" } }] }] }
```

- The Hub remembers no conversation: send the earlier messages each time. When there are too many, [make them shorter](#make-a-long-conversation-shorter).
- `POST /generate` is for one question: `{ "prompt": "…", "system": "…" }` gives `{ "text": "…", "model": "…" }`.
- `POST /v1/responses` (Codex) and `/v1/messages` (Claude Code) work only with providers that speak them; others answer
  `400 unsupported_format`. For your own program use chat completions.

### Make a long conversation shorter

A model can read only so much. Before the conversation is too long, let the Hub sum up its older part:

```http
POST /v1/hub/compact
{ "messages": [ … all of them … ], "context_length": 32768 }
```

```json
{ "object": "hub.compaction", "compacted": true, "messages": [ … ], "summary": "…", "summarized_messages": 84,
  "tokens_before": 24100, "tokens_after": 14200, "model": "ollama-local/qwen3:4b-instruct-2507-q4_K_M", "usage": { … } }
```

Go on with `messages` in place of yours. System messages and the newest ones stay word for word; between them there is one message with
the summary. **You can send this before every question:** below the threshold it comes back at once as it was, with `"compacted": false`,
and no model is asked.

| Field | |
|---|---|
| `messages` | the whole conversation, as for chat |
| `context_length` | how much the model you chat with reads. Then the Hub begins at 70 % of it and leaves about half |
| `compact_threshold` | begin only from so many tokens. Without it and without `context_length`: always |
| `keep_tokens` | how much of the newest stays word for word. Without `context_length`: 8000 |
| `target_tokens` | about how long the summary may be |
| `previous_summary` | a summary you keep yourself, outside of the messages. What is new is joined to it |
| `instructions` | what matters to you: `"Keep promises and feelings between the characters."` |
| `language` | of the summary, `"en"`. Without it: the language of the conversation |
| `model` | without it the one the user chose for this, else the one for chat |

- Tokens are estimated, without the tokenizer of the model: leave some room.
- A summary from before is found in the messages and joined, so do not take it out.
- **Nothing is lost on an error:** you get an error and no messages; go on with yours. Keep the originals if your user may want to read them.
- The Hub keeps nothing. It is not a memory: facts to remember for other conversations are your program's to store.
- **Room on the graphics card:** when the model for this does not fit beside those that are loaded, the Hub unloads what it must, never one
  that is answering, and loads them again afterwards, also after an error. With a small model there is room for both, and nothing moves.

## 10. Pictures

```http
POST /v1/images/generations
{ "model": "image", "prompt": "A lighthouse in the fog, oil painting", "size": "1024x1024", "n": 1 }
```

The answer is always `{ "created": …, "data": [{ "b64_json": "…", "id": "pic_…", "seed": 42 }] }`, never a link, whatever the provider sends. `seed` is there for ComfyUI: send the same
one with the same words and settings and the same picture comes back. Show it, so that the user can go on from a picture they like.

- `n` is 1 to 10. For ComfyUI also `negative_prompt`, `seed`, `steps`, `cfg`; for providers that speak OpenAI's words `quality`,
  `style`, `background`, `output_format`. What does not fit the model in use is left out.
- **LoRAs** (ComfyUI): small files that teach a model a style or a character. Without a word from you those the user turned on for the
  model are used. To choose: `"loras": ["ink-style", { "id": "my-hero", "strength": 0.8 }]`; `[]` means none. `GET /v1/hub/loras`
  lists them, so your program can let the user pick for each picture: `id`, `for` (the kind of model), `on`, `strength`, `words`, `triggers`, `about` (what it does, may be empty), `picture`, `new_only`. One for another kind of model is an error `400`.
  One with `new_only` is used for new pictures and videos from words; naming it for a change to a picture is an error `400`.
  **Trigger words** wake a LoRA. The Hub puts its usual ones (`words`) before the prompt. `triggers` are all that it knows: show them as little buttons and send
  what was chosen, `{ "id": "my-hero", "words": ["red cloak"] }`; `[]` adds none. When `picture` is true, `GET /v1/hub/loras/picture?id=my-hero` gives a small one.
  **Let the chat model choose**, for new pictures, changes and videos: `"loras": "auto"`, or `["auto", "my-hero"]` to add to your own. It reads what each LoRA does, takes at most three that clearly fit
  the prompt, and writes their trigger words. It never takes one with `new_only` by itself, and when nothing fits none is added. With a chat of your own, give your model the
  list of `GET /v1/hub/loras` instead, and let it name them in its call.
  `loras` can also be [remembered](#5-see-what-the-hub-gives-you) with the other settings for `images`.
- **Change a picture:** `POST /v1/images/edits` as OpenAI's form (`image`, or `image[]` up to ten, and `prompt`), or as JSON with
  `"images": ["data:image/png;base64,…"]` (or `[{ "image_url": "data:…" }]`). No links and no `mask`: say in words what to change. It needs a model that can do it.
- **Go on from a picture:** each picture has an `id` in the answer. Instead of sending it again write `"images": ["pic_…"]`, or `["last"]` for the
  newest one your program was given. They work for `image` of a video too. The Hub keeps about the last forty in its memory until it is
  closed; then comes `404 picture_not_found`, so keep the picture and send it.
- **New, or a change?** Do not let a model guess. Show the user what the next words work on: nothing (then `/v1/images/generations`), or one of the
  pictures they made or gave you (then `/v1/images/edits`). After each picture take the new one, so that they can go on from it.
- **Better prompts:** `"improve": true` lets the chat model in use correct the words and write them the way picture models like them: always the whole prompt, in English.
  It works for new pictures, changes and videos. What the model got is in `revised_prompt`: show it. When it does not work, the words stay as
  they were. Without `improve` your prompt is not touched. Offer it as a switch; it can be
  [remembered](#5-see-what-the-hub-gives-you) for `images` and `video`. To show the words before anything is made: `POST /v1/hub/improve` with
  `{ "text": "a lihgthouse in the foog", "for": "picture" }` answers `{ "text": "…", "model": "…" }`. `for` is `picture`, `change`, `video`,
  `video_from_picture`, or `message` for a chat message, which stays in its language. With `auto` the chat model sees by the words which of them is meant and begins
  with "Make a picture: ", "Change the picture: " and so on; send `"has_picture": true` when one is chosen. The prompt is written the way the image model in use likes it;
  `"with": "comfyui/…"` names another one. `loras` in the answer are those that fit, ready for your request.
- On this computer the first picture can take minutes while the model is loaded. Show that it works, and set no short time limit.

### What can be set for a model

Each model takes other things. Ask before you build your settings, and again when the user chooses another model:

```http
GET /v1/hub/models/options?model=comfyui/z_image_turbo_bf16        `image` or `video` for the one in use
```

```json
{ "model": "comfyui/z_image_turbo_bf16", "service": "images", "sizes": { "normal": { "square": "1024x1024", "wide": "1216x832", "tall": "832x1216" }, "large": { "square": "1536x1536" } },
  "n": 10, "seed": true, "steps": { "min": 1, "max": 30, "usual": 8 }, "cfg": { "min": 1, "max": 15, "usual": 1 }, "negative_prompt": true, "loras": "z-image",
  "makes_new": true, "from_picture": false, "pictures": 0 }
```

- **What is missing, or is false, cannot be set: do not show it.** `sizes` are ready values for `size`; empty means the size is that of the picture you give. `seconds` and `fps` are there for videos.
- `best` is what a video model was made for, such as `{ "size": "832x480", "seconds": 5 }`. More takes many times longer and often looks worse: warn the user. `most_frames` is the most pictures
  of one video, so with more `fps` it is over sooner.
- `about` says in a few words what the model is good for, when that is known: give it to a chat model that has to choose.
- `loras` is the kind of model: show those of `GET /v1/hub/loras` with the same `for`. Without it the model takes none.
- `pictures` is how many it cannot do without, `makes_new` whether words alone are enough, `from_picture` whether it takes a picture at all.
- `404 model_not_found` when nothing is chosen, or the `model` is not known.

## 11. Videos

They take minutes, so you start one and ask for it:

```http
POST /v1/videos                 { "prompt": "The fox runs into the forest", "seconds": 3 }
GET  /v1/videos/vid_…           "status", every few seconds
GET  /v1/videos/vid_…/content   the file, when it is "completed"
POST /v1/videos/vid_…/cancel    only one that is made on this computer
```

`status` is `queued`, `pending` or `in_progress`, then `completed`, `failed` (see `error`) or `expired`. Treat a word you do not know as
"not ready yet". To begin from a picture send it as `image` (`data:image/png;base64,…`); this works with the models on this computer. A workflow that needs several, such as
a first and a last one, takes them in this order as `images`. To go on from an
earlier video, send its last frame. A video cannot be changed. `"improve": true` corrects the prompt first, as for [pictures](#10-pictures). What can be set for the model: [the same request as for pictures](#what-can-be-set-for-a-model). What else can be sent: [Videos](videos.md#for-programs). Online one can cost a few dollars: ask the user every time.

### How far it is

For one made on this computer `GET /v1/videos/{id}` also has `progress`, the percent of the whole, and

```json
"progress_details": { "stage": "making", "percent": 49, "step": 2, "steps": 2, "part": 1, "parts": 2, "left_ms": 9000 }
```

`stage` is `loading` (the model is being read, this can take a minute the first time), `making` or `finishing`. `left_ms` is a guess, and `null` while there is none. Both are missing or `null` when nothing is known.

### A quick clip from a picture

For a character that waves, smiles or sends a heart: a small video of two seconds, in the shape of the picture. Good for an AI companion that answers with a short clip.

```http
POST /v1/videos   { "quick": true, "image": "data:image/png;base64,…", "prompt": "She smiles and makes a heart with her hands towards the camera. The camera does not move." }
```

- `quick` works with the video model in use, or with `model`. It needs one on this computer that starts from a picture, such as Wan 2.2 14B Image to Video. `size`, `seconds` and all else still win when you send them.
- One movement for each clip, in a short English sentence, and "The camera does not move." Other good ones: "She waves with one hand and smiles.", "He nods and gives a thumbs up.", "She blows a kiss towards the camera."
- Start from a picture where the hands and the face can be seen. Send the same picture each time, so that the character stays the same.
- On an RTX 5080 (16 GB) with the LoRAs for four steps it took 24 seconds, and 40 when the model had to be loaded. Without these LoRAs it takes many times longer. Do not let the conversation wait: say something first, and
  show the clip when it is `completed`. For movements that come often, make the clips once and keep them.
- It has no sound.

## 12. Decisions, embeddings, reranking

**A decision model** writes no text. It gets a situation and questions, and gives each allowed answer a probability, in a fraction
of a second. Good for "which mood", "is a tool needed", "is this worth remembering":

```http
POST /v1/decisions
{ "state": "The user wrote: I missed you!",
  "questions": {
    "mood": { "type": "choice", "instructions": "How does the character feel?", "criteria": { "happy": "Glad, warm", "sad": "Hurt, lonely" } },
    "remember": { "type": "noul", "instructions": "Is this worth remembering?" } } }
```

```json
{ "answers": { "mood": { "type": "choice", "choice": "sad", "probabilities": { "happy": 0.13, "sad": 0.87 }, "confidence": 0.73 },
               "remember": { "type": "noul", "noul": 0.83 } } }
```

`noul` is a yes-or-no question: the number is how sure the yes is. Other types: [recommendations](recommendations.md#decisions).

**Embeddings:** `POST /v1/embeddings` with `{ "input": ["one text", "another"] }`, as OpenAI's. Keep the name from `x-omni-model` with what you store:
numbers of two models cannot be compared, and the user may change the model. Name the model to be sure.

**Reranking:** `POST /v1/rerank` with `{ "query": "…", "documents": ["…", "…"], "top_n": 3 }`.

These two have no model until the user chooses one: look at `usable` in `GET /v1/hub`.

**Short addresses**, the same requests with the same key: `/chat`, `/vision`, `/decision`, `/embed`, `/compact`, `/image`, `/tts`, `/stt`, `/generate`.

## 13. Errors and limits

Every error is `{ "error": { "message": "…", "type": "…", "code": "…" } }`. `message` is written for people: show it. Decide by the
status and `code`. (`/v1/messages` answers in Anthropic's shape.)

| Status | `code` | What to do |
|---|---|---|
| 400 | `invalid_…`, `unknown_…`, `unsupported_…` | the request is wrong, or this model cannot do it: do not repeat it |
| 401 | `invalid_api_key`, and the message speaks of Omni AI Hub, Connections | your key is no longer valid: forget it, show Connect |
| 401 | `missing_api_key`, or `invalid_api_key` that names a provider | the provider's key, not yours: keep yours, offer to open the Hub |
| 402 | `monthly_limit` | the limit the user gave your program |
| 402 | `insufficient_quota` | the user's account at the provider is empty |
| 403 | `app_disabled`, `not_allowed` | the user turned your program off, or does not give it this. Keep the key |
| 403 | `origin_forbidden` | you ask from a web page: ask from the main process |
| 404 | `model_not_found`, `provider_not_found` | nothing is chosen for this, or the model is gone: offer to open the Hub |
| 409 | `busy` | the model you want to unload is answering somebody: try again in a moment |
| 413 | `too_large` | a recording over 25 MB |
| 429 | `rate_limited`, `too_many_requests` | wait, then try again |
| 502, 503, 504 | `upstream_…`, `comfyui_not_running`, `local_…` | the provider or program behind the Hub does not answer. Try again later |
| no connection | | the Hub is closed: [part 1](#1-find-omni-ai-hub) |

To tell the two kinds of 401 apart without reading the message, ask `GET /v1/models`: it answers `401` only when your own key is wrong.

**Backups are the Hub's work.** When the user has set some, they were already asked before you get the error. A picture, a voice or a
video that may have been made is not asked for a second time, because it may have been paid for: do the same.

| Limit | |
|---|---|
| One request | 40 MB, with the pictures in it |
| One recording | 25 MB |
| A chat answer that is not a stream | five minutes. Long ones: use `stream` |

## 14. A whole example

Node 22, no packages. It finds the Hub, connects once, and prints an answer as it is written. In your own program keep the key
in the key store of the system; here it is only shown how it is got.

```js
import { readFile } from 'node:fs/promises';
import { spawn } from 'node:child_process';
import { homedir } from 'node:os';
import { join } from 'node:path';

const wait = (ms) => new Promise((done) => setTimeout(done, ms));

async function hubFile() {
  const folder = process.platform === 'win32' ? join(process.env.APPDATA, 'OmniAIHub')
    : process.platform === 'darwin' ? join(homedir(), 'Library/Application Support/OmniAIHub')
    : join(process.env.XDG_CONFIG_HOME || join(homedir(), '.config'), 'omni-ai-hub');
  return JSON.parse(await readFile(join(folder, 'hub.json'), 'utf8').catch(() => '{}'));
}

/** The address of the running Hub, or null. */
async function findHub() {
  const { port = 16664 } = await hubFile();
  const root = `http://127.0.0.1:${port}`;
  const about = await fetch(`${root}/connect`, { signal: AbortSignal.timeout(1000) }).then((r) => r.json()).catch(() => null);
  return about?.app === 'Omni AI Hub' && about.connect === 1 ? root : null;
}

/** After the user has pressed your button. */
async function startHub() {
  const { exe } = await hubFile();
  if (!exe) return null;
  const child = spawn(exe, ['--hidden'], { detached: true, stdio: 'ignore' });
  child.on('error', () => {});
  child.unref();
  for (let i = 0; i < 40; i++) {
    const root = await findHub();
    if (root) return root;
    await wait(500);
  }
  return null;
}

/** Asks the user once. Gives the key; keep it in the key store of the system. */
async function connect(root) {
  const asked = await fetch(`${root}/connect`, {
    method: 'POST', headers: { 'content-type': 'application/json' },
    body: JSON.stringify({ id: 'your-program', name: 'Your Program' }),
  }).then((r) => r.json());
  if (asked.error) throw new Error(asked.error.message);
  for (;;) {
    const answer = await fetch(`${root}/connect/${asked.request}`).then((r) => r.json());
    if (answer.status === 'allowed') return answer.api_key;
    if (answer.status !== 'waiting') throw new Error(`Not connected: ${answer.status ?? answer.error?.message}`);
    await wait(1000);
  }
}

async function chat(root, key, messages, onText) {
  const answer = await fetch(`${root}/v1/chat/completions`, {
    method: 'POST', headers: { 'content-type': 'application/json', authorization: `Bearer ${key}` },
    body: JSON.stringify({ model: 'chat', stream: true, messages }),
  });
  if (!answer.ok) throw new Error((await answer.json()).error.message);
  let rest = '', whole = false;
  for await (const part of answer.body.pipeThrough(new TextDecoderStream())) {
    const lines = (rest + part).split('\n');
    rest = lines.pop();
    for (const line of lines) {
      if (!line.startsWith('data:')) continue;
      const data = line.slice(5).trim();
      if (data === '[DONE]') whole = true;
      else onText(JSON.parse(data).choices?.[0]?.delta?.content ?? '');
    }
  }
  if (!whole) throw new Error('The answer was cut.');
}

const root = (await findHub()) ?? (await startHub());
if (!root) throw new Error('Omni AI Hub is not installed.');
const key = process.env.OMNI_KEY || (await connect(root));
await chat(root, key, [{ role: 'user', content: 'Say hello in one short sentence.' }], (text) => process.stdout.write(text));
```

With a library of OpenAI only the address and the key change. Python:

```python
from openai import OpenAI

hub = OpenAI(base_url="http://127.0.0.1:16664/v1", api_key="omni-…")
answer = hub.chat.completions.create(model="chat", messages=[{"role": "user", "content": "Hello!"}])
print(answer.choices[0].message.content)

with hub.audio.speech.with_streaming_response.create(model="tts", voice="auto", input="Hello!") as sound:
    sound.stream_to_file("hello.mp3")
```

**Before you ship**

- [ ] Your program works without the Hub, and when the Hub is closed in the middle of something.
- [ ] Connect, start and "ask for what is missing" happen only after a press of a button.
- [ ] The key is in the key store of the system, and after a `401` for it Connect is shown again.
- [ ] The port is read from `hub.json` at every start.
- [ ] You ask for `chat`, `tts`, `stt`… and not for a model by name, unless the user picked one in your program.
- [ ] `error.message` is shown to the user.
- [ ] The settings for pictures and videos show only what `GET /v1/hub/models/options` says the model takes.
- [ ] Models, voices and languages can be chosen in your own settings, from `GET /v1/hub/models`, and a missing one is downloaded with its progress shown.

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
