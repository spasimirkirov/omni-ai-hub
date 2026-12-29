//! TikTok's voices through a public service that is not TikTok's own (the open TikTok-TTS project):
//! POST <address>/api/generation {"text", "voice"} answers {"success", "data": base64 mp3}.
//! One request holds 300 bytes of text, so a longer text goes in pieces.

use std::time::Duration;

use base64::Engine;
use bytes::Bytes;
use futures_util::{StreamExt, TryStreamExt};
use serde_json::{json, Value};

use crate::config::Provider;
use crate::upstream::{connection_error, map_status, read_limited, send_retry, upstream_url, OfferedModel, UpstreamError, MAX_ERROR_BODY};

const TIMEOUT: Duration = Duration::from_secs(60);
const MAX_PIECE: usize = 300;
const MAX_PIECE_AUDIO: usize = 8 * 1024 * 1024;
/// The service is somebody's gift: a few requests at a time.
const AT_ONCE: usize = 3;

/// (id, name, language, gender)
const VOICES: &[(&str, &str, &str, &str)] = &[
    ("en_female_betty", "Female Betty", "en", "female"),
    ("en_female_emotional", "Female Emotional", "en", "female"),
    ("en_female_grandma", "Female Grandma", "en", "female"),
    ("en_female_ht_f08_halloween", "Female Ht Halloween", "en", "female"),
    ("en_female_ht_f08_newyear", "Female Ht Neyear", "en", "female"),
    ("en_female_makeup", "Female Makeup", "en", "female"),
    ("en_female_pansino", "Female Pansino", "en", "female"),
    ("en_female_richgirl", "Female Richgirl", "en", "female"),
    ("en_female_samc", "Female Samc", "en", "female"),
    ("en_female_shenna", "Female Shenna", "en", "female"),
    ("en_male_ghosthost", "Ghost Host (Disney)", "en", "male"),
    ("en_female_madam_leota", "Madame Leota (Disney)", "en", "female"),
    ("en_male_ashmagic", "Male Ashmagic", "en", "male"),
    ("en_male_cody", "Male Cody", "en", "male"),
    ("en_male_cupid", "Male Cupid", "en", "male"),
    ("en_male_deadpool", "Male Deadpool", "en", "male"),
    ("en_male_funny", "Male Funny", "en", "male"),
    ("en_male_grinch", "Male Grinch", "en", "male"),
    ("en_male_jarvis", "Male Jarvis", "en", "male"),
    ("en_male_jomboy", "Male Jomboy", "en", "male"),
    ("en_male_narration", "Male Narration", "en", "male"),
    ("en_male_olantekkers", "Male Olanterkkers", "en", "male"),
    ("en_male_santa_effect", "Male Santa Effect", "en", "male"),
    ("en_male_santa_narration", "Male Santa Narration", "en", "male"),
    ("en_male_sing_deep_jingle", "Male Sing Deep Jingle", "en", "male"),
    ("en_male_trevor", "Male Trevor", "en", "male"),
    ("en_male_ukbutler", "Male Ukbutler", "en", "male"),
    ("en_male_ukneighbor", "Male Ukneighbor", "en", "male"),
    ("en_male_wizard", "Male Wizard", "en", "male"),
    ("en_male_m2_xhxs_m03_christmas", "Male Xmxs Christmas", "en", "male"),
    ("en_male_pirate", "Pirate (Disney)", "en", "male"),
    ("en_female_f08_salut_damour", "Sing Female Alto (Singing)", "en", "female"),
    ("en_female_ht_f08_glorious", "Sing Female Glorious (Singing)", "en", "female"),
    ("en_female_f08_warmy_breeze", "Sing Female Warmy Breeze (Singing)", "en", "female"),
    ("en_female_ht_f08_wonderful_world", "Sing Female Wonderful World (Singing)", "en", "female"),
    ("en_male_m2_xhxs_m03_silly", "Sing Male Chipmunk (Singing)", "en", "male"),
    ("en_male_sing_funny_thanksgiving", "Sing Male Funny Thanksgiving (Singing)", "en", "male"),
    ("en_male_sing_funny_it_goes_up", "Sing Male It Goes Up (Singing)", "en", "male"),
    ("en_male_m03_sunshine_soon", "Sing Male Sunshine Soon (Singing)", "en", "male"),
    ("en_male_m03_lobby", "Sing Male Tenor (Singing)", "en", "male"),
    ("en_au_001", "Au Female 1", "en-AU", "female"),
    ("en_au_002", "Au Male 1", "en-AU", "male"),
    ("en_uk_001", "Uk Male 1", "en-GB", "male"),
    ("en_uk_003", "Uk Male 2", "en-GB", "male"),
    ("en_us_c3po", "C3Po (Disney)", "en-US", "male"),
    ("en_us_chewbacca", "Chewbacca (Disney)", "en-US", "male"),
    ("en_us_ghostface", "Ghostface (Disney)", "en-US", "male"),
    ("en_us_rocket", "Rocket (Disney)", "en-US", "male"),
    ("en_us_stitch", "Stitch (Disney)", "en-US", ""),
    ("en_us_stormtrooper", "Stormtrooper (Disney)", "en-US", "male"),
    ("en_us_001", "Us Female 1", "en-US", "female"),
    ("en_us_002", "Us Female 2", "en-US", "female"),
    ("en_us_006", "Us Male 1", "en-US", "male"),
    ("en_us_007", "Us Male 2", "en-US", "male"),
    ("en_us_009", "Us Male 3", "en-US", "male"),
    ("en_us_010", "Us Male 4", "en-US", "male"),
    ("fr_001", "Fr Male 1", "fr-FR", "male"),
    ("fr_002", "Fr Male 2", "fr-FR", "male"),
    ("de_001", "De Female", "de-DE", "female"),
    ("de_002", "De Male", "de-DE", "male"),
    ("id_001", "Id Female", "id-ID", "female"),
    ("jp_001", "Jp Female 1", "ja-JP", "female"),
    ("jp_003", "Jp Female 2", "ja-JP", "female"),
    ("jp_005", "Jp Female 3", "ja-JP", "female"),
    ("jp_female_fujicochan", "Jp Female Fujicochan", "ja-JP", "female"),
    ("jp_female_hasegawariona", "Jp Female Hasegawariona", "ja-JP", "female"),
    ("jp_female_kaorishoji", "Jp Female Kaorishoji", "ja-JP", "female"),
    ("jp_female_machikoriiita", "Jp Female Machikoriiita", "ja-JP", "female"),
    ("jp_female_oomaeaika", "Jp Female Oomaeaiika", "ja-JP", "female"),
    ("jp_female_rei", "Jp Female Rei", "ja-JP", "female"),
    ("jp_female_shirou", "Jp Female Shirou", "ja-JP", "female"),
    ("jp_female_yagishaki", "Jp Female Yagishaki", "ja-JP", "female"),
    ("jp_006", "Jp Male", "ja-JP", "male"),
    ("jp_male_hikakin", "Jp Male Hikakin", "ja-JP", "male"),
    ("jp_male_keiichinakano", "Jp Male Keiichinakano", "ja-JP", "male"),
    ("jp_male_matsudake", "Jp Male Matsudake", "ja-JP", "male"),
    ("jp_male_matsuo", "Jp Male Matsuo", "ja-JP", "male"),
    ("jp_male_osada", "Jp Male Osada", "ja-JP", "male"),
    ("jp_male_shuichiro", "Jp Male Shuichiro", "ja-JP", "male"),
    ("jp_male_tamawakazuki", "Jp Male Tamawakazuki", "ja-JP", "male"),
    ("jp_male_yujinchigusa", "Jp Male Yujinchigusa", "ja-JP", "male"),
    ("kr_003", "Kr Female", "ko-KR", "female"),
    ("kr_002", "Kr Male 1", "ko-KR", "male"),
    ("kr_004", "Kr Male 2", "ko-KR", "male"),
    ("bp_female_ivete", "Bp Female Ivete", "pt-BR", "female"),
    ("bp_female_ludmilla", "Bp Female Ludmilla", "pt-BR", "female"),
    ("br_001", "Br Female 1", "pt-BR", "female"),
    ("br_003", "Br Female 2", "pt-BR", "female"),
    ("br_004", "Br Female 3", "pt-BR", "female"),
    ("br_005", "Br Male", "pt-BR", "male"),
    ("pt_female_laizza", "Pt Female Laizza", "pt-BR", "female"),
    ("pt_female_lhays", "Pt Female Lhays", "pt-BR", "female"),
    ("pt_male_bueno", "Pt Male Bueno", "pt-BR", "male"),
    ("es_mx_002", "Es Mx Male", "es-MX", "male"),
    ("es_002", "Es Male", "es-ES", "male"),
];

