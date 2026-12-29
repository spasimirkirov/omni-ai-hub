# Local models (0.9.0 and after)

Date: 2026-12-29 · Status: **direction approved by the owner** · Nothing here is built yet.

## Goal
A person with no technical knowledge gets chat, picture reading, picture making, voices and hearing on their own
computer, with no Python, terminal or other program. Every program connected to the Hub can use them through the
same address as the online models. First user: Nixri, whose character looks at pictures and makes her own.

## Rules
- **The user chooses.** Every engine is optional and is downloaded only when chosen. The Hub proposes, warns and
  explains; it forbids nothing because of a small graphics card. Cards have 4 GB or 40.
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
- Before a start the Hub shows about how much memory the model needs and how much is free. Not enough: a warning.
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

## Not the Hub's work
Memories, feelings and relations of a character (SQLite FTS5) belong to the program that has the character. The Hub
keeps no conversations: that promise stays.

## Order
1. The base: download with a check, start, stop, watch, memory; llama.cpp and Basalt.
2. stable-diffusion.cpp and `/v1/images/edits`.
3. sherpa-onnx, then Edge Voice.

`/connect` does not change. Tests use small fake engines, so they need no graphics card; each real engine is tried by
hand on CPU first.

## Read, not tried
Everything about llama.cpp's router, stable-diffusion.cpp and sherpa-onnx is from their own documentation
([llama.cpp server](https://github.com/ggml-org/llama.cpp/blob/master/tools/server/README.md),
[sd-server API](https://github.com/leejet/stable-diffusion.cpp/blob/master/examples/server/api.md),
[sherpa-onnx](https://github.com/k2-fsa/sherpa-onnx)).
