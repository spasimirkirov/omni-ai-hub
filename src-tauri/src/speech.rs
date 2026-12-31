//! Voices and hearing on this computer: Kokoro, Piper, Supertonic, MOSS and Kitten speak, Parakeet, Whisper and Cohere Nano
//! hear. Each runs in a small program of its own (helper.rs); nothing of them is inside the Hub. A new one also says in `takes`
//! how much of the graphics card it holds: by that room.rs and "auto" decide.

use std::collections::BTreeMap;
use std::path::{Path, PathBuf};
use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::{Arc, Mutex, OnceLock};
use std::time::Duration;

use base64::Engine;
use serde::{Deserialize, Serialize};
use serde_json::{json, Value};

use crate::downloads::{Get, What};
use crate::engine::{self, Package};
use crate::helper::Helper;
use crate::sound::Sound;
use crate::store::Store;
use crate::tools::Tools;
use crate::upstream::{Failover, OfferedModel, UpstreamError};

/// The ids of their presets.
pub const ENGINES: [&str; 8] = ["kokoro", "piper", "supertonic", "moss", "kitten", "parakeet", "whisper", "cohere-nano"];
pub const HEARING: [&str; 3] = ["parakeet", "whisper", "cohere-nano"];
/// The graphics card, and the processor while the card is needed for something else. Only when the user chose it.
const AUTO: &str = "auto";
/// What they need is taken as it was on this day.
const AS_OF: &str = "2026-12-29T00:00:00Z";
const SCRIPT: &str = include_str!("speech_here.py");
const KOKORO_FILES: &str = "https://github.com/thewh1teagle/kokoro-onnx/releases/download/model-files-v1.1";
const PIPER_FILES: &str = "https://huggingface.co/rhasspy/piper-voices/resolve/b35e8d70c72a6e090b48d2886a80bce91d8a9593";
const PARAKEET_FILES: &str = "https://huggingface.co/istupakov/parakeet-tdt-0.6b-v3-onnx/resolve/14bad591109f9512ad41f964d38c55b3c5d4a67e";
const WHISPER_FILES: &str = "https://huggingface.co/onnx-community/whisper-large-v3-turbo/resolve/20ccdf3fb3c2a33b7f66a4da0ce50b4b1c2db0c0";
/// The same model and program as in Pal Engine; whisper.cpp itself publishes no build with Vulkan.
const WHISPER_CPP_MODEL: &str = "https://huggingface.co/ggerganov/whisper.cpp/resolve/5359861c739e955e79d9a303bcbc70fb988958b1";
const WHISPER_CPP_CARD: &str = "https://github.com/spasimirkirov/whisper-vulkan/releases/download/v1.8.2/whisper-vulkan-bin-x64.zip";
const WHISPER_CPP_PROCESSOR: &str = "https://github.com/ggml-org/whisper.cpp/releases/download/v1.8.2/whisper-bin-x64.zip";
const COHERE_FILES: &str = "https://huggingface.co/handy-computer/cohere-transcribe-2.0-nano-gguf/resolve/e964315c3683c5c767418452ccce0819f455ac11";
const COHERE_LANGUAGES: &str = "ar de el en es fr it ja ko nl pl pt vi zh";
const SUPERTONIC_FILES: &str = "https://huggingface.co/Supertone/supertonic-3/resolve/3cadd1ee6394adea1bd021217a0e650ede09a323";
const MOSS_FILES: &str = "https://huggingface.co/OpenMOSS-Team/MOSS-TTS-Nano-100M-ONNX/resolve/1a901c370ea95b087bb36ed0b6e227c51c9801ef";
const MOSS_SOUND_FILES: &str = "https://huggingface.co/OpenMOSS-Team/MOSS-Audio-Tokenizer-Nano-ONNX/resolve/ceff0d0749bfb3fa2d61149794ec6feef0d1e1ae";
/// Every voice of MOSS speaks them, also the user's own ones.
const MOSS_LANGUAGES: &str = "ar cs da de el en es fa fr he hu it ja ko pl pt ru sv tr zh";
/// Those of its ready voices that are not named after somebody, or after a figure of somebody else's.
const MOSS_VOICES: [(&str, &str, &str); 9] = [
    ("Ava", "en-US", "female"), ("Bella", "en-US", "female"), ("Adam", "en-US", "male"), ("Nathan", "en-US", "male"),
    ("Junhao", "zh-CN", "male"), ("Zhiming", "zh-CN", "male"), ("Weiguo", "zh-CN", "male"), ("Yuewen", "zh-CN", "female"), ("Lingyu", "zh-CN", "female"),
];
const KITTEN_FILES: &str = "https://huggingface.co/KittenML/kitten-tts-2-mini/resolve/8e89ae2a718ee4bb893c67d67657e520e6112faf";
/// Name, gender, languages and what kind of person it sounds like (made from their config.json).
const KITTEN_VOICES: &str = include_str!("../kitten_voices.txt");
/// Its package names all that its bigger models need; this one needs none of it.
const KITTEN_WITHOUT: &str = "torch torchaudio transformers librosa diffusers omegaconf hydra-core s3tokenizer resemble-perth pyloudnorm scipy einops kitten-text-processing spacy-curated-transformers";
const MOST_OWN: usize = 200;
/// Every voice of Supertonic speaks all of them.
const SUPERTONIC_LANGUAGES: &str = "ar bg cs da de el en es et fi fr hi hr hu id it ja ko lt lv nl pl pt ro ru sk sl sv tr uk vi";
const PARAKEET_LANGUAGES: &str = "bg cs da de el en es et fi fr hr hu it lt lv mt nl pl pt ro ru sk sl sv uk";
/// Public domain, so it can be the first one for everybody.
const PIPER_FIRST: &str = "en_US-ljspeech-medium";
const KOKORO_VOICES: &str = "af_heart af_alloy af_aoede af_bella af_jessica af_kore af_nicole af_nova af_river af_sarah af_sky am_adam am_echo am_eric am_fenrir am_liam \
    am_michael am_onyx am_puck am_santa bf_alice bf_emma bf_isabella bf_lily bm_daniel bm_fable bm_george bm_lewis ef_dora em_alex em_santa ff_siwis hf_alpha hf_beta \
    hm_omega hm_psi if_sara im_nicola jf_alpha jf_gongitsune jf_nezumi jf_tebukuro jm_kumo pf_dora pm_alex pm_santa zf_xiaobei zf_xiaoni zf_xiaoxiao zf_xiaoyi zm_yunjian zm_yunxi \
    zm_yunxia zm_yunyang";

/// A voice of Piper (piper_voices.json, made from their own list).
#[derive(Deserialize)]
struct PiperVoice {
    id: String,
    file: String,
    size: u64,
    sha256: String,
    settings: u64,
    settings_sha256: String,
    /// "" = free for everything; else what to know.
    note: String,
}

fn piper_voices() -> &'static [PiperVoice] {
    static LIST: OnceLock<Vec<PiperVoice>> = OnceLock::new();
    LIST.get_or_init(|| serde_json::from_str(include_str!("../piper_voices.json")).expect("piper_voices.json"))
}

#[derive(Debug, Clone, Serialize, PartialEq)]
pub struct Device {
    id: &'static str,
    name: &'static str,
    note: &'static str,
}

/// Whisper runs in whisper.cpp, which needs much less memory than ONNX Runtime does for it.
fn whisper_cpp(engine: &str) -> bool {
    engine == "whisper" && cfg!(all(windows, target_arch = "x86_64"))
}

/// It uses any card through Vulkan and has nothing of its own for CUDA.
fn through_vulkan(engine: &str) -> bool {
    whisper_cpp(engine) || engine == "cohere-nano"
}

