# Local models (0.9.0 and after)

Date: 2026-12-29 · Status: **direction approved by the owner** · Nothing here is built yet.

## Goal
A person with no technical knowledge gets chat, picture reading, picture making, voices and hearing on their own
computer, with no Python, terminal or other program. Every program connected to the Hub can use them through the
same address as the online models. First user: Nixri, whose character looks at pictures and makes her own.

## Rules
- **The user chooses.** Every engine is optional and is downloaded only when chosen. Cards have 4 GB or 40: every
  answer below is worked out from the computer the Hub runs on, never from the owner's.
- The Hub runs no model inside itself: each engine is a separate program that it starts, watches and stops.
- Each engine has a fixed version, an address and a SHA-256 written into the Hub. Anything else is refused.
- Engines listen on 127.0.0.1, on a free port, with a random key. Programs only ever see the Hub.
- The Hub ends its engines when it closes, also after a crash (a job object on Windows).
- A model shows its licence and size before it is downloaded.

- **One loaded model serves every program.** Programs ask the Hub for what they need; whether a graphics card or an
  online account answers is the Hub's setting, changed in one place.

## The first screen of it: "What do you want to be able to do?"
Chat · Look at pictures · Make pictures · Speak · Hear. Each line says whether it is ready and with what. When it is
not: **Download** (runs on this computer) or **Add a key** (online). Both can be mixed freely.

