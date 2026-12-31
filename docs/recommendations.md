# What to use for what

Suggestions for a first setup: which kind of model does which job, and which provider to get it from.
How to add a provider is in [Providers and models](providers.md).

- **No prices here.** They change all the time. The app shows the current ones it knows, and every
  provider has a price page.
- **Families, not versions.** New versions come out every month: take the newest of the family in the list
  that **Test and load models** shows.
- **Suggestions, not test results.** They come from the providers' catalogues and documentation, checked on
  29 December 2026. Try two or three in the **Playground** with your own texts and in your own language.

## Where to start

| You want | Add |
|---|---|
| One key for every kind of model | **OpenRouter** |
| Everything on your own computer, no account | **Ollama** or **LM Studio**; for voice and hearing **My speech server** |
| Open models: chat, voices, pictures, embeddings | **DeepInfra** |
| Very fast answers | **Groq** or **Cerebras** |
| A coding agent | **Anthropic** for Claude Code, **OpenAI** for Codex, or **OpenRouter** for both |

One provider is enough to start. A second one is useful as a spare: put both models behind
[a name of your own](#a-spare-for-every-job), and the second answers when the first fails.

## By job

### Chat

| Need | Look at | From |
|---|---|---|
| Everyday conversation, many requests | DeepSeek Flash, Qwen A3B models, Mistral Nano, Xiaomi MiMo Flash | OpenRouter; DeepInfra (not Mistral); DeepSeek and Mistral also directly |
| Hard questions, long work | the large models of Anthropic, OpenAI and Google | directly, or OpenRouter |
| The shortest wait | what Groq and Cerebras host | Groq, Cerebras |
| Private, offline | a model that fits your graphics card | Ollama, LM Studio |

For a program that calls tools, pick a model whose page lists tool calling. The Hub passes tools on, but
cannot add them to a model that has none. For short replies, a model whose reasoning can be turned off
answers sooner.

### Vision

Qwen A3B models, Gemma, DeepSeek Flash and Gemini Flash all read pictures. If a model that sees is not
marked **Vision**, press **Change** next to it.

Do not send every screenshot: let a decision model, or a plain rule in your program, say when a look is
needed. It costs less, and less of your screen leaves the computer.

### Decisions

A decision model does not write text. It gets a situation and a list of questions, and returns a
probability for every answer you allowed. One request can hold several questions. It suits small, frequent
choices: which mood, which animation, whether to remember this, whether a tool is needed.

| Look at | From |
|---|---|
| Perplexity Decider, Cloudflare Clef, NVIDIA Nemotron Decision, TypeSafe Jev | OpenRouter |
| TypeSafe Jev | TypeSafe |
| Perplexity Decider | Perplexity, through Custom |

```http
POST http://127.0.0.1:16664/v1/decisions

{
  "model": "openrouter/<a decision model>",
  "state": "The user came back after two days and wrote: I missed you!",
  "questions": {
    "mood": { "type": "choice", "instructions": "How does the character feel?",
              "criteria": { "happy": "Glad, warm", "sad": "Hurt, lonely", "calm": "Neutral" } },
    "remember": { "type": "noul", "instructions": "Is this worth remembering for later?" }
  }
}
```

`noul` is a yes-or-no question. Not every model takes every type of question; the provider's error names
the ones it does. The full list is in
[OpenRouter's guide](https://openrouter.ai/docs/guides/features/decisions).

### Voice

| Need | Look at | From |
|---|---|---|
| Simple and light | Kokoro | DeepInfra, OpenRouter, My speech server |
| Laughs and other sounds in the text | Chatterbox Turbo | DeepInfra, OpenRouter |
| Expressive characters | ElevenLabs, Inworld, Fish Audio, Gemini voices | OpenRouter; ElevenLabs also directly; Inworld through Custom |

- Check your language first: many voices are good only in English or Chinese.
- OpenRouter returns mp3 or pcm.
- The Hub sends the sound when all of it is ready, so use short sentences where the wait matters.

### Hearing

| Need | Look at | From |
|---|---|---|
| A safe first choice, many languages | Whisper Large Turbo | Groq, OpenRouter |
| Alternatives to compare | NVIDIA Nemotron ASR, Qwen3 ASR, Voxtral Transcribe | OpenRouter |
| Recordings that stay at home | faster-whisper-server, speaches | My speech server |

The Hub takes a finished recording. Live transcription while you speak is not supported.

### Pictures

| Need | Look at | From |
|---|---|---|
| Quick drafts, many pictures | FLUX Klein | OpenRouter, DeepInfra |
| Better quality | FLUX, Seedream, GPT Image, Gemini image models | OpenRouter; GPT Image also from OpenAI |
| On your computer | FLUX Klein (also changes a picture), Z-Image Turbo, Qwen Image Edit (keeps the same person) | [ComfyUI](comfyui.md), **Get models** |
| Upscaling, another background or light, many styles | the workflows that come with ComfyUI | ComfyUI, [**Get workflows**](comfyui.md#get-workflows) |

To keep a character the same, give its picture with your words and use a model that can change pictures.

### Memory and search

| Need | Look at | From |
|---|---|---|
| Embeddings in many languages | BGE-M3, multilingual E5, Qwen3 Embedding | DeepInfra, OpenRouter |
| Embeddings on your computer | EmbeddingGemma (small, over 100 languages), EmbeddingGemma 2, Qwen3 Embedding, BGE-M3 | Ollama, LM Studio |
| Making long chats shorter | `qwen3:4b-instruct-2507-q4_K_M`, or the model of the chat | Ollama |
| Reranking the results | Cohere Rerank, Qwen3 Reranker | Cohere (its own), OpenRouter (both) |

Choose the embedding model with care: vectors of two models cannot be compared, so changing it means
making all of them again. For the same reason, never put two different embedding models behind one name.

## Providers without a preset

Add them with **Custom** and this address. Turn on only the kinds in the table: the rest of what these
providers offer has an API of its own, which the Hub does not speak.

| Provider | Address | Works for | Good to know |
|---|---|---|---|
| [Vercel AI Gateway](https://vercel.com/docs/ai-gateway) | `https://ai-gateway.vercel.sh/v1` | chat, vision, embeddings, decision | One key for many labs, like OpenRouter |
| [Cloudflare Workers AI](https://developers.cloudflare.com/workers-ai/configuration/open-ai-compatibility/) | `https://api.cloudflare.com/client/v4/accounts/<account id>/ai/v1` | chat, embeddings | Its pictures, voices, hearing and decisions are not at this address |
| [Xiaomi MiMo](https://mimo.mi.com/docs/en-US/api/chat/openai-api-post) | `https://api.xiaomimimo.com/v1` | chat, vision | Its voices have another format here: take them from DeepInfra |
| [Perplexity](https://docs.perplexity.ai/docs/decisions/quickstart) | `https://api.perplexity.ai/v1` | decision | |
| [Inworld](https://docs.inworld.ai/tts/openai-compatibility) | `https://api.inworld.ai/v1` | voice | Voices have their own names, such as `Dennis`; no `aac` |
| [SiliconFlow](https://docs.siliconflow.com) | `https://api.siliconflow.com/v1` | chat, embeddings, voice, hearing | |
| [DeepInfra](https://docs.deepinfra.com/apis/speech), hearing | `https://api.deepinfra.com/v1/openai` | hearing | The DeepInfra preset does not offer hearing yet |
| [DeepInfra](https://docs.deepinfra.com/integrations/clef), decisions | `https://api.deepinfra.com/v1` | decision | A different address from its other models |

If the list of models does not load, use **Add by hand** with the model's id from the provider's page.
None of these has been tried with a real account yet; they follow the providers' documentation.

**Not supported yet:** fal.ai (its API is not OpenAI-compatible), and making a new voice from a description or
a recording (such as MiMo VoiceDesign and VoiceClone): the Hub does not pass on the extra fields they need. A
voice you made on the provider's own page works like any other, by its id.

## Free ways to begin

Ollama and LM Studio cost nothing but electricity. Several cloud providers have a free tier, a daily
allowance or free models, among them OpenRouter (ids that end in `:free`), Google Gemini, Groq, Cloudflare
and Vercel. Before you rely on one:

- read its limits: they are low, change often, and may end without much notice;
- read what happens to your data: free models may have different rules from paid ones;
- check that its terms allow what you do, above all in a program for other people.

## A spare for every job

Under **Models › Your own names** make names after the job, not the model: `chat`, `eyes`, `voice`. Put two
models of different providers behind each. Your programs keep the same name when you change the model,
and the second one answers when the first fails. The exceptions are embeddings, as said above, and voices:
another model does not have the same voice.

## Sources

- Catalogues: [OpenRouter](https://openrouter.ai/api/v1/models?output_modalities=all),
  [DeepInfra](https://api.deepinfra.com/models/list), [Vercel](https://ai-gateway.vercel.sh/v1/models).
- OpenRouter: [decisions](https://openrouter.ai/docs/guides/features/decisions),
  [text to speech](https://openrouter.ai/docs/guides/overview/multimodal/tts),
  [speech to text](https://openrouter.ai/docs/guides/overview/multimodal/stt).
- The other providers: the pages linked in the tables.