const CARDS: bool = cfg!(all(target_arch = "x86_64", any(windows, target_os = "linux")));

/// Where one can run on this computer, the best first.
pub fn devices(engine: &str, nvidia: bool) -> Vec<Device> {
    let slow = engine == "whisper";
    let processor = Device { id: "cpu", name: "Processor", note: if slow { "Leaves the graphics card alone. Needs some seconds for every sentence." } else { "Leaves the graphics card alone. Quick enough for a conversation." } };
    if !CARDS {
        return vec![processor];
    }
    let auto = Device { id: AUTO, name: "Automatic", note: "The graphics card, and the processor while a picture or a video is made or the card is full." };
    let vulkan = through_vulkan(engine);
    let any = if vulkan || !cfg!(windows) { "AMD, Intel or NVIDIA, through Vulkan." } else { "AMD, Intel or NVIDIA, through Direct3D 12." };
    let any = Device { id: "gpu", name: if vulkan { "Graphics card" } else { "Any graphics card" }, note: any };
    if vulkan {
        return vec![any, auto, processor];
    }
    let mut list = vec![processor, auto];
    if nvidia {
        let note = if engine == "moss" { "Not quicker than the processor for this one, and it holds 2.9 GB of the card." } else { "The quickest. Downloads about 0.8 GB more, and takes memory of the graphics card." };
        list.push(Device { id: "cuda", name: "NVIDIA (CUDA)", note });
    }
    list.push(any);
    list
}

/// What it holds on the graphics card while it works, about; measured on an RTX 5080 (Cohere Nano: by its makers, Piper: a guess).
pub fn takes(engine: &str) -> u64 {
    crate::machine::MB * match engine {
        "kokoro" => 1200,
        "piper" => 500,
        "supertonic" => 1200,
        "moss" => 2900,
        "kitten" => 750,
        "parakeet" => 2700,
        "whisper" if !whisper_cpp(engine) => 4300,
        "whisper" => 850,
        _ => 700,
    }
}

/// What the program needs, for uv.
fn header(engine: &str, device: &str) -> String {
    let runtime = match device {
        "cuda" => "onnxruntime-gpu[cuda,cudnn]==1.32.0",
        "gpu" => "onnxruntime-webgpu==1.27.0",
        _ => "onnxruntime==1.32.0",
    };
    let library = match engine {
        // The second one reads Japanese and Chinese.
        "kokoro" => "kokoro-onnx==0.7.0\", \"misaki[ja,zh]==0.9.4\", \"unidic-lite==1.0.8",
        "kitten" => "kittenml==0.9.9\", \"misaki[en,ja]==0.9.4\", \"unidic-lite==1.0.8\", \"en-core-web-sm @ https://github.com/explosion/spacy-models/releases/download/en_core_web_sm-3.8.0/en_core_web_sm-3.8.0-py3-none-any.whl",
        "piper" => "piper-tts==1.9.3",
        "supertonic" => "supertonic==1.3.1",
        "moss" => "sentencepiece==0.2.3",
        "cohere-nano" => "transcribe-cpp==0.6.0",
        _ => "onnx-asr==0.13.0",
    };
    // These two bring a program of their own.
    let needs = match engine {
        _ if whisper_cpp(engine) => String::new(),
        "cohere-nano" => format!("\"{library}\", "),
        _ => format!("\"{library}\", \"{runtime}\", "),
    };
    // The libraries ask for the plain runtime, which would lie over the chosen one, and for some that are not used here.
    let mut without: Vec<&str> = if device == "cpu" || through_vulkan(engine) { vec![] } else { vec!["onnxruntime"] };
    if matches!(engine, "kokoro" | "kitten") {
        without.extend(["pyopenjtalk", "unidic"]);
    }
    if engine == "kitten" {
        without.extend(KITTEN_WITHOUT.split(' '));
    }
    let without = without.iter().map(|name| format!("\"{name}; sys_platform == 'never'\"")).collect::<Vec<_>>().join(", ");
    let instead = if without.is_empty() { String::new() } else { format!("# override-dependencies = [{without}]\n") };
    format!("# /// script\n# requires-python = \"==3.12.*\"\n# dependencies = [{needs}\"soundfile==0.14.0\", \"av==19.1.0\"]\n# [tool.uv]\n# exclude-newer = \"{AS_OF}\"\n{instead}# ///\n")
}

