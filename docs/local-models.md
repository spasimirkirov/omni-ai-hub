# Models on this computer

**Providers › This computer.** The Hub runs models itself, with [llama.cpp](https://github.com/ggml-org/llama.cpp) (MIT).

1. Press **Download** for the engine. The version that suits your computer is suggested; under *Other versions* you can take
   another one.
2. Press **Get** beside a model. The one marked *Best for this computer* is a good start.
3. That is all. Choose it under Chat or Vision, or let programs ask for it by its name. It is loaded at the first request.

| Version | For | Download |
|---|---|---|
| NVIDIA (CUDA) | RTX and GTX 16 cards, driver 580 or newer | about 630 MB |
| Older NVIDIA (CUDA 12) | GTX 900 and 1000 cards, driver 551 or newer | about 750 MB |
| Any graphics card (Vulkan) | AMD, Intel and NVIDIA | about 30 MB |
| No graphics card | the processor alone | about 30 MB |
| Apple silicon (Metal) | Macs with an Apple chip | about 20 MB |

Tried so far: the processor version on Windows. The others are the official builds of llama.cpp, checked by their SHA-256;
[tell us](https://github.com/spasimirkirov/omni-ai-hub/issues) how they work for you.

## What fits

Every model says how it would run now, also before you download it:

- **Fits**
- **Fits, another one leaves**: a model that rested longest is unloaded for it.
- **Works, but slower**: a part of it is in the computer's memory instead of the graphics card's.
- **Close other programs first**: it would fit, but they hold the memory.
- **Too big**

The last two are refused before anything is loaded, with the numbers and what would help. The program gets an error, or
your backup answers if you chose one. The numbers are estimates until the engine has measured the model; *Settings › Models
that are too big* makes the Hub stricter, or turns the refusing off. On Windows the Hub also looks at the memory that is
promised to programs ("commit"): a model may fail to load for it while memory looks free.

**Keep free** (Settings) is what the Hub never takes. **Gaming mode** unloads everything and loads nothing until you turn it
off: first the answers being written end, at most a minute.

## Your own files

Any `.gguf` file works: put it in the Hub's folder, or add another folder under Settings, such as LM Studio's. The Hub never
changes or deletes files in other folders. A model that sees pictures needs its `mmproj…gguf` file beside it, both in a folder
of their own. Models for embeddings and reranking are recognised by themselves.

Models are in `%LOCALAPPDATA%\OmniAIHub\models` on Windows, and in `local/models` in the Hub's own folder elsewhere.

## For programs

Nothing is special: the provider is `this-computer`, a model is `this-computer/<file name without .gguf>`. The first request
after a pause waits until the model is loaded, from a second to about a minute. Errors: `model_too_big`, `local_paused`
(gaming mode) and `local_not_running`, all with status 503.
