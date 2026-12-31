# Providers and models

What each provider offers through Omni AI Hub, and how models are registered.
Not sure which to pick? See [What to use for what](recommendations.md).

## Presets

Each preset fills in the address and has a link to get an API key. **Custom** is for anything else.
A kind of model is offered only where the provider documents it (sources below).

| Provider | Address | Kinds of models | Claude Code / Codex |
|---|---|---|---|
| OpenAI | `https://api.openai.com/v1` | chat, vision, reasoning, voice, pictures, hearing, embeddings | Codex |
| Anthropic | `https://api.anthropic.com/v1` | chat, vision, reasoning | Claude Code |
| OpenRouter | `https://openrouter.ai/api/v1` | every kind | both |
| Google Gemini | `https://generativelanguage.googleapis.com/v1beta/openai` | chat, vision, reasoning, pictures, embeddings | |
| DeepSeek | `https://api.deepseek.com/v1` | chat, reasoning | |
| Groq | `https://api.groq.com/openai/v1` | chat, vision, reasoning, voice, hearing | Codex |
| Cerebras | `https://api.cerebras.ai/v1` | chat, vision (pictures as data, not web links), reasoning | |
| Mistral | `https://api.mistral.ai/v1` | chat, vision, reasoning, embeddings | |
| xAI | `https://api.x.ai/v1` | chat, vision, reasoning, pictures | Codex |
| Venice AI | `https://api.venice.ai/api/v1` | chat, vision, reasoning, voice, hearing, pictures, embeddings. [How private each model is](#how-private-a-model-is) | Codex |
| Cohere | `https://api.cohere.ai/compatibility/v1` | chat, vision, reasoning, embeddings, reranking | |
| DeepInfra | `https://api.deepinfra.com/v1/openai` | chat, vision, reasoning, voice, pictures, embeddings | |
| Together AI | `https://api.together.ai/v1` | chat, vision, reasoning, voice, pictures, embeddings | |
| Fireworks AI | `https://api.fireworks.ai/inference/v1` | chat, vision, reasoning, embeddings | |
| Ollama Cloud | `https://ollama.com/v1` | chat, vision, reasoning | |
| TypeSafe | `https://api.typesafe.ai/v1` | decision | |
| ElevenLabs | `https://api.elevenlabs.io` | voice (its own API, translated) | |
| LM Studio | `http://localhost:1234/v1`, or another computer | chat, vision, reasoning, embeddings; key optional | depends on its version |
| Ollama (Local) | `http://localhost:11434/v1`, or another computer | chat, vision, reasoning, embeddings, decisions (Ollama 0.35 or newer); no key | depends on its version |
| Pocket TTS | this computer | voice, 23 that each speak seven languages; comes with the Hub; no key | |
| Kokoro | this computer | voice, 54 in eight languages; no key | |
| Piper | this computer | voice, 197 in many languages, Bulgarian too; no key | |
| Supertonic | this computer | voice, ten that each speak 31 languages; no key | |
| MOSS | this computer | voice, nine that each speak 20 languages, and [your own](voice.md#a-voice-of-your-own); no key | |
| Kitten | this computer | voice, 73 in 16 languages, eleven of them characters; no key | |
| Parakeet | this computer | hearing, 25 European languages, Bulgarian too; no key | |
| Whisper | this computer | hearing, nearly 100 languages; no key | |
| Cohere Nano | this computer | hearing, 14 languages; no key | |
| Edge voices | `https://speech.platform.bing.com` | voice, over 300 in many languages; no key; mp3 only. **Unofficial:** see below | |
| TikTok voices | `https://ottsy.weilbyte.dev` | voice (its own API, translated); no key; mp3 only, no speed. **Unofficial:** see below | |
| My speech server | you type it | voice and hearing (speaches, faster-whisper-server, LocalAI); key optional | |
| Custom | you type it | any; key optional | if the server speaks it |

**Pocket TTS, Kokoro, Piper, Supertonic, MOSS, Kitten, Parakeet, Whisper and Cohere Nano** run on this computer: [how](voice.md#on-this-computer).

**Edge voices** are the ones Microsoft Edge reads pages with. Microsoft made them for its browser and can close them at any time;
the text goes to Microsoft. They are spoken by [edge-tts](https://github.com/rany2/edge-tts) (LGPL-3.0), which is not a part of the
Hub: it is downloaded with Python when you add these voices, and runs as a program of its own.

**TikTok voices** are not TikTok's own service. The text goes to a public server that somebody runs for free (the
open TikTok-TTS project), and it can stop at any time. Do not send anything private. The list of voices comes from
[TikTok-Voice-TTS](https://github.com/mark-rez/TikTok-Voice-TTS) (MIT).

## How private a model is

Venice AI says for each of its models what happens to what you send. The Hub shows it beside the model, and programs get it as `privacy` in `GET /v1/models`:

| Shown | `privacy` | What Venice says |
|---|---|---|
| private, sealed | `tee` | it runs in a sealed part of the server (TEE), which its owner cannot look into |
| private | `private` | nothing of what you send is kept |
| anonymized | `anonymized` | the maker of the model does not learn who you are, but gets the words and may keep them |

This is their word: the Hub cannot check it. Their models with end-to-end encryption (`e2ee-…`) work here as sealed ones, because the Hub does not encrypt the messages itself. Venice's own instructions to the model are
turned off, so it gets only yours. Its videos and its changing of pictures are not supported yet. Only a model on your own computer sends nothing to anybody (`local`).

## Connect with OpenRouter

**Connect with OpenRouter**, on the first screen and under **Providers**, opens OpenRouter in your own
browser. Sign in and allow Omni AI Hub: OpenRouter makes a key named "Omni AI Hub" and the app stores it like
any other key. Nothing is copied. The app never sees your password, and you can delete the key on
[OpenRouter's key page](https://openrouter.ai/keys) at any time. A new connection also turns on
`openrouter/free`, which picks a free model, so it answers before you have added credit.

## More models for Ollama and LM Studio

**Providers › Ollama** (or LM Studio) **› Get models** looks on Hugging Face for models that run there. Each card says how big the model
is, what it can do and whether it fits your computer; the usual size is chosen already. Press **Download**: Ollama or LM Studio downloads
it, and it is turned on in the Hub. The page you were on is remembered. Models whose makers ask for an account first are not shown,
because these programs do not have your sign-in. Anybody can put a model there and the Hub has not checked them.

**With scores**, at the top of the same page, is another list: about 320 chat models, as their makers gave them out (**Original**) or changed so
that they refuse less (**Uncensored**). Press a column to sort. **Knows** is how much it knows and how well it reasons (NatInt); under it stands
the score of the model it was made from, so you see what the change took away. **Freely** is how freely it answers (UGI). The list is the catalogue
of [all-uncensored-ai](https://github.com/51bodila/all-uncensored-ai) (MIT) with the scores of the
[UGI Leaderboard](https://huggingface.co/spaces/DontPlanToEnd/UGI-Leaderboard). The Hub reads it once a week, and only when you open it. The scores do
not say whether a model can use tools or see pictures well; the licence comes from the page of the model.

“Fits” counts the memory of a conversation too, about 1 GB for a model of 8B and 2 GB for one of 32B.

## Another computer in your home network

Run LM Studio or Ollama on a laptop or a second PC and use its models from this one, for example
chat on this PC and vision on the laptop:

- **LM Studio** on the other computer: Developer › Server, turn on **Serve on Local Network**.
- **Ollama** on the other computer: set the environment variable `OLLAMA_HOST=0.0.0.0` and restart Ollama.
- Allow the port (1234 or 11434) in that computer's firewall for private networks.
- **ComfyUI** on the other computer: start it with `--listen` (port 8188). The Hub uses it while it runs; it does not start it there,
  and downloads of models and LoRAs go only to the ComfyUI of this computer.
- Here: **Providers › Chat** (or Pictures) **› Another Ollama** (LM Studio, ComfyUI)
  and type the other computer's address and port (`192.168.1.20`, `1234`), **Test and load
  models**, turn on the models. You can add as many as you have; each has a name of its own.
  The Hub makes room on the graphics card only on this computer: every other one looks after its own. (Connections saved by 0.3.x as "on another computer" keep working.)

Plain `http://` is accepted only for this computer and home-network addresses (`10.x`, `172.16–31.x`,
`192.168.x`, `169.254.x`, `100.64–127.x` (Tailscale), IPv6 `fc00::/7` and `fe80::/10`, a bare
computer name, `.local`, `.lan`, `.home.arpa`, `.internal`). Internet addresses must use `https://`.
A key is never sent over plain http to another computer unless you turn on **Send the key over my
home network** for that provider (the server refuses with `insecure_key` otherwise).

Models appear as `<provider id>/<model>`, e.g. `deepseek/deepseek-chat` or
`openrouter/openai/gpt-4o`.

## Registering models

**Test and load models** shows the provider's models. For a new provider a few are turned on for you;
turn on the others you want. Press the name of a column to sort, for example by price, and the kinds (Chat, Vision…) to filter.
**Enable all** and **Disable all** switch everything that is shown.

There are two switches. The one here says which models **the Hub has**: only those come under **Models in use**. The switch there says
which of them **the Playground and your programs see**. A model that was just turned on is seen at once.

 **Change** corrects what
a model does, and **Add by hand** adds one the provider does not list, with its price if you know it.

- Prices come from the provider's own list, or from the public list of
  [models.dev](https://models.dev) (MIT). The app looks for new prices once a day; only the list is
  downloaded, nothing about you is sent, and Settings can turn it off. Without a connection the last
  list is used. A finished request keeps the cost it had then.
- Costs are estimates: a discount, a subscription or a higher price for very long requests is not
  counted. OpenRouter reports the real cost of a request. Your provider's bill is what counts.
- Update from 0.3.0 or older: a saved provider with no models chosen keeps working. The first time the
  model list is requested all its known models are
  turned on for chat once, and that is saved, so nothing breaks.
- A model is marked **(free)** only when the provider itself reports it, with a `:free` id or a
  zero price in its model list (OpenRouter does).

## Sources (official documentation)

- OpenAI: [text to speech](https://developers.openai.com/api/docs/guides/text-to-speech) (`/v1/audio/speech`, voices, formats), [image generation](https://developers.openai.com/api/docs/guides/image-generation) (Image API, `b64_json`). The API reference pages returned 403 here, so `response_format` handling for DALL-E vs `gpt-image` is from the API's known behaviour, not re-checked.
- DeepSeek: [API docs](https://api-docs.deepseek.com/) (chat; tick Vision for a model that sees pictures).
- Groq: [text to speech](https://console.groq.com/docs/text-to-speech) (`/openai/v1/audio/speech`, Orpheus models; voice list is only the docs' examples).
- Google Gemini: [OpenAI compatibility](https://ai.google.dev/gemini-api/docs/openai) (chat, `images/generations` with `b64_json`, models; no speech).
- Venice AI: [API](https://docs.venice.ai/), its public model list, [privacy](https://docs.venice.ai/overview/privacy). Checked 2026-12-30. Not tried with a real key.
- OpenRouter: [image generation](https://openrouter.ai/docs/features/multimodal/image-generation) (its own `/api/v1/images`, not the OpenAI path: pictures not enabled).
- OpenRouter sign-in: [OAuth PKCE](https://openrouter.ai/docs/guides/overview/auth/oauth). Tried with a real account on 2026-12-29.
- Cerebras: [quickstart](https://inference-docs.cerebras.ai/quickstart), [OpenAI compatibility](https://inference-docs.cerebras.ai/resources/openai), its public model list. Not tried with a real key.
- Free ways to begin (first screen): [OpenRouter](https://openrouter.ai/docs/faq), [Groq](https://console.groq.com/docs/billing-faqs), [Gemini](https://ai.google.dev/gemini-api/docs/billing), [Cohere](https://docs.cohere.com/docs/rate-limits). Checked 2026-12-29. Mistral's free mode [includes no API usage](https://docs.mistral.ai/deployment/ai-studio/tier).
- DeepInfra: [llms.txt index](https://docs.deepinfra.com/llms.txt), [OpenAI Images Generations](https://docs.deepinfra.com/api-reference/image-generation/openai-images-generations.md), [OpenAI Audio Speech](https://docs.deepinfra.com/api-reference/audio/openai-audio-speech.md), [OpenAI Models](https://docs.deepinfra.com/api-reference/models/openai-models.md).
- Together AI: [OpenAI compatibility](https://docs.together.ai/docs/openai-api-compatibility), [audio speech](https://docs.together.ai/reference/audio-speech), [image generation](https://docs.together.ai/reference/post-images-generations) (`width`/`height`, `response_format: base64`).
- Fireworks AI: [OpenAI compatibility](https://docs.fireworks.ai/tools-sdks/openai-compatibility) (completions and chat only). Its image generation is a separate non-OpenAI API and is not enabled.
- ElevenLabs: [text to speech](https://elevenlabs.io/docs/api-reference/text-to-speech/convert) (`POST /v1/text-to-speech/{voice_id}`, `xi-api-key`, `model_id`, `voice_settings.speed`, `output_format`), [voices](https://elevenlabs.io/docs/api-reference/voices/search) (`GET /v2/voices`), [models](https://elevenlabs.io/docs/api-reference/models/list) (`GET /v1/models`).
- Anthropic, Mistral, Ollama Cloud: chat and vision only (no image or speech endpoint is used).
- API key pages: from each provider's quickstart where it names one (DeepSeek, Groq, Ollama, Gemini, OpenRouter, Together, Fireworks); OpenAI, Anthropic, Mistral, DeepInfra and ElevenLabs links are the providers' usual console pages, not quoted in the docs fetched.

Nothing that came with 0.6.0 (video, embeddings, reranking, decision, xAI, Cohere, TypeSafe, `/v1/responses`,
`/v1/messages`) was tried with a paid account yet; it follows the documentation and passes tests
against pretend servers. Also not verified against a live account: DeepInfra's audio response body (if it is JSON with a base64
`audio` field the gateway decodes it, otherwise it passes audio bytes through), the exact
`/v1/openai` prefix of DeepInfra's image and speech paths, Fireworks' `GET /models` list, and the
vision input of each provider's individual models (vision is per model, set by you).