/// (name on the disk, where it comes from)
fn files(engine: &str, device: &str, voice: &str) -> Vec<(String, Package)> {
    let package = |url: String, size: u64, sha256: &str| Package { url, size, sha256: sha256.into() };
    let from = |base: &str, list: &[(&str, u64, &str)]| list.iter().map(|(name, size, sha)| (name.to_string(), package(format!("{base}/{name}"), *size, sha))).collect::<Vec<_>>();
    match engine {
        "kokoro" => from(KOKORO_FILES, &[
            ("kokoro-v1.0.onnx", 325_505_369, "beb0d1848dee9a49da392cc3df26958d46cfa35d321edf434f52949153f0df3a"),
            ("voices-v1.0.bin", 28_214_398, "bca610b8308e8d99f32e6fe4197e7ec01679264efed0cac9140fe9c29f1fbf7d"),
        ]),
        "piper" => piper_voices().iter().filter(|v| v.id == voice).flat_map(|v| {
            let url = format!("{PIPER_FILES}/{}", v.file);
            [(format!("{voice}.onnx.json"), package(format!("{url}.json"), v.settings, &v.settings_sha256)), (format!("{voice}.onnx"), package(url, v.size, &v.sha256))]
        }).collect(),
        "supertonic" => from(SUPERTONIC_FILES, &[
            ("onnx/tts.json", 8253, "42078d3aef1cd43ab43021f3c54f47d2d75ceb4e75f627f118890128b06a0d09"),
            ("onnx/unicode_indexer.json", 277_676, "9bf7346e43883a81f8645c81224f786d43c5b57f3641f6e7671a7d6c493cb24f"),
            ("onnx/duration_predictor.onnx", 3_700_147, "c3eb91414d5ff8a7a239b7fe9e34e7e2bf8a8140d8375ffb14718b1c639325db"),
            ("onnx/text_encoder.onnx", 36_416_150, "c7befd5ea8c3119769e8a6c1486c4edc6a3bc8365c67621c881bbb774b9902ff"),
            ("onnx/vector_estimator.onnx", 256_534_781, "883ac868ea0275ef0e991524dc64f16b3c0376efd7c320af6b53f5b780d7c61c"),
            ("onnx/vocoder.onnx", 101_424_195, "085de76dd8e8d5836d6ca66826601f615939218f90e519f70ee8a36ed2a4c4ba"),
            ("voice_styles/F1.json", 292_046, "bbdec6ee00231c2c742ad05483df5334cab3b52fda3ba38e6a07059c4563dbc2"),
            ("voice_styles/F2.json", 292_423, "7c722c6a72707b1a77f035d67f0d1351ba187738e06f7683e8c72b1df3477fc6"),
            ("voice_styles/F3.json", 290_794, "12f6ef2573baa2defa1128069cb59f203e3ab67c92af77b42df8a0e3a2f7c6ab"),
            ("voice_styles/F4.json", 291_808, "c2fa764c1225a76dfc3e2c73e8aa4f70d9ee48793860eb34c295fff01c2e032b"),
            ("voice_styles/F5.json", 291_479, "45966e73316415626cf41a7d1c6f3b4c70dbc1ba2bee5c1978ef0ce33244fc8d"),
            ("voice_styles/M1.json", 291_748, "e35604687f5d23694b8e91593a93eec0e4eca6c0b02bb8ed69139ab2ea6b0a5b"),
            ("voice_styles/M2.json", 292_055, "b76cbf62bac707c710cf0ae5aba5e31eea1a6339a9734bfae33ab98499534a50"),
            ("voice_styles/M3.json", 290_198, "ea1ac35ccb91b0d7ecad533a2fbd0eec10c91513d8951e3b25fbba99954e159b"),
            ("voice_styles/M4.json", 291_522, "ca8eefad4fcd989c9379032ff3e50738adc547eeb5e221b82593a6d7b3bac303"),
            ("voice_styles/M5.json", 291_469, "dd22b92740314321f8ae11c5e87f8dd60d060f15dd3a632b5adf77f471f77af2"),
        ]),
        "kitten" => from(KITTEN_FILES, &[
            ("config.json", 18_475, "fb960637bf495a6cd363044ca4fb5d358cb7eba7fb3eb233c1914455f64e72fa"),
            ("vocab.json", 1_324, "b007200ac2a7973ac25c509f8346815076b9d9f33758cb0bfe4de99e2f58f851"),
            ("kitten_tts_2_mini.onnx", 82_711_386, "fa821c1cdd8f7fbfdbd5d1cae0a767673871d62696b85af7db059a9bd26b42d2"),
            ("voices_da.npz", 1_567_468, "a4d191e87175519bab110aed747ccdb48586455b9c4896aa74c2d269766d8eef"),
            ("voices_de.npz", 6_792_294, "b33f8c44a7f3968ed53aca31666bed9110d5ab0023a75dc69125f3e3218e9a9d"),
            ("voices_en.npz", 5_747_328, "5c18573d075f53f6f218c2056dfc84ad10e976e81e23d55e5a7a6adc6e9135a4"),
            ("voices_es.npz", 6_792_300, "3de943ddab5eeced04a42c732d39152802df01fd94f194181a7bc5bd60d52c3b"),
            ("voices_fi.npz", 2_612_426, "7764dec2e1e21cae23d623e9b9ccb5d15122f1fbbc582e40fbd57c53e3ce2c73"),
            ("voices_fr.npz", 4_179_894, "df2f679a9b3b73b6b3cf14003a782804db1a22985f68f3912859598249dcd79e"),
            ("voices_hi.npz", 2_089_954, "ce6d14445f10b16347daa9385f411d87f8cc73d989f5467c0fd975abdf906329"),
            ("voices_it.npz", 6_792_298, "1c9d98962dd50e240450d5316a1ad80f32d67f9b2919c9419422359d1c4333d6"),
            ("voices_ja.npz", 2_612_432, "17293773d30660c39120541586451aa66c0a8e8b58590e38381e22dc1bf6d271"),
            ("voices_ko.npz", 1_567_476, "d3d5295000153ad90f7a321769cd4647b8db42612feaf6e3d6e765f1c35b9daf"),
            ("voices_nl.npz", 2_612_428, "d1862bfe3554d1c47d22dc44ed943335ba695cbbe6d5324a129365fadf22238d"),
            ("voices_pt.npz", 6_792_306, "83dc34bca3e2c454548d8d63cda7830aa22748cc1a0643fa5bdac445fe8f4f57"),
            ("voices_ru.npz", 6_792_308, "f998f1fce7b19a0714c47b99aaaa06c8ab94be13e1dfb3acf8a6a6c2b97a05f2"),
            ("voices_sv.npz", 1_567_468, "73c6b92a0be1c970bd0334b0099a57354057930c40911d17c6dfc0347c6b1cba"),
            ("voices_sw.npz", 2_089_952, "809450b8dc88cae0e042ad935c1e5751b9a2448a2251c51f29285cc6d3f46e09"),
            ("voices_tr.npz", 1_044_986, "d2af4c7636381c26ad3252002021cbacef130b401e45ed5d4ee079f901b61920"),
        ]),
        "moss" => {
            let mut list = from(MOSS_FILES, &[
                ("browser_poc_manifest.json", 503_354, "097d80e993dc29f0bae427590b4f77084a161cb578b50d82c29f455d5faa9eee"),
                ("tts_browser_onnx_meta.json", 4487, "3edf25232dcd0af3d061c837e9a968a39e2f8592e06777d740503c4f2244f95c"),
                ("tokenizer.model", 470_897, "c353ee1479b536bf414c1b247f5542b6607fb8ae91320e5af1781fee200fddff"),
                ("moss_tts_prefill.onnx", 283_305, "d56126dcd0574c2f15d98fc6b35eda68d0386b5bd9c5e38e28548d6f2ea8f3db"),
                ("moss_tts_decode_step.onnx", 291_483, "698cbc2fc1c2feca16e5895614ed52bbb32ded10f236c076f477b2e69abf32d8"),
                ("moss_tts_local_fixed_sampled_frame.onnx", 471_262, "40cdb00efc171c450cf91468e01429caa41b0252222cd308e978f58fe354afa8"),
                ("moss_tts_global_shared.data", 440_813_568, "bce8312c3df6a44545302cae229b61054fe0672e0b252ba59cba47adeed831dc"),
                ("moss_tts_local_shared.data", 229_678_080, "bae7782032c0fb12490ab42afe009f87ae6c75a0f0596fc7b5c08e4d5ee93916"),
            ]);
            list.extend(from(MOSS_SOUND_FILES, &[
                ("codec_browser_onnx_meta.json", 17_036, "3e291c883bb7d11ff2fe8e964e3e495519760358859f35c951254c7741592731"),
                ("moss_audio_tokenizer_decode_step.onnx", 351_400, "9527c86a29e1837edec1f74db57d5eeaadb3a715af3382703566460afed25855"),
                ("moss_audio_tokenizer_decode_shared.data", 44_198_912, "e69d52e0f4e84ca27850557ee54face46632d3a5a16c89bd246c7c408466dcad"),
                ("moss_audio_tokenizer_encode.onnx", 815_775, "eadea4a645abdcf98714c7aead122ee2ce7da6e080f9f80b977cd1ca8e19473a"),
                ("moss_audio_tokenizer_encode.data", 44_507_136, "aa751265b2bab2887eac224484546b194875aa7494b607115439b3dc6b228a2c"),
            ]));
            list
        }
        // An archive is unpacked into a folder of its name.
        "whisper" if whisper_cpp(engine) => vec![
            ("ggml-large-v3-turbo-q5_0.bin".into(), package(format!("{WHISPER_CPP_MODEL}/ggml-large-v3-turbo-q5_0.bin"), 574_041_195, "394221709cd5ad1f40c46e6031ca61bce88931e6e088c188294c6d5a55ffa7e2")),
            if device == "cpu" {
                ("whisper-cpp-cpu-1.8.2.zip".into(), package(WHISPER_CPP_PROCESSOR.into(), 3_832_432, "b1514ebc099765e39fa37eb780b92a140a94c86bb0b3b3d98226b38825979732"))
            } else {
                ("whisper-cpp-vulkan-1.8.2.zip".into(), package(WHISPER_CPP_CARD.into(), 15_451_577, "3e8e63284cd8b2b5d29490c80053925a42d8c89064ef0c9c9873733820bb7f89"))
            },
        ],
        "cohere-nano" => from(COHERE_FILES, &[("cohere-transcribe-2.0-nano-Q8_0.gguf", 527_797_280, "2afb16bce03e75f2c25aefc3dbc0eaba8734a98a6ddb3bba50147d6b6fcbcd89")]),
        "whisper" => {
            let mut list = from(WHISPER_FILES, &[
                ("config.json", 1332, "35cd83669f75bc2867f3b3a4461850392d5e308cd6ea951c3700539883c28df1"),
                ("vocab.json", 1_036_558, "e2aa043ef015641d363d8288e7c241c85e36a5c761fb303598e0710233344387"),
                ("added_tokens.json", 34_648, "3c51f66c4c21f9e126970078f11ae77a78c74aee8df606ee9daba86e467108e0"),
            ]);
            list.extend(from(WHISPER_FILES, if device == "cpu" {
                &[
                    ("onnx/decoder_model_merged_int8.onnx", 439_936_716, "61481bd3be3a445d5a4b9070e8f8b2c6cc4fbbbbdc9f0e7ed048a132b8b84e0d"),
                    ("onnx/encoder_model_int8.onnx", 644_822_094, "e44c0d5cfcc6ad283011602a738fa28dfa1ad7f7540c9503205479072a9cc1ef"),
                ]
            } else {
                &[
                    ("onnx/decoder_model_merged_fp16.onnx", 344_227_339, "fdf10afca73a0c7bf87286cfb96cf7028a9edbc9bb02512509a526f95b126c9d"),
                    ("onnx/encoder_model_fp16.onnx", 1_274_342_603, "fdadc70836e6b028fd5e580417c312208dad073d2d01e509e2d127c1373399d8"),
                ]
            }));
            list
        }
        _ => {
            let mut list = from(PARAKEET_FILES, &[
                ("config.json", 221, "eaab520009b972fb278a2ecdadb80661031aac7d14cda8b23b6a89eefe1ddd1c"),
                ("vocab.txt", 93_939, "d58544679ea4bc6ac563d1f545eb7d474bd6cfa467f0a6e2c1dc1c7d37e3c35d"),
                ("nemo128.onnx", 138_778, "52a876971ab68a567d3654ae5790234601146ca2808381204e00fdc5b99a3c07"),
            ]);
            list.extend(from(PARAKEET_FILES, if device == "cpu" {
                &[
                    ("decoder_joint-model.int8.onnx", 23_543_873, "4a4a463225c6fb65618ce2d26b4a38e825a372a170b7dcbc1cd23a3e6d6dc5b0"),
                    ("encoder-model.int8.onnx", 636_386_400, "9aae7296cc0207f48dab8f983a8a359ec21cf7bdc224d0e70af1a817681cc441"),
                ]
            } else {
                &[
                    ("decoder_joint-model.fp16.onnx", 72_520_894, "71908bef686a06e9be1c75479cc9137bd577709ad1384bd197e432c1dc1da583"),
                    ("encoder-model.fp16.onnx", 1_393_389_769, "ad144c3745d9f87b6832e8e6cff0dc39f38d6f46e75989cc4c1229e8df235bd9"),
                ]
            }));
            list
        }
    }
}