/// The service has no list of models: its voices are one.
pub fn models() -> Vec<OfferedModel> {
    vec![OfferedModel { id: "tiktok".into(), services: vec!["tts".into()], recommended: true, ..Default::default() }]
}

pub fn voices() -> Vec<Value> {
    VOICES
        .iter()
        .map(|(id, name, language, gender)| {
            let mut voice = json!({"id": id, "name": name, "language": language});
            if !gender.is_empty() {
                voice["gender"] = json!(gender);
            }
            voice
        })
        .collect()
}

/// Pieces of at most `MAX_PIECE` bytes: they end after a sentence where one ends, else after a
/// comma, else at a space, and only a longer word is cut.
fn pieces(text: &str) -> Vec<String> {
    let text = text.split_whitespace().collect::<Vec<_>>().join(" ");
    let mut rest = text.as_str();
    let mut out = Vec::new();
    while rest.len() > MAX_PIECE {
        let limit = (0..=MAX_PIECE).rev().find(|i| rest.is_char_boundary(*i)).unwrap_or(0);
        let head = &rest[..limit];
        let after = |ends: &[char]| head.rfind(ends).map(|i| i + head[i..].chars().next().map_or(1, char::len_utf8));
        let cut = after(&['.', '!', '?', '。', '！', '？', ';', ':']).or_else(|| after(&[',', '、', '，'])).or_else(|| after(&[' '])).unwrap_or(limit);
        out.push(rest[..cut].trim().to_string());
        rest = &rest[cut..];
    }
    out.push(rest.trim().to_string());
    out.retain(|piece| !piece.is_empty());
    out
}