## Engines
| Engine | For | Licence | Runs on |
|---|---|---|---|
| llama.cpp (`llama-server`, router mode) | chat, picture reading (with the model's `mmproj` file), embeddings | MIT | CPU, Vulkan, CUDA, Metal |
| stable-diffusion.cpp (`sd-server`) | making pictures, LoRA | MIT | CPU, Vulkan, CUDA, Metal |
| sherpa-onnx | voices, hearing | Apache-2.0 | CPU |
| Basalt, already installed by the user | chat | MIT | NVIDIA RTX 50 |
| Edge Voice (the owner's `EdgeVoiceTTS.exe`) | online voices, unofficial | MIT, with LGPL-3.0 edge-tts | Windows |

- sherpa-onnx has a Rust library, but we run it as a separate program like the others: a crash in it must not end the
  gateway, and the Hub's download stays small. How it is started and spoken to is decided when it is built.
- whisper-vulkan stays possible for those who want hearing on the graphics card.

## Graphics memory
One setting: **Keep everything loaded** · **Swap when needed** (default) · **I decide** (only Start and Stop).
- **What fits.** The Hub reads the total and free memory of the graphics card and the computer, and works out what a
  model needs from its file (weights), the context size and the engine. Every model in a list, also before it is
  downloaded, carries one mark: **Fits** (beside what is loaded now) · **Needs a swap** (fits after another model is
  unloaded, and it says which) · **Slower** (part of it in the computer's memory) · **Too big**. Models that fit come
  first, the best of them is suggested.
- **The whole set counts**, not each model alone: one bar shows what every loaded model, other programs and the
  reserve take, and what is left.
- **Reserve**: how much graphics and computer memory always stays free for the rest. **Gaming mode** is one switch
  that raises it to the user's number and unloads what no longer fits, after the running answers end.
- On Windows the commit charge is watched too, not only free RAM: a load can fail for it while RAM looks free.
- **Too big is refused**, with the numbers and with what would help: a smaller version of the model, a shorter
  context, or unloading something. How careful it is, is a setting (Careful · Usual · Off), because an estimate can be
  wrong. The numbers are measured again after every load and correct the next estimate.
- Free memory is watched while models run, and shown. Games and other programs take it too.
- *Swap* unloads the engine that has rested longest and loads it again at its next request. A request being
  answered is never cut. llama.cpp does this among its own models (`--models-max`, `--models-memory-margin`,
  `--sleep-idle-seconds`); between engines the Hub does it by stopping and starting them.
- The Hub never stops a program it did not start.
- Per model, under "More": context size, CPU / Vulkan / CUDA, memory to leave free.

## Screens
**Local models** in the side bar: a card per engine (Get, Start, Stop, state, memory in use) and the models in it.
"Choose a folder" uses files that are already there. The first list of models is short and chosen by us, in three
sizes (light, balanced, best); searching all of Hugging Face comes later.

## Starting models: candidates, all to be tried
| For | Candidate | Licence |
|---|---|---|
| Chat, light | Qwen3 4B Q4_K_M, 2.5 GB | read from the original model before listing |
| Pictures, light | SD 1.5 with LCM | OpenRAIL: has rules of use, show them |
| Pictures, better | Z-Image Turbo, GGUF | Apache-2.0 |
| Voice, English | Kokoro 82M | Apache-2.0 |
| Voice, many languages, Bulgarian too | Supertonic 3, 122 MB, ready for sherpa | OpenRAIL: has rules of use, show them |
| Voice, Bulgarian | Piper `bg_BG-dimitar` (not among sherpa's ready packages) | MIT, data CC0 |
| Hearing | Whisper turbo or Parakeet v3, 465 to 537 MB; Whisper base, 197 MB, for weak computers | MIT / CC-BY-4.0 |

The light chat model above reads no pictures: Nixri needs one with vision beside it.

## What an engine is doing, live
One page in the Hub for every local engine, with the same parts; a part the engine has no figures for is not shown.
- **Now**: tokens per second (answering and reading), with a chart of the last minute; running and waiting requests.
- **Requests**: the recent ones, with model, tokens, share from cache, time to first token, speed.
- **Slots**: what each one does, and how full its context is.
- **Hardware**: load, temperature and memory of each card, processor, computer memory.
- **Logs**: the last lines, all or warnings only.

Where it comes from:
- **Basalt**: `/metrics` (JSON: `live`, `requests`, `best`, `totals`, `hardware`, `history`), `/slots`, `/api/logs?after=`.
  It works also for a Basalt the Hub did not start. `/api/state/stream` feeds Basalt's own page and allows eight
  clients, so the Hub uses the endpoints meant for other programs.
- **llama.cpp**: `/metrics` (Prometheus text, started with `--metrics`), `/slots`, and the log file the Hub writes. It
  keeps no list of past requests: the Hub's own Usage has them.

Asked about once a second, only while the page is open, by the Hub and not by the page (the key stays in the Hub).
Every field may be missing: another version of the engine must not break the page. Logs are shown, never saved or
sent on by the Hub. Load, unload and sleep are buttons of the memory part, not of this page's first version.

## A provider for each ability
Chat, decisions, pictures in, pictures out, voice and hearing are each set on their own, local or online: a small local
model for decisions, Gemini for vision, a voice on the processor. Aliases and their fallbacks do this already; the
first screen makes it visible.

## Tools and MCP
- **Web search and reading a page**, built in, off until turned on, because the question leaves the computer. No key by
  default; a better service with a key or an own SearXNG address can be chosen. Pal Engine's search (public SearXNG
  servers and DuckDuckGo's and Bing's pages) is the example, not the code: such pages change and block without
  notice, so there are several sources, tried in turn.
- The Hub offers its tools to programs as an **MCP server** on its own address, with the same key and permissions as
  models. A program that knows only chat can ask the Hub to run the tools itself.
- First tools: `web_search`, `web_fetch`, `calculator`, `datetime`, `weather`, `image_generate` (with the chosen
  picture provider), `file_read` (only in folders the user picked). Each connection has its own list of allowed tools.
- Web search is an ability with providers and a fallback, like chat: no key, an own SearXNG, or a key (Brave Search).
- `file_read` and the web in one conversation could carry a private file out: with both on, every address that did
  not come from the user or from the search results is asked about.
- Adding an MCP server is done by a person in the Hub's window. It is never a tool that a model can call.
- The Hub can **use other MCP servers** that the user adds. One that starts a program on the computer is added only
  after the user has seen the exact command. A tool that changes something asks before it runs.
- A page from the internet is data, never an order to the model: it is marked so, and it cannot start another tool
  that sends or changes something without asking. Addresses in the home network are never fetched.

## Not the Hub's work
The Playground stays a place to try models. The Hub does not become another chat program.

Memories, feelings and relations of a character (SQLite FTS5) belong to the program that has the character. The Hub
keeps no conversations: that promise stays.

## Order
1. The base: download with a check, start, stop, watch, memory; llama.cpp and Basalt.
2. stable-diffusion.cpp and `/v1/images/edits`.
3. sherpa-onnx, then Edge Voice.
4. Web search and reading a page, then other MCP servers.

`/connect` does not change. Tests use small fake engines, so they need no graphics card; each real engine is tried by
hand on CPU first.

## Read, not tried
Everything about llama.cpp's router, stable-diffusion.cpp and sherpa-onnx is from their own documentation
([llama.cpp server](https://github.com/ggml-org/llama.cpp/blob/master/tools/server/README.md),
[sd-server API](https://github.com/leejet/stable-diffusion.cpp/blob/master/examples/server/api.md),
[sherpa-onnx](https://github.com/k2-fsa/sherpa-onnx)).