pub fn models(engine: &str) -> Vec<OfferedModel> {
    let (id, service) = match engine {
        "kokoro" => ("kokoro-82m", "tts"),
        "piper" => ("piper", "tts"),
        "supertonic" => ("supertonic-3", "tts"),
        "moss" => ("moss-tts-nano", "tts"),
        "kitten" => ("kitten-tts-2-mini", "tts"),
        "whisper" => ("whisper-large-v3-turbo", "stt"),
        "cohere-nano" => ("cohere-transcribe-2.0-nano", "stt"),
        _ => ("parakeet-tdt-0.6b-v3", "stt"),
    };
    vec![OfferedModel { id: id.into(), services: vec![service.into()], recommended: true, ..Default::default() }]
}

/// "af_heart" is an American woman named Heart.
fn kokoro_voice(id: &str) -> Value {
    let language = match &id[..1] {
        "a" => "en-US",
        "b" => "en-GB",
        "e" => "es-ES",
        "f" => "fr-FR",
        "h" => "hi-IN",
        "i" => "it-IT",
        "j" => "ja-JP",
        "z" => "zh-CN",
        _ => "pt-BR",
    };
    let name = &id[3..];
    json!({"id": id, "name": format!("{}{}", name[..1].to_uppercase(), &name[1..]), "language": language, "gender": if &id[1..2] == "f" { "female" } else { "male" }})
}

/// "bg_BG-dimitar-medium"
fn piper_voice(voice: &PiperVoice) -> Value {
    let mut parts = voice.id.splitn(2, '-');
    let language = parts.next().unwrap_or_default().replace('_', "-");
    let (name, quality) = parts.next().unwrap_or_default().rsplit_once('-').unwrap_or_default();
    let note = if voice.note.is_empty() { String::new() } else { format!(", {}", voice.note) };
    let mut made = json!({"id": voice.id, "name": format!("{} ({quality}{note})", name.replace('_', " ")), "language": language});
    if !voice.note.is_empty() {
        made["note"] = json!(voice.note);
    }
    made
}

/// Bytes to download before it runs on the processor, without the libraries.
pub fn size(engine: &str) -> u64 {
    files(engine, "cpu", PIPER_FIRST).iter().map(|(_, p)| p.size).sum()
}

pub fn voices(engine: &str) -> Vec<Value> {
    match engine {
        "kokoro" => KOKORO_VOICES.split_whitespace().map(kokoro_voice).collect(),
        "piper" => piper_voices().iter().map(piper_voice).collect(),
        "supertonic" => {
            let languages: Vec<&str> = SUPERTONIC_LANGUAGES.split(' ').collect();
            let voice = |(kind, gender): (&str, &str), n: u8| json!({"id": format!("{kind}{n}"), "name": format!("{kind}{n}"), "languages": languages, "gender": gender});
            [("F", "female"), ("M", "male")].into_iter().flat_map(|kind| (1..=5).map(move |n| (kind, n))).map(|(kind, n)| voice(kind, n)).collect()
        }
        "kitten" => KITTEN_VOICES.lines().map(|line| {
            let part: Vec<&str> = line.split('|').collect();
            let languages: Vec<&str> = part[2].split(' ').collect();
            let name = if part[3].is_empty() { part[0].to_string() } else { format!("{} ({})", part[0], part[3]) };
            json!({"id": part[0].to_lowercase(), "name": name, "language": languages[0], "languages": languages, "gender": part[1]})
        }).collect(),
        "moss" => MOSS_VOICES.iter().map(|(id, language, gender)| json!({"id": id, "name": id, "language": language, "languages": moss_languages(), "gender": gender})).collect(),
        _ => vec![],
    }
}

fn moss_languages() -> Vec<&'static str> {
    MOSS_LANGUAGES.split(' ').collect()
}

/// A voice made from a recording. The recording itself is not kept.
#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct Own {
    pub id: String,
    pub name: String,
    /// The program that made it, and only that one sees it; "" = the user, and everybody may use it.
    #[serde(default)]
    pub app: String,
    #[serde(default)]
    codes: Vec<Vec<u32>>,
}

/// What it speaks or hears; None = nearly everything.
pub fn languages(engine: &str) -> Option<Vec<String>> {
    match engine {
        "whisper" => None,
        "parakeet" => Some(PARAKEET_LANGUAGES.split(' ').map(String::from).collect()),
        "cohere-nano" => Some(COHERE_LANGUAGES.split(' ').map(String::from).collect()),
        _ => Some(crate::media::spoken_in(&voices(engine))),
    }
}

fn wrong(message: impl Into<String>) -> UpstreamError {
    UpstreamError::new(400, message, "invalid_voice", "invalid_request_error")
}

fn failed(message: String) -> UpstreamError {
    UpstreamError::new(502, message, "local_speech_failed", "api_error").failover(Failover::Safe)
}