async fn piece(client: &reqwest::Client, provider: &Provider, text: String, voice: &str) -> Result<Vec<u8>, UpstreamError> {
    let request = client.post(upstream_url(provider, "api/generation")).json(&json!({"text": text, "voice": voice})).timeout(TIMEOUT);
    let response = send_retry(request).await.map_err(|e| connection_error(provider, &e))?;
    let status = response.status().as_u16();
    let raw = read_limited(response, MAX_PIECE_AUDIO).await.map_err(|e| connection_error(provider, &e))?;
    if status != 200 {
        return Err(map_status(provider, status, &raw[..raw.len().min(MAX_ERROR_BODY)], &[]));
    }
    let answer: Value = serde_json::from_slice(&raw).unwrap_or(Value::Null);
    let audio = answer
        .get("data")
        .and_then(Value::as_str)
        .and_then(|data| base64::engine::general_purpose::STANDARD.decode(data).ok())
        .filter(|audio| !audio.is_empty());
    audio.ok_or_else(|| {
        let why: String = answer.get("error").and_then(Value::as_str).unwrap_or("").chars().take(200).collect();
        UpstreamError::bad_answer(format!("{} did not send audio. {why}", provider.name).trim().to_string())
    })
}

/// mp3 of the whole text.
pub async fn speech(client: &reqwest::Client, provider: &Provider, text: &str, voice: &str) -> Result<Bytes, UpstreamError> {
    let parts: Vec<Vec<u8>> = futures_util::stream::iter(pieces(text).into_iter().map(|text| piece(client, provider, text, voice)))
        .buffered(AT_ONCE)
        .try_collect()
        .await?;
    Ok(Bytes::from(parts.concat()))
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn long_texts_are_cut_where_a_reader_would_pause() {
        assert_eq!(pieces("  Hello\n there. "), ["Hello there."]);
        let story = "A short sentence, with a pause. ".repeat(20);
        let cut = pieces(&story);
        assert!(cut.len() > 1 && cut.iter().all(|p| p.len() <= MAX_PIECE && p.ends_with('.')));
        assert_eq!(cut.join(" "), story.trim());
        // No sentence, no space, and letters of several bytes.
        let word = "щ".repeat(400);
        let cut = pieces(&word);
        assert!(cut.iter().all(|p| p.len() <= MAX_PIECE));
        assert_eq!(cut.concat(), word);
        assert!(pieces(" \n ").is_empty());
    }

    /// The real service, by hand: cargo test tiktok -- --ignored --nocapture
    #[tokio::test]
    #[ignore = "asks the real service"]
    async fn the_service_still_speaks() {
        let preset = crate::presets::preset_for("tiktok").unwrap();
        let provider = Provider { name: preset.name.into(), base_url: preset.base_url.into(), preset: preset.id.into(), ..Default::default() };
        let client = crate::upstream::api_client();
        for voice in ["en_us_001", "de_002", "jp_001"] {
            match speech(&client, &provider, "Hello there. This is a test.", voice).await {
                Ok(audio) => println!("{voice}: {} bytes, {:?}", audio.len(), &audio[..3]),
                Err(e) => panic!("{voice}: {}", e.message),
            }
        }
    }

    #[test]
    fn every_voice_is_there_once() {
        let ids: std::collections::HashSet<_> = VOICES.iter().map(|v| v.0).collect();
        assert_eq!(ids.len(), VOICES.len());
    }
}
