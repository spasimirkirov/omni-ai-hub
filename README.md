# Omni AI Hub

**Plug any AI model into any app.**

Add your AI providers once. Every program on your computer then gets one local address with all
your models behind it: cloud accounts and local servers alike.

```
OpenAI · Anthropic · Gemini · OpenRouter ─┐                    ┌─ your editor
Ollama · LM Studio ───────────────────────┼──►  Omni AI Hub ──►┼─ your scripts
any OpenAI-compatible server ─────────────┘                    └─ your apps
```

**Free and open source.** If you like it, you can [buy me a coffee ☕](https://ko-fi.com/skirov).

**[Download](https://github.com/spasimirkirov/omni-ai-hub/releases/latest)** for Windows (`setup.exe`).
For macOS on Apple Silicon and for Linux the last one is [0.9.2](https://github.com/spasimirkirov/omni-ai-hub/releases/tag/v0.9.2).

> **An early version.** It is used on Windows. Linux and macOS wait for now: 0.9.2 was built for them, but not yet
> used by people. Please [tell us](https://github.com/spasimirkirov/omni-ai-hub/issues) what does not work.

## Open source, not signed yet

Omni AI Hub is free and open source under the [MIT license](LICENSE). Updates carry our own signature,
which the app checks before it installs them. The installers have **no paid certificate**, so Windows or macOS may warn you that the developer is unknown, or stop the app the
first time you open it. If you would rather not run an unsigned program, read the code and
[build it yourself](#development).

## The first minute

1. Start the app and choose how to begin: sign in to OpenRouter in your browser (no key to copy), a provider
   with a free start, Ollama or LM Studio on your computer, or any API key you have.
2. Copy the address and the key into your program:

```
Base URL   http://127.0.0.1:16664/v1
API key    omni-…  (Copy key)
Model      chat   (whichever model is in use for chat), or an exact one such as openai/gpt-5
```

The app shows ready examples for Claude Code, Codex, Python, JavaScript and curl. Closing the window
leaves it running in the tray.

## What it does

- **Providers:** OpenAI, Anthropic, Google Gemini, OpenRouter, DeepSeek, Groq, Cerebras, Mistral, xAI, Venice AI, Cohere,
  DeepInfra, Together AI, Fireworks AI, Ollama Cloud, TypeSafe, ElevenLabs, Edge voices, Pocket TTS, Kokoro, Piper, Supertonic, MOSS, Kitten, Parakeet, Whisper, Cohere Nano, Ollama and LM Studio on
  this computer or in your home network, and any other OpenAI-compatible server.
  [Details](docs/providers.md) · [What to use for what](docs/recommendations.md)
- **Models that run on this computer:** with LM Studio or Ollama. The Hub finds LM Studio and Ollama by itself when they run, and
  **Get models** in their pages looks for more on Hugging Face and says which size fits your computer, or lists models [with scores](docs/providers.md#more-models-for-ollama-and-lm-studio), original and uncensored.
- **Several computers at once:** add as many Ollama, LM Studio and ComfyUI as you have, here and in your home network, and use one for chat and another
  for vision or pictures. [How](docs/providers.md#another-computer-in-your-home-network)
- **Kinds of models:** chat, vision, reasoning, voice, speech recognition, pictures, video,
  embeddings, reranking and decision.
- **One menu for each thing a model can do:** Chat, Vision, Pictures, Voice, Hearing, Decisions. Choose who does it
  once, and every program that names no model uses it. A named model always overrides the choice.
- **Your own names:** put one or several models behind a name such as `fast`. When the first model
  fails the next one answers, or the requests are spread between them.
- **Programs connect with one click:** they find the app, you press Allow, nothing is copied.
  [For developers: everything a program needs](docs/connect.md)
- **Programs can run it from their own window**, as with Ollama or LM Studio: list the models, voices and languages, download a missing one with
  its progress, load and unload it, and set how much it reads. You are asked before a download, or allow a program once and for all.
  [How it works](docs/connect.md#6-get-and-control-models)
- **A key for every app**, with the models it may use and a monthly limit, if you want one.
- **Usage and cost** by app, provider, model and day. A price that is not known is shown as unknown.
- **One choice for all programs:** what is in use in the Hub answers everybody, so programs do not push each other's models out of the graphics card. Those that ask at the same time wait for their turn, and nobody is refused. [How](docs/connect.md#when-several-programs-ask-at-once)
- **Active tasks:** what the models do now, for which program, what waits for its turn, how far a picture or a video is, and a Stop button for each.
- **Downloads in one place:** how far each one is, a Stop button, and the history of what was downloaded when.
- **New versions:** an **Update** button appears when there is one. Nothing is installed until you press it,
  and only a file with our signature is accepted. The daily look at GitHub can be turned off in Settings.
- **Talk with your models**: dictate, have answers read aloud, or talk hands free. [How it works](docs/voice.md).
- **Voices and hearing on this computer:** Pocket TTS comes with the Hub and steps in when another voice fails; Kokoro, Piper, Supertonic, MOSS and Kitten speak too, Parakeet, Whisper and Cohere Nano understand, without internet, on the processor or a
  graphics card. [How it works](docs/voice.md#on-this-computer)
- **Your own voice:** record some seconds, and MOSS speaks 20 languages with it. [How it works](docs/voice.md#a-voice-of-your-own)
- **Long chats made shorter:** a small model of your choice sums up the older part, so that the chat goes on. Type `/compact` in the
  Playground; programs ask with [`POST /v1/hub/compact`](docs/connect.md#make-a-long-conversation-shorter).
- **Pictures and short videos with your own ComfyUI**, installed or portable, also with your LoRAs and a search for new ones in Civitai and Hugging Face: [how it works](docs/comfyui.md).
- **A catalogue of ComfyUI workflows:** the official ones, those of the community, GitHub and Civitai, with previews and what runs on your card. The Hub shows what one needs, downloads the files and makes a model of it.
  [How it works](docs/comfyui.md#get-workflows)
- **Quick clips for AI companions**: from one picture, a small video of two seconds in which the character waves or makes a heart with its hands. Programs ask with [`"quick": true`](docs/connect.md#a-quick-clip-from-a-picture).
- **A studio for pictures and videos**, in sessions as the chats: a video can start from any picture of its session. The right button opens a file, shows its folder or deletes it, also from ComfyUI. Deleting a session or a chat deletes all that was made in it.
- **A library** of all you have made, by folders of the chats and sessions, or as one wall of pictures and videos.
- **A chat that makes pictures:** say what you want to see. It finds a model for it, asks before it downloads one,
  and keeps the chat and the pictures on your computer.
- **Tools (MCP) for the chat and for your programs:** web search, ComfyUI, your calendar, the news, files and a browser with an Install button, or your own. The model takes the one it needs, and asks you when one is missing, such as Mail (Gmail and others, with an app password) or Blender:
  [how it works](docs/tools.md).
- **A handbook in the app:** how it works, what each kind of model and tool is for, and which ones to begin with, with a Download button beside them.
- **A playground** for every kind of model, with two chat models side by side. Under Pictures and Video you choose what your words work on:
  something new, or anything you made or uploaded. A bar on the right has ready formats and a Custom one for size, seconds, pictures a second and steps, the LoRAs with their trigger words, the seed and all else that the chosen model takes. Your chat model corrects the prompt first, and chooses the models and LoRAs that fit, with their trigger words. Programs can ask for the same. [How it works](docs/comfyui.md#from-the-playground)

The full plan is in the
[design document](docs/superpowers/specs/2026-12-28-omni-ai-hub-design.md).

## The API

The whole guide, with code to copy: **[Using Omni AI Hub from your program](docs/connect.md)**.

| Endpoint | |
|---|---|
| `GET /v1/hub` | [everything the Hub gives this program](docs/connect.md#5-see-what-the-hub-gives-you), and what could be added |
| `GET /v1/hub/voices` | [every voice by language](docs/connect.md#every-voice-by-language), whichever model it belongs to |
| `GET /v1/hub/loras` | [the LoRAs for pictures](docs/connect.md#10-pictures): which model each is for and which are on |
| `GET /v1/hub/models/options` | [what can be set](docs/connect.md#what-can-be-set-for-a-model) for a picture or video model: sizes, steps, seconds… |
| `GET /v1/hub/workflows` | [ready workflows of ComfyUI](docs/connect.md#whole-workflows-of-comfyui) and what each still needs |
| `GET /v1/hub/models` | [every model for this computer](docs/connect.md#6-get-and-control-models): what is here and what can be downloaded |
| `GET /v1/hub/models/rated` | [chat models with scores](docs/connect.md#models-with-scores), original and uncensored |
| `POST /v1/hub/requests`, `GET` and `DELETE /v1/hub/requests/{id}` | download a model, or add a tool or a provider: ask, follow, stop |
| `POST /v1/hub/load`, `/v1/hub/unload`, `GET /v1/hub/loaded` | what is in memory |
| `PUT /v1/hub/abilities/{id}` | the model and the settings of this program alone |
| `/mcp` | the [shared tools](docs/tools.md#for-your-other-programs) this program was given (MCP) |
| `GET /v1/providers` | the providers this app key can use: local or not, what they can do, how many models |
| `GET /v1/providers/{id}/models` | the models of one provider |
| `GET /v1/models` | all the models this app key may use |
| `GET /connect`, `POST /connect` | a program [asks to be connected](docs/connect.md); no key |
| `POST /v1/chat/completions` | chat, vision and reasoning, with streaming |
| `POST /v1/responses`, `POST /v1/messages` | for Codex and Claude Code; only with providers that speak them |
| `POST /v1/embeddings`, `/v1/rerank`, `/v1/decisions` | |
| `POST /v1/images/generations`, `/v1/images/edits` | new pictures, and changing pictures |
| `POST /v1/audio/speech`, `/v1/audio/transcriptions`, `GET /v1/audio/voices` | |
| `POST /v1/videos`, `GET /v1/videos/{id}`, `/v1/videos/{id}/content` | [Videos](docs/videos.md) |

The three lists take `?search=` (words in the name of the model or its provider) and `?service=` (`chat`, `vision`,
`image`, `tts`, `stt`, `decision`, `embeddings`, `rerank`, `video`): `/v1/models?search=qwen&service=vision`.

**`model` is optional.** Without it the model in use for that ability answers, and a request with a picture goes to the
one for vision. The names `chat`, `vision`, `image`, `tts`, `stt` and `decision` mean the same, for programs that insist
on a model. A model that does not exist is an error, never quietly another one.

**Short addresses** for your own programs, with the same key and the same requests:

| | |
|---|---|
| `POST /chat`, `/vision`, `/decision` | as `/v1/chat/completions`; `/decision` also takes `questions`, as `/v1/decisions` |
| `POST /image`, `/tts`, `/stt` | as `/v1/images/generations`, `/v1/audio/speech`, `/v1/audio/transcriptions` |
| `POST /embed` | as `/v1/embeddings` |
| `POST /compact` | as `/v1/hub/compact`: makes a long conversation shorter |
| `POST /generate` | `{"prompt": "...", "system": "..."}` gives `{"text": "...", "model": "..."}` |

## Your keys and your data

- API keys are kept in the key store of your system (Windows Credential Manager, macOS Keychain or
  the Linux Secret Service), never in a file or a log. The window shows only the last four characters.
- A key is sent only to its own provider, over `https`. Plain `http` is accepted only for this
  computer and your home network.
- The gateway listens on `127.0.0.1` only, needs an app key for every request (only the
  question "may I connect?" needs none) and refuses requests from web pages.
- The conversations, pictures and recordings of your programs are not stored. Your chats in the Playground and the
  pictures you make there are kept as files on your computer, until you delete them. The statistics hold only numbers: when,
  which app and model, how many tokens, how long, what it cost.
- Once a day the app downloads the public price list of [models.dev](https://models.dev), so that
  costs stay current. Nothing about you is sent, and Settings can turn it off.

## Development

Built with Rust, [Tauri 2](https://tauri.app), axum and React. Needs Node 22+ and stable Rust; on
Linux also the [Tauri system libraries](https://v2.tauri.app/start/prerequisites/).

```
npm install
npx tauri dev                                         # the window, with live reload

npm test                                              # the page
npm run ui:build                                      # also checks the types
cargo test --manifest-path src-tauri/Cargo.toml       # the gateway
cargo build --manifest-path src-tauri/Cargo.toml
npm run test:contract                                 # the built program, from start to stop

build-windows.cmd                                     # the Windows installer, in the folder installers
```

Set `OMNI_HUB_HOME` to an empty folder to try things without touching your own setup and keys.

Installers: `npx tauri build`.

A release is made by pushing a tag with the version of the app: set the same version in `package.json`,
`src-tauri/Cargo.toml`, `src-tauri/tauri.conf.json` and `integrations/pal-engine/manifest.json`, then `git tag v0.7.0 && git push origin v0.7.0`. GitHub
runs the tests, builds and signs the installers and publishes them; installed apps then offer the update. The
key that signs updates is the repository secret `TAURI_SIGNING_PRIVATE_KEY`.

| Folder | What is in it |
|---|---|
| `src-tauri/` | the gateway and the window (Rust) |
| `ui/` | the page in the window (TypeScript, React, Tailwind) |
| `integrations/` | packages for programs that can install the app themselves, such as [Pal Engine](integrations/pal-engine/README.md) |
| `scripts/` | updates the built-in price list |
| `docs/` | documentation |

## Support

Omni AI Hub is free and open source, made in spare time. If it helps you, you can [buy me a coffee on Ko-fi](https://ko-fi.com/skirov).

## Lists made by others

The models with scores come from [all-uncensored-ai](https://github.com/51bodila/all-uncensored-ai) by 51bodila (MIT) and the
[UGI Leaderboard](https://huggingface.co/spaces/DontPlanToEnd/UGI-Leaderboard).

## License

[MIT](LICENSE)
