//! Known providers for the catalog: they fill the base URL. "Custom" leaves it empty.
//! What each one offers is what its own docs confirm (docs/providers.md, Sources).

use serde::Serialize;

pub const ALL_SERVICES: &[&str] = &crate::config::SERVICES;
const CHAT: &[&str] = &["chat", "vision", "reasoning"];
const CHAT_EMBED: &[&str] = &["chat", "vision", "reasoning", "embeddings"];
const LOCAL: &[&str] = &["chat", "vision", "reasoning", "embeddings", "decision"];
const OPENAI_VOICES: &[&str] = &[
    "alloy", "ash", "ballad", "coral", "echo", "fable", "nova", "onyx", "sage", "shimmer", "verse", "marin", "cedar",
];

#[derive(Debug, Clone, Copy, Serialize)]
pub struct Preset {
    pub id: &'static str,
    pub name: &'static str,
    pub base_url: &'static str,
    /// "local" (LM Studio / Ollama, here or in the home network), "cloud" (an account with a key),
    /// "custom", "unofficial" (free, no account, run by strangers), "own" (run by the Hub itself); "legacy" presets are not in the catalog, only kept for saved connections.
    pub category: &'static str,
    /// Extra request headers some OpenAI-compatible endpoints want (never the key itself).
    #[serde(skip)]
    pub headers: &'static [(&'static str, &'static str)],
    /// Header the key goes in besides "Authorization: Bearer" (Anthropic reads x-api-key).
    #[serde(skip)]
    pub key_header: &'static str,
    pub services: &'static [&'static str],
    /// "" = OpenAI-compatible; "elevenlabs", "edge" and "tiktok" = small TTS adapters; "speech" = speech.rs; "cohere" = rerank and
    /// the model list live outside its OpenAI-compatible address.
    #[serde(skip)]
    pub adapter: &'static str,
    /// How image requests are shaped: "openai" (size, response_format), "together"
    /// (width/height), "venice" (one picture, a few sizes) or "openrouter" (its own /images).
    #[serde(skip)]
    pub images_style: &'static str,
    /// Formats of coding agents it answers itself: "responses" (Codex), "messages" (Claude Code).
    /// A server of the user's own is simply asked.
    pub agents: &'static [&'static str],
    /// Takes stream_options.include_usage, so a streamed answer can be counted.
    #[serde(skip)]
    pub stream_usage: bool,
    /// The start of its keys, where it is unmistakable: only suggests the provider.
    pub key_prefix: &'static str,
    /// Fixed voice lists where the docs give them (the provider has no voice-list endpoint).
    #[serde(skip)]
    pub voices: &'static [&'static str],
    /// A server of your own may run without a key.
    pub key_optional: bool,
    /// The address field's example, for presets where the user types the address.
    pub address_hint: &'static str,
    pub description: &'static str,
    pub key_url: &'static str,
    pub pricing_url: &'static str,
    /// How one begins without paying, where the provider's docs promise it; never a price.
    pub free_start: &'static str,
    /// Shown before one uses it: who gets the text, and that it may stop. Only "unofficial" ones.
    pub warning: &'static str,
}

const BASE: Preset = Preset {
    id: "",
    name: "",
    base_url: "",
    category: "cloud",
    headers: &[],
    key_header: "",
    services: CHAT,
    adapter: "",
    images_style: "openai",
    agents: &[],
    stream_usage: true,
    key_prefix: "",
    voices: &[],
    key_optional: false,
    address_hint: "",
    description: "",
    key_url: "",
    pricing_url: "",
    free_start: "",
    warning: "",
};

pub const CUSTOM: Preset = Preset {
    id: "custom",
    name: "Custom (OpenAI-compatible)",
    category: "custom",
    services: ALL_SERVICES,
    stream_usage: false,
    key_optional: true,
    address_hint: "https://example.com/v1",
    description: "Any server that speaks the OpenAI API: vLLM, llama.cpp server, LocalAI, a company gateway.",
    ..BASE
};