/// How far a download is; an empty note = nothing goes on.
#[derive(Debug, Clone, Default, Serialize)]
pub struct Progress {
    note: String,
    done: u64,
    size: u64,
}

#[derive(Serialize)]
pub struct View {
    runs_on: String,
    /// What people speak there, "" = found out from the recording. None: it takes no such advice.
    language: Option<String>,
    devices: Vec<Device>,
    progress: Progress,
}

struct One {
    id: &'static str,
    helper: Arc<Helper>,
    progress: Mutex<Progress>,
    /// One download of its files at a time.
    getting: tokio::sync::Mutex<()>,
    /// Where it was started last: "cpu", "cuda" or "gpu".
    on: Mutex<String>,
}

pub struct Speech {
    dir: PathBuf,
    store: Arc<Store>,
    client: reqwest::Client,
    engines: [One; ENGINES.len()],
    /// The card is needed for a picture or a video now.
    making: AtomicBool,
    nvidia: tokio::sync::OnceCell<bool>,
}

impl Speech {
    pub fn new(tools: Arc<Tools>, store: Arc<Store>, dir: PathBuf) -> Speech {
        let one = |id: &'static str, title| One { id, helper: Arc::new(Helper::new(tools.clone(), id, title)), progress: Default::default(), getting: Default::default(), on: Default::default() };
        Speech { dir, store, client: engine::client(), making: Default::default(), nvidia: Default::default(), engines: [one("kokoro", "Kokoro"), one("piper", "Piper"), one("supertonic", "Supertonic"), one("moss", "MOSS"), one("kitten", "Kitten"), one("parakeet", "Parakeet"), one("whisper", "Whisper"), one("cohere-nano", "Cohere Nano")] }
    }

    fn one(&self, engine: &str) -> &One {
        self.engines.iter().find(|e| e.id == engine).expect("one of ENGINES")
    }

    /// As the user chose it, also "auto".
    fn runs_on(&self, engine: &str) -> String {
        match self.store.config().runs_on.get(engine).map(String::as_str) {
            Some("cuda") if through_vulkan(engine) => "gpu".into(),
            Some(chosen) => chosen.into(),
            None => if CARDS && through_vulkan(engine) { "gpu" } else { "cpu" }.into(),
        }
    }

    async fn nvidia(&self) -> bool {
        *self.nvidia.get_or_init(|| async { tokio::task::spawn_blocking(|| crate::machine::look().cards.iter().any(|c| c.nvidia)).await.unwrap_or_default() }).await
    }

