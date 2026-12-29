# The Playground becomes a real chat

Asked for by the user on 2026-12-30. Replaces "The Hub does not become another chat program" in the design of 2026-12-29.

**Order:** ComfyUI and Stable Diffusion, then the chat with sessions and tools, then voice.

**Goal:** talk with any model, local or cloud: by text, pictures and voice, with tools it can use. Tools are not built in:
each one is added with an Install button. Quick and easy, also for someone who has never heard of MCP.

## Tools

- A page **Tools** with three parts: *Yours* (a switch, what it can do, Remove), *Ready to install*, and *Add your own*
  (an address, a command, or a pasted `mcp.json`).
- The ready list is short, chosen by us, with pinned versions: web search, Blender, ComfyUI, Gmail, files and a few others.
  The official MCP registry is searched too, but its entries are marked "not checked by us": the registry itself says it
  does no safety review.
- Install shows in full what will run or which address will be used, and asks. Only a person in the window can add a tool.
- Programs run with `uv` (Python) or Node that the Hub downloads itself, one exact version checked by SHA-256.
  Secrets go to the system's keychain and never into what a model reads.
- MCP 2026-07-28 with a fallback to older servers, through `rmcp` (Apache-2.0).

**Asking.** Tools are off in a new chat until switched on. Each call shows the tool and its input. *Allow once*, *Always allow
this one*, *No*. What a server says about itself ("read only") is only a hint. When the name, the description or the input of
a tool changes after it was allowed, the Hub asks again. Results are material, not instructions; the model is told so.

| Tool | How |
|---|---|
| Web search | Exa's own server, no key: `web_search_exa`, `web_fetch_exa` |
| Blender | Blender Lab's server for Blender 5.1+; the community one (`mcp-for-blender`) for older ones, its telemetry off |
| ComfyUI | `comfy-mcp` by Comfy-Org, installed by uv and run as its own program (AGPL: never bundled or linked) |
| Gmail | Google's own server. Google does not let a free program share one sign-in for mail, so the user makes a client of their own once, with a guide |

## Context

- The Hub knows how much a model reads: from its own settings for local models, else from models.dev, else from the refusal
  of the engine. The chat shows how full it is.
- At 75 %: old results of tools and old pictures are replaced by a short note, the newest three stay. If that is not enough,
  the old part is summed up by the same model and the newest 40 % stays whole. Calls are never cut from their results.
- The window still shows everything, and says when something was summed up.
- One result may take at most a quarter of the room. More than 12 tools: only a `find_tools` tool is sent, and the model asks
  for those it needs. (Anthropic sees accuracy fall beyond 30-50 tools; small local models have less room.)

## Voice

- **Dictate:** speech to text goes into the message, to be corrected before sending.
- **Read aloud:** answers are spoken sentence by sentence while they are written.
- **Talk:** hands free. The Hub hears when you start and stop, answers aloud, and is quiet when you speak over it. Silero VAD in
  the window, bundled, nothing is sent until you have spoken. Without working echo cancellation it does not listen while it speaks.

## Chats

Every chat is a session of its own, kept on this computer. Its name is the first sentence the user wrote; it can be renamed and
deleted. The list is beside the chat, the newest first.

What is made is kept as files: `generated/images/<start of the session>/` and `generated/videos/<start of the session>/`, such as
`2026-12-30_14-05-12`, in the Hub's local folder (`%LOCALAPPDATA%\OmniAIHub` on Windows: it can grow big, so not in the part of
the profile that Windows may copy between computers). Buttons: **Open generated images** and **Open generated videos**. Deleting
a chat does not delete these files.

## Stable Diffusion and ComfyUI (first in importance, the user on 2026-12-30)

- **ComfyUI**, installed (the desktop app) or portable (a folder with `run_nvidia_gpu.bat`) or a git copy: the Hub finds one that
  runs, or the user shows its folder and the Hub starts it. It becomes a provider under Pictures, so every program can ask for
  a picture at `/v1/images/generations`, with ready workflows for the models it finds, or with the user's own workflow.
- **Stable Diffusion without ComfyUI**: `stable-diffusion.cpp` runs like llama.cpp does now: a button to download, models that fit.
- Pictures and chat models share one card: the Hub makes room by itself, and asks ComfyUI to free its memory (`/free`).

## Not now

Sending the tools of the Hub to other programs, sampling, tasks.

## The chat gets the files for ComfyUI

The user says in the chat what they want to make; the model finds out what is missing and gets it. Tools of the Hub itself, given
to the chat model when ComfyUI is connected:

- `picture_models`: what is ready, and which sets can be downloaded: what each is good at, its size, and whether it fits this
  computer (the same measure as for language models).
- `download_picture_model`: one set, that is the model with its text encoder and VAE; files already there are not downloaded again.
- `make_picture`: with a model that is ready.

Rules: a download always asks the person first, with the names, the size and the free space on the disk. The sets are a list that
comes with the Hub (address, size and SHA-256 of each file). For anything else the model may only propose a Hugging Face address
of a `.safetensors` file; the question then says that the Hub has not checked it. Files go to the models folder of the chosen
ComfyUI, first under a temporary name, and nothing there is ever overwritten. Progress and Cancel are shown in the chat.