pub const PRESETS: &[Preset] = &[
    Preset {
        id: "openai",
        name: "OpenAI",
        base_url: "https://api.openai.com/v1",
        services: &["chat", "vision", "reasoning", "tts", "images", "stt", "embeddings"],
        voices: OPENAI_VOICES,
        description: "The original GPT models: strong chat and vision, GPT Image pictures and natural voices.",
        key_url: "https://platform.openai.com/api-keys",
        pricing_url: "https://openai.com/api/pricing/",
        agents: &["responses"],
        key_prefix: "sk-proj-",
        ..BASE
    },
    Preset {
        id: "deepseek",
        name: "DeepSeek",
        base_url: "https://api.deepseek.com/v1",
        services: &["chat", "reasoning"],
        description: "Very cheap, strong chat and reasoning models. Tick Vision for a model that sees pictures.",
        key_url: "https://platform.deepseek.com/api_keys",
        pricing_url: "https://api-docs.deepseek.com/quick_start/pricing",
        ..BASE
    },
    Preset {
        id: "openrouter",
        name: "OpenRouter",
        base_url: "https://openrouter.ai/api/v1",
        description: "One key for hundreds of models from many labs, including free ones. Every kind of model.",
        key_url: "https://openrouter.ai/keys",
        pricing_url: "https://openrouter.ai/models",
        services: ALL_SERVICES,
        agents: &["responses", "messages"],
        images_style: "openrouter",
        free_start: "Free models from several labs, with a daily limit.",
        key_prefix: "sk-or-",
        ..BASE
    },
    Preset {
        id: "groq",
        name: "Groq",
        base_url: "https://api.groq.com/openai/v1",
        services: &["chat", "vision", "reasoning", "tts", "stt"],
        voices: &["troy", "hannah", "austin"],
        description: "Very fast open models on custom chips, plus Orpheus voices and Whisper speech recognition.",
        key_url: "https://console.groq.com/keys",
        pricing_url: "https://groq.com/pricing",
        agents: &["responses"],
        key_prefix: "gsk_",
        free_start: "Free tier with limits. A card is asked for only when you upgrade.",
        ..BASE
    },
    Preset {
        id: "cerebras",
        name: "Cerebras",
        base_url: "https://api.cerebras.ai/v1",
        description: "A few open models on its own chips, made for very fast answers. Pictures only as files, not as web links.",
        key_url: "https://cloud.cerebras.ai",
        pricing_url: "https://www.cerebras.ai/pricing",
        stream_usage: false,
        ..BASE
    },
    Preset {
        id: "mistral",
        name: "Mistral",
        base_url: "https://api.mistral.ai/v1",
        description: "European models: Mistral Large, Pixtral for vision, and embeddings.",
        key_url: "https://console.mistral.ai/api-keys",
        pricing_url: "https://mistral.ai/pricing",
        services: CHAT_EMBED,
        stream_usage: false,
        ..BASE
    },
    Preset {
        id: "ollama",
        name: "Ollama Cloud",
        base_url: "https://ollama.com/v1",
        description: "Big open models hosted by Ollama, the same names you use locally. Chat and vision.",
        key_url: "https://ollama.com/settings/keys",
        pricing_url: "https://ollama.com/pricing",
        ..BASE
    },
    Preset {
        id: "gemini",
        name: "Google Gemini",
        base_url: "https://generativelanguage.googleapis.com/v1beta/openai",
        services: &["chat", "vision", "reasoning", "images", "embeddings"],
        description: "Google Gemini: long context, vision and image generation, with a free tier.",
        key_url: "https://aistudio.google.com/apikey",
        pricing_url: "https://ai.google.dev/gemini-api/docs/pricing",
        key_prefix: "AIza",
        free_start: "Free tier with limits. Google may use what you send there to improve its products.",
        ..BASE
    },
    Preset {
        id: "anthropic",
        name: "Anthropic",
        base_url: "https://api.anthropic.com/v1",
        headers: &[("anthropic-version", "2023-06-01")],
        key_header: "x-api-key",
        description: "Claude models: careful chat and strong vision. The one to use with Claude Code.",
        key_url: "https://console.anthropic.com/settings/keys",
        pricing_url: "https://www.anthropic.com/pricing#api",
        agents: &["messages"],
        key_prefix: "sk-ant-",
        ..BASE
    },
    Preset {
        id: "deepinfra",
        name: "DeepInfra",
        base_url: "https://api.deepinfra.com/v1/openai",
        services: &["chat", "vision", "reasoning", "tts", "images", "embeddings"],
        description: "Cheap open models: DeepSeek, Llama, FLUX images, Kokoro voices.",
        key_url: "https://deepinfra.com/dash/api_keys",
        pricing_url: "https://deepinfra.com/pricing",
        ..BASE
    },
    Preset {
        id: "together",
        name: "Together AI",
        base_url: "https://api.together.ai/v1",
        services: &["chat", "vision", "reasoning", "tts", "images", "embeddings"],
        images_style: "together",
        voices: &["tara", "af_alloy", "friendly sidekick"],
        description: "Open models at low prices: Llama, Qwen, FLUX images and Kokoro / Orpheus voices.",
        key_url: "https://api.together.ai/settings/api-keys",
        pricing_url: "https://www.together.ai/pricing",
        ..BASE
    },
    Preset {
        id: "fireworks",
        name: "Fireworks AI",
        base_url: "https://api.fireworks.ai/inference/v1",
        description: "Fast open chat and vision models (Llama, Qwen, DeepSeek).",
        key_url: "https://app.fireworks.ai/settings/users/api-keys",
        pricing_url: "https://fireworks.ai/pricing",
        services: CHAT_EMBED,
        key_prefix: "fw_",
        ..BASE
    },
    Preset {
        id: "xai",
        name: "xAI",
        base_url: "https://api.x.ai/v1",
        services: &["chat", "vision", "reasoning", "images"],
        agents: &["responses"],
        key_prefix: "xai-",
        description: "Grok models: chat, vision, reasoning and pictures.",
        key_url: "https://console.x.ai",
        pricing_url: "https://docs.x.ai/docs/models",
        ..BASE
    },
    Preset {
        id: "venice",
        name: "Venice AI",
        base_url: "https://api.venice.ai/api/v1",
        services: &["chat", "vision", "reasoning", "tts", "images", "stt", "embeddings"],
        images_style: "venice",
        agents: &["responses"],
        // Of Kokoro, its usual voice; the other models have their own, and the Hub reads them from its list.
        voices: &["af_sky"],
        description: "Many models, with private ones that keep nothing of what you send. Each model says how private it is.",
        key_url: "https://venice.ai/settings/api",
        pricing_url: "https://docs.venice.ai/pricing",
        ..BASE
    },
    Preset {
        id: "cohere",
        name: "Cohere",
        base_url: "https://api.cohere.ai/compatibility/v1",
        services: &["chat", "vision", "reasoning", "embeddings", "rerank"],
        adapter: "cohere",
        description: "Search models: embeddings and reranking in many languages, and Command for chat.",
        key_url: "https://dashboard.cohere.com/api-keys",
        free_start: "Free trial key with a monthly limit.",
        pricing_url: "https://cohere.com/pricing",
        ..BASE
    },
    Preset {
        id: "typesafe",
        name: "TypeSafe",
        base_url: "https://api.typesafe.ai/v1",
        services: &["decision"],
        description: "Jev decision models: ask typed questions about a text or picture, get typed answers with a confidence.",
        key_url: "https://docs.typesafe.ai",
        pricing_url: "https://docs.typesafe.ai",
        ..BASE
    },
    Preset {
        id: "elevenlabs",
        name: "ElevenLabs",
        base_url: "https://api.elevenlabs.io",
        services: &["tts"],
        adapter: "elevenlabs",
        description: "The most natural voices, many languages, your own cloned voices. Speech only.",
        key_url: "https://elevenlabs.io/app/settings/api-keys",
        pricing_url: "https://elevenlabs.io/pricing/api",
        ..BASE
    },
    Preset {
        id: "lmstudio-local",
        name: "LM Studio",
        base_url: "http://localhost:1234/v1",
        category: "local",
        address_hint: "http://localhost:1234/v1",
        key_optional: true,
        description: "On this PC (Developer › Start Server), or on another computer in your home network (Serve on Local Network there): change the address. A key only if you turned on Require Authentication.",
        services: LOCAL,
        ..BASE
    },
    Preset {
        id: "ollama-local",
        name: "Ollama (Local)",
        base_url: "http://localhost:11434/v1",
        category: "local",
        address_hint: "http://localhost:11434/v1",
        key_optional: true,
        description: "On this PC, or on another computer in your home network (OLLAMA_HOST=0.0.0.0 there): change the address. No key needed.",
        services: LOCAL,
        ..BASE
    },
    Preset {
        id: crate::comfy::PRESET,
        name: "ComfyUI",
        base_url: "http://127.0.0.1:8188",
        category: "local",
        services: &["images", "video"],
        adapter: "comfyui",
        key_optional: true,
        address_hint: "http://127.0.0.1:8188",
        description: "Pictures and videos with Flux, Qwen Image, Z-Image and Wan. Your own copy, installed or portable: the Hub starts it when it is needed.",
        ..BASE
    },
    Preset {
        id: "pocket",
        name: "Pocket TTS",
        base_url: "http://127.0.0.1/pocket",
        category: "own",
        services: &["tts"],
        adapter: "speech",
        key_optional: true,
        description: "Comes with the Hub and speaks when another voice fails. Small natural voices for the processor: 23 of them, each in English, French, German, Portuguese, Italian, Spanish and Dutch. By Kyutai (CC BY 4.0), free, works without internet. About 0.25 GB a language.",
        stream_usage: false,
        ..BASE
    },
    Preset {
        id: "kokoro",
        name: "Kokoro",
        base_url: "http://127.0.0.1/kokoro",
        category: "own",
        services: &["tts"],
        adapter: "speech",
        key_optional: true,
        description: "Natural voices on this computer: English, Spanish, French, Italian, Portuguese, Hindi, Japanese and Chinese. Free, works without internet. About 0.4 GB.",
        stream_usage: false,
        ..BASE
    },
    Preset {
        id: "piper",
        name: "Piper",
        base_url: "http://127.0.0.1/piper",
        category: "own",
        services: &["tts"],
        adapter: "speech",
        key_optional: true,
        description: "Light and quick voices on this computer in many languages, Bulgarian too. Free, works without internet. About 60 MB a voice.",
        stream_usage: false,
        ..BASE
    },
    Preset {
        id: "supertonic",
        name: "Supertonic",
        base_url: "http://127.0.0.1/supertonic",
        category: "own",
        services: &["tts"],
        adapter: "speech",
        key_optional: true,
        description: "Ten natural voices on this computer, and each speaks 31 languages, Bulgarian too: the same voice in all of them. Free, quick without a graphics card, works without internet. About 0.4 GB. Its licence (OpenRAIL-M) forbids harmful uses, such as posing as a real person without their consent.",
        stream_usage: false,
        ..BASE
    },
    Preset {
        id: "moss",
        name: "MOSS",
        base_url: "http://127.0.0.1/moss",
        category: "own",
        services: &["tts"],
        adapter: "speech",
        key_optional: true,
        description: "Voices on this computer in 20 languages, Chinese, Japanese and Korean too, and voices of your own: it learns one from some seconds of a recording. Starts to speak at once, without a graphics card. Free, works without internet. About 0.8 GB.",
        stream_usage: false,
        ..BASE
    },
    Preset {
        id: "kitten",
        name: "Kitten",
        base_url: "http://127.0.0.1/kitten",
        category: "own",
        services: &["tts"],
        adapter: "speech",
        key_optional: true,
        description: "73 voices on this computer in 16 languages, eleven of them characters: a grandmother, an officer, a blues singer, a sports announcer. Small and quick without a graphics card. Free, works without internet. About 0.3 GB.",
        stream_usage: false,
        ..BASE
    },
    Preset {
        id: "parakeet",
        name: "Parakeet",
        base_url: "http://127.0.0.1/parakeet",
        category: "own",
        services: &["stt"],
        adapter: "speech",
        key_optional: true,
        description: "Understands speech on this computer in 25 European languages, Bulgarian too. Free, nothing you say leaves it. Very quick; it finds out the language by itself. About 0.7 GB.",
        stream_usage: false,
        ..BASE
    },
    Preset {
        id: "whisper",
        name: "Whisper",
        base_url: "http://127.0.0.1/whisper",
        category: "own",
        services: &["stt"],
        adapter: "speech",
        key_optional: true,
        description: "Understands speech on this computer in nearly 100 languages, best when you say which one. Large v3 Turbo, on any graphics card; it holds less than 1 GB of it. Free, nothing you say leaves it. About 0.6 GB.",
        stream_usage: false,
        ..BASE
    },
    Preset {
        id: "cohere-nano",
        name: "Cohere Nano",
        base_url: "http://127.0.0.1/cohere-nano",
        category: "own",
        services: &["stt"],
        adapter: "speech",
        key_optional: true,
        description: "Understands speech on this computer in 14 languages, Chinese, Japanese and Korean among them, but not Russian or Turkish. Light, on any graphics card. Free, nothing you say leaves it. About 0.55 GB.",
        stream_usage: false,
        ..BASE
    },
    // The two below are not in the catalog any more ("legacy"): LM Studio and Ollama (Local)
    // take any address. They stay so connections saved with them (0.3.x) still open.
    Preset {
        id: "lmstudio-network",
        name: "LM Studio on another computer",
        category: "legacy",
        address_hint: "http://192.168.1.20:1234/v1",
        key_optional: true,
        description: "LM Studio running on a laptop or a second PC in your home network (Developer › Serve on Local Network).",
        services: LOCAL,
        ..BASE
    },
    Preset {
        id: "ollama-network",
        name: "Ollama on another computer",
        category: "legacy",
        address_hint: "http://192.168.1.20:11434/v1",
        key_optional: true,
        description: "Ollama running on a laptop or a second PC in your home network (OLLAMA_HOST=0.0.0.0 on that computer).",
        services: LOCAL,
        ..BASE
    },
    Preset {
        id: crate::edge::PRESET,
        name: "Edge voices",
        base_url: "https://speech.platform.bing.com",
        category: "unofficial",
        services: &["tts"],
        adapter: "edge",
        key_optional: true,
        description: "The natural voices Microsoft Edge reads pages with: over 300, in many languages, Bulgarian too. Free, no account.",
        warning: "Microsoft made these voices for its Edge browser, not for other programs, and can close them at any time. Every text you turn into speech goes to Microsoft. When you add them, the open program edge-tts and Python are downloaded once and kept in the Hub's folder: that can take a minute.",
        stream_usage: false,
        ..BASE
    },
    Preset {
        id: "tiktok",
        name: "TikTok voices",
        base_url: "https://ottsy.weilbyte.dev",
        category: "unofficial",
        services: &["tts"],
        adapter: "tiktok",
        key_optional: true,
        description: "The voices known from TikTok videos, in several languages. Free, no account.",
        warning: "This is not TikTok's own service. Every text you turn into speech goes to a public server that somebody runs for free (ottsy.weilbyte.dev). It can stop at any time. Do not send anything private.",
        stream_usage: false,
        ..BASE
    },
    Preset {
        id: "tts-server",
        name: "My speech server",
        category: "custom",
        services: &["tts", "stt"],
        address_hint: "http://192.168.1.20:8880/v1",
        key_optional: true,
        description: "Your own OpenAI-compatible speech server, for voices (Kokoro-FastAPI, openedai-speech) or speech recognition (speaches, faster-whisper-server, LocalAI), here or on another computer.",
        stream_usage: false,
        ..BASE
    },
];