    async fn card(&self, engine: &str) -> &'static str {
        if !through_vulkan(engine) && self.nvidia().await { "cuda" } else { "gpu" }
    }

    /// Where it runs for the next question.
    async fn place(&self, engine: &str) -> String {
        let chosen = self.runs_on(engine);
        if chosen != AUTO {
            return chosen;
        }
        if self.making.load(Ordering::Relaxed) {
            return "cpu".into();
        }
        let one = self.one(engine);
        let on = one.on.lock().unwrap().clone();
        if one.helper.is_up() && !on.is_empty() {
            return on;
        }
        if room_for(takes(engine)).await { self.card(engine).await.into() } else { "cpu".into() }
    }

    pub async fn view(&self, engine: &str) -> View {
        let language = matches!(engine, "whisper" | "cohere-nano").then(|| self.store.config().hearing_language.clone());
        View { runs_on: self.runs_on(engine), language, devices: devices(engine, self.nvidia().await), progress: self.one(engine).progress.lock().unwrap().clone() }
    }

    async fn get(&self, one: &One, device: &str, voice: &str) -> Result<PathBuf, String> {
        let folder = self.dir.join(one.id);
        let _one_at_a_time = one.getting.lock().await;
        let missing: Vec<_> = files(one.id, device, voice).into_iter().filter(|(name, _)| !folder.join(name).is_file()).collect();
        if missing.is_empty() {
            return unpacked(folder, files(one.id, device, voice)).await;
        }
        let size = missing.iter().map(|(_, p)| p.size).sum();
        let cancel = Arc::new(AtomicBool::new(false));
        let name = if one.id == "piper" { format!("Piper, voice {voice}") } else { one.helper.title().to_string() };
        let kind = if HEARING.contains(&one.id) { "hearing" } else { "voice" };
        let get = one.helper.history().begin(What { name, key: format!("speech/{}", one.id), kind, from: &missing[0].1.url, folder: Some(&folder), size, cancel: Some(cancel.clone()) });
        let result = self.fetch(one, &folder, &missing, size, &cancel, &get).await;
        get.end(&result);
        result?;
        unpacked(folder, files(one.id, device, voice)).await
    }

    fn own_folder(&self) -> PathBuf {
        self.dir.join("moss").join("own")
    }

    /// The voices the user or a program has made. `app`: None = all of them.
    pub fn own(&self, app: Option<&str>) -> Vec<Own> {
        let files = std::fs::read_dir(self.own_folder()).into_iter().flatten().flatten();
        let mut list: Vec<Own> = files.filter_map(|f| serde_json::from_slice(&std::fs::read(f.path()).ok()?).ok()).filter(|o: &Own| app.is_none_or(|app| o.app.is_empty() || o.app == app)).collect();
        list.sort_by_key(|o| (o.name.to_lowercase(), o.id.clone()));
        list
    }

    /// Every voice of an engine this program can use.
    pub fn voices(&self, engine: &str, app: Option<&str>) -> Vec<Value> {
        let mine = if engine == "moss" { self.own(app) } else { vec![] };
        voices(engine).into_iter().chain(mine.into_iter().map(|o| json!({"id": o.id, "name": o.name, "languages": moss_languages(), "own": true}))).collect()
    }

    /// Makes a voice from a recording of some seconds.
    pub async fn learn(&self, name: &str, app: &str, recording: &[u8]) -> Result<Own, UpstreamError> {
        let name: String = name.split_whitespace().collect::<Vec<_>>().join(" ").chars().filter(|c| !c.is_control()).take(60).collect();
        if name.is_empty() {
            return Err(wrong("The voice needs a name."));
        }
        let there = self.own(None);
        if there.len() >= MOST_OWN {
            return Err(wrong(format!("There are {MOST_OWN} voices of your own already. Delete one first.")));
        }
        let answer = self.ask("moss", "", json!({"learn": base64::engine::general_purpose::STANDARD.encode(recording)})).await?;
        let codes = serde_json::from_value(answer["codes"].clone()).map_err(|_| failed("MOSS said something else.".into()))?;
        let own = Own { id: format!("own-{:08x}", rand::random::<u32>()), name, app: app.into(), codes };
        let folder = self.own_folder();
        let kept = std::fs::create_dir_all(&folder).and_then(|_| std::fs::write(folder.join(format!("{}.json", own.id)), json!(own).to_string()));
        kept.map_err(|e| failed(e.to_string()))?;
        Ok(own)
    }

    /// `app`: only one that this program has made.
    pub fn forget(&self, id: &str, app: Option<&str>) -> bool {
        let found = self.own(None).into_iter().find(|o| o.id == id && app.is_none_or(|app| o.app == app));
        found.is_some_and(|o| std::fs::remove_file(self.own_folder().join(format!("{}.json", o.id))).is_ok())
    }

    /// The files of this voice are here.
    pub fn has(&self, engine: &str, voice: &str) -> bool {
        files(engine, files_for(&self.runs_on(engine)), voice).iter().all(|(name, _)| self.dir.join(engine).join(name).is_file())
    }

    /// The voices whose files are here and that speak this language (None = any).
    pub fn here(&self, engine: &str, spoken: Option<&str>) -> Vec<Value> {
        let speaks = |v: &Value| spoken.is_none_or(|s| crate::media::spoken_in(std::slice::from_ref(v)).iter().any(|l| l == s));
        voices(engine).into_iter().filter(|v| speaks(v) && self.has(engine, v["id"].as_str().unwrap_or_default())).collect()
    }

    /// Downloads a voice without speaking.
    pub async fn fetch_voice(&self, engine: &str, voice: &str) -> Result<(), String> {
        let one = self.one(engine);
        let done = self.get(one, files_for(&self.runs_on(engine)), voice).await.map(drop);
        *one.progress.lock().unwrap() = Progress::default();
        done
    }

    async fn fetch(&self, one: &One, folder: &Path, missing: &[(String, Package)], size: u64, cancel: &AtomicBool, get: &Get) -> Result<(), String> {
        let mut before = 0;
        for (name, package) in missing {
            let part = folder.join(format!("{name}.part"));
            std::fs::create_dir_all(part.parent().unwrap_or(folder)).map_err(|e| e.to_string())?;
            let seen = |got: u64| {
                *one.progress.lock().unwrap() = Progress { note: "Downloading the model".into(), done: before + got, size };
                get.seen(before + got);
            };
            engine::download(&self.client, package, &part, cancel, seen).await?;
            std::fs::rename(&part, folder.join(name)).map_err(|e| e.to_string())?;
            before += package.size;
        }
        Ok(())
    }

    async fn ask(&self, engine: &str, voice: &str, what: Value) -> Result<Value, UpstreamError> {
        let device = self.place(engine).await;
        self.ask_on(engine, &device, voice, what).await
    }

    async fn ask_on(&self, engine: &str, device: &str, voice: &str, what: Value) -> Result<Value, UpstreamError> {
        let one = self.one(engine);
        let done = async {
            let args = self.starts(one, device, voice).await?;
            one.helper.ask(&args.iter().map(String::as_str).collect::<Vec<_>>(), &what).await
        };
        let done = done.await;
        *one.progress.lock().unwrap() = Progress::default();
        done.map_err(failed)
    }

    /// Its files are there, and this starts it.
    async fn starts(&self, one: &One, device: &str, voice: &str) -> Result<Vec<String>, String> {
        let folder = self.get(one, device, voice).await?;
        let before = std::mem::replace(&mut *one.on.lock().unwrap(), device.to_string());
        if before != device && one.helper.is_up() {
            one.helper.stop().await;
        }
        let script = self.dir.join(format!("{}-{device}.py", one.id));
        let text = format!("{}{SCRIPT}", header(one.id, device));
        if std::fs::read_to_string(&script).ok().as_ref() != Some(&text) {
            std::fs::write(&script, text).map_err(|e| e.to_string())?;
        }
        *one.progress.lock().unwrap() = Progress { note: "Starting. The first time what it runs on is downloaded too".into(), ..Default::default() };
        let path = |p: &Path| p.to_string_lossy().into_owned();
        Ok(vec!["run".into(), "--script".into(), path(&script), one.id.into(), device.into(), path(&folder), self.store.config().settings.speech_threads.clamp(1, 64).to_string()])
    }

    /// Downloads what is missing and tries it.
    pub async fn check(&self, engine: &str) -> Result<(), UpstreamError> {
        let device = self.place(engine).await;
        self.check_on(engine, &device).await
    }

    async fn check_on(&self, engine: &str, device: &str) -> Result<(), UpstreamError> {
        if HEARING.contains(&engine) {
            return self.ask_on(engine, device, "", json!({"check": true})).await.map(drop);
        }
        self.speech_on(engine, device, "Hello!", "", Some("en"), None, "mp3").await?.all().await.map(drop).map_err(failed)
    }

    /// "bg", or "" to find it out from the recording. Whisper understands better when it knows.
    pub fn set_language(&self, language: &str) -> Result<(), String> {
        if language.len() > 8 || !language.chars().all(|c| c.is_ascii_lowercase()) {
            return Err("This is not the code of a language".into());
        }
        self.store.update(|config| {
            config.hearing_language = language.into();
            Ok(())
        })
    }

    /// Runs it on something else from now on, if it can; else it stays as it was.
    pub async fn run_on(&self, engine: &str, device: &str) -> Result<(), String> {
        if !ENGINES.contains(&engine) || !devices(engine, true).iter().any(|d| d.id == device) {
            return Err("It cannot run on this".into());
        }
        let set = |device: &str| {
            self.store.update(|config| {
                config.runs_on.insert(engine.into(), device.into());
                Ok(())
            })
        };
        let before = self.runs_on(engine);
        set(device)?;
        self.one(engine).helper.stop().await;
        let tried = async {
            // Both, so that nothing is downloaded in the middle of a talk. The card last: it stays there.
            if device == AUTO {
                self.check_on(engine, "cpu").await?;
                return self.check_on(engine, self.card(engine).await).await;
            }
            self.check_on(engine, device).await
        };
        if let Err(problem) = tried.await {
            set(&before)?;
            self.one(engine).helper.stop().await;
            return Err(problem.message);
        }
        Ok(())
    }

    pub async fn speech(&self, engine: &str, text: &str, voice: &str, language: Option<&str>, speed: Option<f64>, format: &str) -> Result<Sound, UpstreamError> {
        let device = self.place(engine).await;
        self.speech_on(engine, &device, text, voice, language, speed, format).await
    }

    #[allow(clippy::too_many_arguments)]
    async fn speech_on(&self, engine: &str, device: &str, text: &str, voice: &str, language: Option<&str>, speed: Option<f64>, format: &str) -> Result<Sound, UpstreamError> {
        if format == "aac" {
            return Err(UpstreamError::new(400, "These voices come as mp3, wav, opus, flac or pcm.", "invalid_format", "invalid_request_error"));
        }
        let voice = match voice {
            "" if engine == "kokoro" => "af_heart",
            "" if engine == "supertonic" => "F1",
            "" if engine == "moss" => "Ava",
            "" if engine == "kitten" => "eleanor",
            "" => PIPER_FIRST,
            named => named,
        };
        let Some(known) = self.voices(engine, None).into_iter().find(|v| v["id"] == voice) else {
            return Err(wrong(format!("There is no voice \"{voice}\" here. GET /v1/audio/voices lists them.")));
        };
        let speed = speed.unwrap_or(1.0).clamp(0.5, 2.0);
        // Only for a voice that speaks more than one.
        let language = language.map(crate::language::short).filter(|l| known["languages"].as_array().is_some_and(|all| all.iter().any(|k| k == l))).unwrap_or_default();
        let one = self.one(engine);
        let begun = async {
            let args = self.starts(one, device, voice).await?;
            Sound::begin(one.helper.parts(args, json!({"text": text, "voice": voice, "speed": speed, "format": format, "language": language}))).await
        };
        let begun = begun.await;
        *one.progress.lock().unwrap() = Progress::default();
        begun.map_err(failed)
    }

    /// `language`: what the program says; else what is set here.
    pub async fn hear(&self, engine: &str, recording: &[u8], language: Option<&str>) -> Result<String, UpstreamError> {
        let set = self.store.config();
        let language = language.unwrap_or(&set.hearing_language);
        let answer = self.ask(engine, "", json!({"recording": base64::engine::general_purpose::STANDARD.encode(recording), "language": language})).await?;
        Ok(answer["text"].as_str().unwrap_or_default().to_string())
    }

    pub fn rest_when_idle(&self, minutes: u64) {
        for e in &self.engines {
            e.helper.rest_after(Duration::from_secs(minutes * 60));
        }
    }

    fn on_card(&self, one: &One) -> bool {
        one.helper.is_up() && *one.on.lock().unwrap() != "cpu"
    }

    /// Those nobody has asked for so long give the graphics card back. One that is speaking or listening stays.
    pub fn leave_card(&self, idle: Duration) -> Vec<&'static str> {
        self.engines.iter().filter(|e| self.on_card(e) && e.helper.rest_after(idle)).map(|e| e.id).collect()
    }

    /// While the card makes something, those on "auto" run on the processor. After it they leave that.
    pub fn making(&self, now: bool) {
        self.making.store(now, Ordering::Relaxed);
        if !now {
            for e in self.engines.iter().filter(|e| self.runs_on(e.id) == AUTO && *e.on.lock().unwrap() == "cpu") {
                e.helper.rest_after(Duration::ZERO);
            }
        }
    }

    /// Ready again after it has left the card for a moment, when there is room for it.
    pub async fn wake(&self, engine: &str) -> bool {
        if self.one(engine).helper.is_up() || self.making.load(Ordering::Relaxed) || self.runs_on(engine) == "cpu" || !room_for(takes(engine)).await {
            return false;
        }
        self.check(engine).await.is_ok()
    }

    /// The engines that are in memory, with where they run ("cpu", "cuda", …) and their processes.
    pub fn up(&self) -> Vec<(&'static str, &'static str, String, Vec<u32>)> {
        self.engines.iter().filter(|e| e.helper.is_up()).map(|e| (e.id, e.helper.title(), e.on.lock().unwrap().clone(), e.helper.pids())).collect()
    }

    /// After what it is saying now.
    pub async fn unload(&self, engine: &str) {
        if let Some(one) = self.engines.iter().find(|e| e.id == engine) {
            one.helper.stop().await;
        }
    }

    pub fn end(&self) {
        self.engines.iter().for_each(|e| e.helper.end());
    }
}

