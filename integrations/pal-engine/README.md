# Omni AI Hub in Pal Engine

Omni AI Hub is a program of its own and does not need Pal Engine. Pal Engine is one of the programs
that can use it, as an integration on Windows: chat, vision, pictures, voices
and speech recognition with your own provider accounts. Pal Engine sends its requests to Omni AI
Hub, which adds your key and forwards them to the provider you chose; Pal Engine never sees your
keys. Usage is billed by your provider to your account, not by Pal Engine.

Pal Engine lists the integration under the name of the earlier program, **LM API Manager**, which has
a [repository of its own](https://github.com/spasimirkirov/lm-api-manager). Pal Engine downloads it
and its updates from there, never from here. The name and the address in
[`manifest.json`](manifest.json) must stay, or updates would stop working.

## Install in Pal Engine

The easy way: in Pal Engine, open **Settings › Integrations** and click **Download** next to
**LM API Manager**. Pal Engine downloads the latest release of the
[lm-api-manager repository](https://github.com/spasimirkirov/lm-api-manager) and installs it.

By hand (Add Zip):

1. Download the `.zip` from the
   [latest release](https://github.com/spasimirkirov/lm-api-manager/releases/latest).
2. In Pal Engine, open **Settings › Integrations**, click **Add Zip**, choose the zip and click
   **Save**.

Then:

1. Click **Open settings** on the integration. The **Omni AI Hub** window opens. Paste an API key,
   or open **Providers › Add a provider**, choose one, click **Test and load models**, turn on the
   models Pal Engine may use and click **Save**. Closing this window ends it.
2. In **Settings › AI Models**, pick **LM API Manager** as the chat provider and choose a model.

Updates: Pal Engine checks the lm-api-manager repository for new releases. When one is out, **Settings ›
Integrations** shows an **Update** button next to the integration. Needs an internet connection.

**From 0.5.0 and older:** the first start of 0.6.0 copies the provider list and the saved keys to
their new places. The old ones are neither changed nor deleted, so going back to 0.5.0 works; what
you change in one version is then not seen by the other.

## Usage

```
OmniAiHub.exe --settings         Open the window; closing it ends the program
OmniAiHub.exe                    The app of its own: gateway on port 16664, stays in the tray
OmniAiHub.exe --serve [--parent-pid PID]
                                 Run the local server (started by Pal Engine)
OmniAiHub.exe --hidden           Start in the tray (used by "Start with the computer")
OmniAiHub.exe --version          Print the version (to a pipe: the exe has no console window)
```

Models appear in Pal Engine as `<provider id>/<model>`. Pal Engine 0.9.9+ reaches LM Studio, Ollama
and speech servers only through these connections.

The provider list (no keys) is in `%APPDATA%\OmniAIHub\config.json`, the statistics in `usage.db`
beside it. The app and the integration share them, and can run at the same time. A list that cannot
be read is kept under another name before a new one is saved.

## Security model

- **Keys** live only in the Windows Credential Manager, encrypted by Windows (DPAPI) for your user
  on this computer (entries `OmniAIHub:<provider id>`, not roaming). They
  are never written to a file, a log, stdout or stderr, and are never sent back to Pal Engine.
  The settings window shows only the last four characters of a saved key.
- A key is sent only in the request to its own provider. The base URL must use `https://`
  (plain `http://` is accepted only for this computer and the home network, and a key goes over
  it to another computer only when you allow it; see "Another computer in your home network").
- **The server** listens on `127.0.0.1` only, on a port picked by the system.
- Every request must carry `Authorization: Bearer <session token>`. Pal Engine creates a new
  random token on every start and passes it in the `PAL_ENGINE_SESSION_TOKEN` environment
  variable (not on the command line, where other programs could read it). The server removes
  it from its environment after reading it.
- Requests with an `Origin` header are refused and no CORS headers are sent, so a web page in
  your browser cannot use the gateway to spend your credit.
- Provider error messages are rewritten into short, clear ones. Anything that looks like an
  API key is removed before an error reaches Pal Engine or a log.
- The server exits when Pal Engine does (its stdin closes or the parent process ends).

## Local server protocol

On start the server prints one line to stdout:

```json
{"event": "ready", "port": 50123, "version": "0.6.0", "protocol": 1}
```

| Endpoint | Purpose |
|---|---|
| `GET /health` | `{"status": "ok", "version": "...", "providers": 2}` |
| `GET /v1/models` | Only these five services are listed here, also when a model can do more. Registered models of every provider: `{id: "<provider id>/<model>", owned_by: "<provider name>", services: ["chat"\|"vision"\|"tts"\|"images"\|"stt"]}`, `free` when the provider reports a zero price; `errors` lists providers whose list failed |
| `POST /v1/chat/completions` | Routed by the model prefix (model must have `chat`); streaming (SSE) is passed through chunk by chunk |
| `POST /v1/images/generations` | `{model, prompt, size: "WxH", n, response_format}`; model must have `images`; always answers `{data: [{b64_json}]}` (a URL result is downloaded, https only, no key sent). Timeout 180 s |
| `POST /v1/audio/speech` | `{model, input, voice, response_format: "mp3"\|"wav", speed?}`; model must have `tts`; the body is the audio (`audio/mpeg` or `audio/wav`). Timeout 120 s |
| `POST /v1/audio/transcriptions?model=<id>&language=<code>?&prompt=<text>?` | The body is the recording (`audio/wav` or `audio/mpeg`, up to 25 MB); model must have `stt` (Hearing). Sent on as the usual OpenAI multipart request (`file`, `model`, `response_format: json`, `language`, `prompt`); answers `{text}`. X-Pal-Purpose goes on to your own servers only. Timeout 90 s |
| `GET /v1/audio/voices?model=<id>` | `{data: [{id, name, language?, gender?, preview_url?}]}`: ElevenLabs from its API, OpenAI/Groq/Together from a fixed list, others empty |

Errors use the OpenAI shape `{"error": {"message", "type", "code"}}`, for example
`invalid_api_key`, `insufficient_quota`, `rate_limited`, `upstream_unavailable`,
`upstream_unreachable`, `missing_api_key`, `provider_not_found`, `model_not_found`,
`upstream_bad_response`. Keys never appear in an error message.

A busy provider (HTTP 429 or 503) is tried again up to twice, after its `Retry-After` (up to 8 s)
or 1 s and 2 s; a connection that could not be made is tried once more after 0.5 s. Nothing else
is repeated: after a 500, 502, 504 or a timeout the request may have run (and been billed), so the
error goes back to Pal Engine. Each provider's model list is asked again after 60 s at most;
changing its ticks, address or key refreshes it at once.

## What Pal Engine can change next

Nothing has to change for 0.6.0. The next step is that Pal Engine uses the installed Omni AI Hub
instead of a copy of its own: it connects as described in [docs/connect.md](../../docs/connect.md)
with the id `pal-engine`. This package and the `--serve` mode stay until people have moved.

## Releases

The releases of Omni AI Hub hold only the installers, not this package. `build.ps1` builds the package
and `smoke_test.ps1` tries it, for the case that it is ever offered to existing Pal Engine users as an
update; that release would be made in the lm-api-manager repository, with exactly one `.zip`.

The version is in `integrations/pal-engine/manifest.json`, `package.json`, `src-tauri/Cargo.toml` and
`src-tauri/tauri.conf.json`, and must be the same in all of them.