pub fn preset_for(id: &str) -> Option<&'static Preset> {
    if id == CUSTOM.id {
        return Some(&CUSTOM);
    }
    PRESETS.iter().find(|p| p.id == id)
}

/// Services a preset's docs confirm; a custom endpoint may offer any of them.
pub fn preset_services(id: &str) -> &'static [&'static str] {
    preset_for(id).map(|p| p.services).unwrap_or(ALL_SERVICES)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn every_preset_has_a_unique_id_and_valid_services() {
        let mut seen = std::collections::HashSet::new();
        for preset in PRESETS.iter().chain(std::iter::once(&CUSTOM)) {
            assert!(seen.insert(preset.id), "duplicate {}", preset.id);
            assert!(!preset.services.is_empty());
            assert!(preset.services.iter().all(|s| ALL_SERVICES.contains(s)));
            if preset.category == "cloud" {
                assert!(preset.base_url.starts_with("https://"), "{}", preset.id);
                assert!(!preset.key_optional);
            }
        }
    }

    #[test]
    fn the_local_section_is_what_runs_on_your_own_computer() {
        let local: Vec<_> = PRESETS.iter().filter(|p| p.category == "local").map(|p| p.name).collect();
        assert_eq!(local, ["LM Studio", "Ollama (Local)", "ComfyUI"]);
        // Connections saved with the old "on another computer" presets still find theirs.
        assert!(preset_for("lmstudio-network").is_some() && preset_for("ollama-network").is_some());
    }

    #[test]
    fn unofficial_services_say_so_and_take_no_key() {
        let unofficial: Vec<_> = PRESETS.iter().filter(|p| p.category == "unofficial").collect();
        assert_eq!(unofficial.iter().map(|p| p.id).collect::<Vec<_>>(), ["edge", "tiktok"]);
        for preset in PRESETS.iter() {
            assert_eq!(preset.category == "unofficial", !preset.warning.is_empty(), "{}", preset.id);
        }
        assert!(unofficial.iter().all(|p| p.key_optional && p.key_url.is_empty() && p.base_url.starts_with("https://")));
    }

    #[test]
    fn voices_and_hearing_of_this_computer_need_no_key() {
        let own: Vec<_> = PRESETS.iter().filter(|p| p.category == "own").collect();
        assert_eq!(own.iter().map(|p| p.id).collect::<Vec<_>>(), crate::speech::ENGINES);
        assert!(own.iter().all(|p| p.key_optional && p.adapter == "speech" && crate::speech::models(p.id)[0].services == p.services));
    }

    #[test]
    fn cerebras_is_ready_to_use() {
        let preset = preset_for("cerebras").expect("a preset");
        assert_eq!((preset.base_url, preset.category), ("https://api.cerebras.ai/v1", "cloud"));
        assert_eq!(preset.services, CHAT);
        assert!(preset.key_url.starts_with("https://cloud.cerebras.ai"));
    }

    #[test]
    fn free_ways_to_begin_name_no_price() {
        let free: Vec<_> = PRESETS.iter().filter(|p| !p.free_start.is_empty()).collect();
        assert_eq!(free.iter().map(|p| p.id).collect::<Vec<_>>(), ["openrouter", "groq", "gemini", "cohere"]);
        for preset in free {
            assert!(preset.category == "cloud" && !preset.free_start.contains(['$', '€']), "{}", preset.id);
        }
    }

    #[test]
    fn anthropic_sends_its_headers() {
        let preset = preset_for("anthropic").unwrap();
        assert_eq!(preset.key_header, "x-api-key");
        assert_eq!(preset.headers, &[("anthropic-version", "2023-06-01")]);
    }
}