/// The files of "auto" are looked for as those of the processor: the voices are the same.
fn files_for(chosen: &str) -> &str {
    if chosen == AUTO { "cpu" } else { chosen }
}

/// True also when the card does not tell.
async fn room_for(size: u64) -> bool {
    crate::room::free().await.is_none_or(|free| free >= size + 300 * crate::machine::MB)
}

/// The archives among the files lie unpacked beside them.
async fn unpacked(folder: PathBuf, files: Vec<(String, Package)>) -> Result<PathBuf, String> {
    let work = move || {
        for (name, _) in files.iter().filter(|(name, _)| name.ends_with(".zip")) {
            let (into, part) = (folder.join(name.trim_end_matches(".zip")), folder.join(format!("{name}.out")));
            if into.is_dir() {
                continue;
            }
            let _ = std::fs::remove_dir_all(&part);
            std::fs::create_dir_all(&part).map_err(|e| e.to_string())?;
            engine::unpack(&folder.join(name), &part)?;
            std::fs::rename(&part, &into).map_err(|e| e.to_string())?;
        }
        Ok(folder)
    };
    tokio::task::spawn_blocking(work).await.map_err(|e| e.to_string())?
}

/// What is chosen for each engine, as the setup keeps it.
pub type RunsOn = BTreeMap<String, String>;

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn every_file_is_one_exact_file() {
        for (engine, device, voice, count) in [("kokoro", "cpu", "", 2), ("piper", "cpu", "bg_BG-dimitar-medium", 2), ("piper", "cpu", "no", 0), ("supertonic", "cpu", "", 16), ("moss", "cpu", "", 13), ("kitten", "cpu", "", 19), ("parakeet", "cpu", "", 5), ("parakeet", "gpu", "", 5), ("whisper", "cpu", "", if whisper_cpp("whisper") { 2 } else { 5 }), ("whisper", "gpu", "", if whisper_cpp("whisper") { 2 } else { 5 }), ("cohere-nano", "gpu", "", 1)] {
            let files = files(engine, device, voice);
            assert_eq!(files.len(), count, "{engine}");
            assert!(files.iter().all(|(_, p)| p.url.starts_with("https://") && p.size > 0 && p.sha256.len() == 64));
        }
        assert!(piper_voices().len() > 150 && piper_voices().iter().all(|v| v.sha256.len() == 64 && !v.id.contains(['/', '\\', '.'])));
        assert_eq!(piper_voices().iter().find(|v| v.id == PIPER_FIRST).unwrap().note, "");
    }

    #[test]
    fn only_one_runtime_is_installed() {
        assert!(!header("piper", "cpu").contains("override"));
        assert!(header("kitten", "cpu").contains("\"torch; sys_platform == 'never'\"") && !header("kitten", "cpu").contains("\"onnxruntime; "));
        for device in ["cuda", "gpu"] {
            let text = header("piper", device);
            assert!(text.contains("override-dependencies") && text.lines().all(|l| l.starts_with('#')));
        }
        assert!(!header("cohere-nano", "gpu").contains("onnxruntime") && header("cohere-nano", "gpu").contains("transcribe-cpp"));
        assert!(!devices("kokoro", false).iter().any(|d| d.id == "cuda"));
        assert_eq!(devices("kokoro", true)[0].id, "cpu");
        if CARDS {
            assert_eq!(devices("cohere-nano", true).iter().map(|d| d.id).collect::<Vec<_>>(), ["gpu", "auto", "cpu"]);
        }
    }

    fn some(home: &Path) -> (Speech, Arc<Store>) {
        let store = Arc::new(Store::new(Arc::new(crate::vault::MemoryVault::default()), home.join("config.json"), vec![]));
        (Speech::new(Arc::new(Tools::new(home.join("tools"), store.clone(), Default::default())), store.clone(), home.join("speech")), store)
    }

    #[tokio::test]
    async fn only_who_chose_automatic_goes_to_the_processor_while_the_card_is_needed() {
        let home = std::env::temp_dir().join(format!("omni-places-{}", rand::random::<u64>()));
        let (speech, store) = some(&home);
        store.update(|c| { c.runs_on = [("whisper", "cuda"), ("cohere-nano", "auto"), ("kokoro", "cuda")].map(|(e, d)| (e.to_string(), d.to_string())).into(); Ok(()) }).unwrap();
        speech.making(true);
        assert_eq!((speech.place("cohere-nano").await.as_str(), speech.place("kokoro").await.as_str(), speech.place("piper").await.as_str()), ("cpu", "cuda", "cpu"));
        // What was chosen before whisper.cpp still means the card.
        assert_eq!(speech.place("whisper").await, if whisper_cpp("whisper") { "gpu" } else { "cuda" });
        speech.making(false);
        assert!(speech.leave_card(Duration::ZERO).is_empty(), "nothing was started");
        let _ = std::fs::remove_dir_all(home);
    }

    #[test]
    fn voices_say_their_language() {
        assert_eq!(kokoro_voice("bm_george"), json!({"id": "bm_george", "name": "George", "language": "en-GB", "gender": "male"}));
        assert_eq!(voices("piper").iter().find(|v| v["id"] == "bg_BG-dimitar-medium").unwrap(), &json!({"id": "bg_BG-dimitar-medium", "name": "dimitar (medium)", "language": "bg-BG"}));
        assert_eq!(voices("kokoro").len(), 54);
    }

    #[test]
    fn a_program_sees_the_voices_of_the_user_and_its_own() {
        let home = std::env::temp_dir().join(format!("omni-voices-{}", rand::random::<u64>()));
        let store = Arc::new(Store::new(Arc::new(crate::vault::MemoryVault::default()), home.join("config.json"), vec![]));
        let speech = Speech::new(Arc::new(Tools::new(home.join("tools"), store.clone(), Default::default())), store, home.join("speech"));
        std::fs::create_dir_all(speech.own_folder()).unwrap();
        for (id, app) in [("own-1", ""), ("own-2", "game"), ("own-3", "other")] {
            std::fs::write(speech.own_folder().join(format!("{id}.json")), json!({"id": id, "name": id, "app": app, "codes": [[1]]}).to_string()).unwrap();
        }
        let seen = |app| speech.voices("moss", app).iter().filter(|v| v["own"] == true).map(|v| v["id"].as_str().unwrap().to_string()).collect::<Vec<_>>();
        assert_eq!((seen(Some("game")), seen(None).len()), (vec!["own-1".to_string(), "own-2".into()], 3));
        assert_eq!(speech.voices("kokoro", None).len(), 54);
        assert!(!speech.forget("own-1", Some("game")) && !speech.forget("own-3", Some("game")) && !speech.forget("../own-1", None));
        assert!(speech.forget("own-2", Some("game")) && speech.forget("own-1", None));
        assert_eq!(crate::remembered::first(&voices("moss"), "zh").as_deref(), Some("Junhao"), "its own language first");
        std::fs::remove_dir_all(home).unwrap();
    }

    /// By hand: SPEECH_ON=cpu cargo test real_supertonic -- --ignored --nocapture
    #[tokio::test]
    #[ignore = "downloads Python, the libraries and the models, about 1 GB"]
    async fn real_supertonic_speaks_many_languages() {
        let home = Path::new(env!("CARGO_MANIFEST_DIR")).join("../.local/speech/home");
        let store = Arc::new(Store::new(Arc::new(crate::vault::MemoryVault::default()), home.join("config.json"), vec![]));
        let speech = Speech::new(Arc::new(Tools::new(home.join("tools"), store.clone(), Default::default())), store, home.join("speech"));
        let device = std::env::var("SPEECH_ON").unwrap_or_else(|_| "cpu".into());
        let began = std::time::Instant::now();
        speech.run_on("supertonic", &device).await.unwrap();
        println!("ready after {:.1?}", began.elapsed());
        for (voice, language, format, text) in [
            ("F1", "bg", "mp3", "Днес времето е хубаво, затова отиваме на разходка в парка. Кучето идва с нас. После ще пием кафе край реката и ще четем книга. 😀𝕏"),
            ("F1", "bg", "wav", "Срещата е на 30.12.2026 г. в 14:35 часа, в зала 7, и билетът струва 25,50 лева."),
            ("F1", "bg", "mp3", "Отвори Google Chrome, после натисни Settings и избери Dark mode, за да не ти светят очите."),
            ("F1", "bg", "mp3", "Добре. That sounds great! Хайде тогава, let's go."),
            ("M2", "en", "wav", "The weather is nice today, so we go for a walk."),
            ("F3", "de", "opus", "Das Wetter ist heute schön."),
            ("F1", "zz", "pcm", "Днес времето е хубаво."),
        ] {
            let began = std::time::Instant::now();
            let sound = speech.speech("supertonic", text, voice, Some(language), None, format).await.unwrap_or_else(|e| panic!("{}", e.message));
            let first = began.elapsed();
            let audio = sound.all().await.unwrap();
            println!("{voice} {language} {format}: the first after {first:.2?}, all {} bytes after {:.2?}", audio.len(), began.elapsed());
            if format != "pcm" {
                println!("  {}", speech.hear("parakeet", &audio, None).await.unwrap_or_else(|e| panic!("{}", e.message)));
            }
        }
    }

    /// By hand: SPEECH_ON=cpu cargo test real_speech -- --ignored --nocapture
    #[tokio::test]
    #[ignore = "downloads Python, the libraries and the models, up to 3 GB"]
    async fn real_speech_is_made_and_understood() {
        let home = Path::new(env!("CARGO_MANIFEST_DIR")).join("../.local/speech/home");
        let store = Arc::new(Store::new(Arc::new(crate::vault::MemoryVault::default()), home.join("config.json"), vec![]));
        let speech = Speech::new(Arc::new(Tools::new(home.join("tools"), store.clone(), Default::default())), store, home.join("speech"));
        let device = std::env::var("SPEECH_ON").unwrap_or_else(|_| "cpu".into());
        let mut failures = 0;
        for engine in ENGINES {
            let began = std::time::Instant::now();
            let tried = speech.run_on(engine, &device).await;
            println!("{engine} on {device}: {tried:?} after {:.1?}", began.elapsed());
            failures += tried.is_err() as u32;
        }
        for (engine, voice, text) in [("kokoro", "", "The weather is nice today."), ("piper", "bg_BG-dimitar-medium", "Днес времето е хубаво.")] {
            for format in ["mp3", "wav", "opus", "flac", "pcm"] {
                let began = std::time::Instant::now();
                let audio = speech.speech(engine, text, voice, Some("bg"), Some(1.1), format).await.unwrap_or_else(|e| panic!("{}", e.message));
                let first = began.elapsed();
                let audio = audio.all().await.unwrap();
                println!("{engine} {format}: {} bytes, the first after {first:.2?}, all after {:.2?}", audio.len(), began.elapsed());
                assert!(audio.len() > 1000);
                // Raw sound does not say what it is.
                for ears in ["parakeet", "whisper"].iter().filter(|_| format != "pcm") {
                    let began = std::time::Instant::now();
                    let heard = speech.hear(ears, &audio, Some(if engine == "piper" { "bg" } else { "en" })).await.unwrap_or_else(|e| panic!("{}", e.message));
                    println!("  {ears} in {:.2?}: {heard}", began.elapsed());
                    // One short Bulgarian sentence of this voice is misheard now and then: read it.
                    failures += (engine == "kokoro" && heard.to_lowercase().trim_end_matches('.') != text.to_lowercase().trim_end_matches('.')) as u32;
                }
            }
        }
        let long = "The weather is nice today, so we go for a walk. The dog comes with us. Later we drink coffee by the river. In the evening we read a good book.";
        for engine in ["kokoro", "piper"] {
            for format in ["mp3", "pcm"] {
                let began = std::time::Instant::now();
                let sound = speech.speech(engine, long, "", None, None, format).await.unwrap_or_else(|e| panic!("{}", e.message));
                let first = began.elapsed();
                let audio = sound.all().await.unwrap();
                println!("{engine} long {format}: the first after {first:.2?}, all {} bytes after {:.2?}", audio.len(), began.elapsed());
                assert!(first < began.elapsed() / 2, "it begins long before the end");
                if format == "mp3" {
                    let heard = speech.hear("parakeet", &audio, None).await.unwrap_or_else(|e| panic!("{}", e.message));
                    println!("  {heard}");
                    failures += (!heard.contains("walk") || !heard.contains("river") || !heard.contains("book")) as u32;
                }
            }
            // Interrupted: the voice stops soon and stays in memory.
            drop(speech.speech(engine, &long.repeat(20), "", None, None, "mp3").await.unwrap_or_else(|e| panic!("{}", e.message)));
            let began = std::time::Instant::now();
            speech.speech(engine, "Yes?", "", None, None, "mp3").await.unwrap_or_else(|e| panic!("{}", e.message)).all().await.unwrap();
            println!("{engine} speaks again {:.2?} after it was interrupted", began.elapsed());
            assert!(speech.one(engine).helper.is_up() && began.elapsed().as_secs() < 8);
        }
        println!("{}", speech.speech("kokoro", "x", "alloy", None, None, "mp3").await.err().unwrap().message);
        println!("{}", speech.hear("parakeet", b"not a recording", None).await.unwrap_err().message);
        assert_eq!(failures, 0);
    }
}
