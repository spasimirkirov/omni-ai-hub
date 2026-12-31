//! What a program has set for itself, ability by ability: the voice, the language, the size of its pictures.
//! It fills in what a request does not say; what the request says always wins.

use serde_json::{Map, Value};

use crate::config::{AppEntry, Config};
use crate::language;

pub type Settings = Map<String, Value>;

/// For which provider a voice was chosen: another one has other voices.
const VOICE_OF: &str = "voice_of";

enum Kind {
    Number(f64, f64),
    Text(usize),
    Language,
    /// {"bg": "voice"}
    Voices,
    /// ["name", {"id": "name", "strength": 0.8}]
    Loras,
    YesNo,
}
use Kind::*;

fn names(ability: &str) -> &'static [(&'static str, Kind)] {
    match ability {
        "chat" | "vision" => &[("temperature", Number(0.0, 2.0)), ("top_p", Number(0.0, 1.0)), ("max_tokens", Number(1.0, 1e7)), ("reasoning_effort", Text(20)), ("context_length", Number(512.0, 2e6))],
        "images" => &[("size", Text(20)), ("quality", Text(20)), ("style", Text(40)), ("background", Text(20)), ("output_format", Text(10)), ("negative_prompt", Text(2000)), ("steps", Number(1.0, 200.0)), ("cfg", Number(0.0, 30.0)), ("loras", Loras), ("improve", YesNo)],
        "video" => &[("size", Text(20)), ("seconds", Number(1.0, 60.0)), ("fps", Number(4.0, 60.0)), ("quick", YesNo), ("negative_prompt", Text(2000)), ("steps", Number(1.0, 200.0)), ("cfg", Number(0.0, 30.0)), ("loras", Loras), ("improve", YesNo)],
        "tts" => &[("voice", Text(120)), ("voices", Voices), ("language", Language), ("speed", Number(0.25, 4.0)), ("response_format", Text(10)), ("instructions", Text(2000))],
        "stt" => &[("language", Language), ("prompt", Text(1000))],
        "embeddings" => &[("dimensions", Number(1.0, 65536.0))],
        "compact" => &[("keep_tokens", Number(0.0, 1e6)), ("compact_threshold", Number(0.0, 1e7)), ("target_tokens", Number(50.0, 16000.0)), ("language", Language), ("instructions", Text(2000))],
        "rerank" => &[("top_n", Number(1.0, 10000.0))],
        _ => &[],
    }
}

pub fn can_set(ability: &str) -> Vec<&'static str> {
    names(ability).iter().map(|(name, _)| *name).collect()
}

fn fits(kind: &Kind, value: &Value) -> bool {
    let text = |max: usize| value.as_str().is_some_and(|t| !t.trim().is_empty() && t.chars().count() <= max);
    match kind {
        Number(least, most) => value.as_f64().is_some_and(|n| (*least..=*most).contains(&n)),
        Text(max) => text(*max),
        YesNo => value.is_boolean(),
        Loras => value == "auto" || value.as_array().is_some_and(|l| l.len() <= 10 && l.iter().all(|l| l.as_str().or_else(|| l["id"].as_str()).is_some_and(|n| !n.is_empty() && n.len() <= 300))),
        Language => value.as_str().is_some_and(language::is_code),
        Voices => value.as_object().is_some_and(|m| m.len() <= 100 && m.iter().all(|(l, v)| language::is_code(l) && v.as_str().is_some_and(|v| !v.is_empty() && v.len() <= 120))),
    }
}

/// `new` laid over what was there; null takes one away. The reason in words when something does not fit.
pub fn change(ability: &str, old: Option<&Settings>, new: &Settings, provider: &str) -> Result<Settings, String> {
    let mut all = old.cloned().unwrap_or_default();
    for (name, value) in new {
        let Some((_, kind)) = names(ability).iter().find(|(known, _)| known == name) else {
            let can = can_set(ability);
            return Err(if can.is_empty() { format!("Nothing can be set for {ability}.") } else { format!("\"{name}\" cannot be set for {ability}. These can: {}.", can.join(", ")) });
        };
        if value.is_null() {
            all.remove(name);
        } else if fits(kind, value) {
            all.insert(name.clone(), value.clone());
        } else {
            return Err(format!("This is not a good value for \"{name}\"."));
        }
    }
    if new.contains_key("voice") || new.contains_key("voices") {
        // Voices of two providers would be mixed up.
        if all.get(VOICE_OF).is_some_and(|of| of != provider) {
            for name in ["voice", "voices"] {
                if new.get(name).is_none_or(Value::is_null) {
                    all.remove(name);
                }
            }
        }
        all.insert(VOICE_OF.into(), provider.into());
    }
    if !all.contains_key("voice") && !all.contains_key("voices") {
        all.remove(VOICE_OF);
    }
    Ok(all)
}

/// As the program sees them.
pub fn shown(app: Option<&AppEntry>, ability: &str) -> Settings {
    let mut all = app.and_then(|a| a.settings.get(ability)).cloned().unwrap_or_default();
    all.remove(VOICE_OF);
    all
}

/// Adds to a request what it does not say. The voice is not among them: it depends on who speaks.
pub fn fill(app: Option<&AppEntry>, ability: &str, body: &mut Settings) {
    for (name, value) in shown(app, ability) {
        // Two names for the same.
        let other = match name.as_str() {
            "max_tokens" => "max_completion_tokens",
            "seconds" => "duration",
            "voice" | "voices" => continue,
            _ => "",
        };
        if body.get(&name).is_none_or(Value::is_null) && !body.contains_key(other) {
            body.insert(name, value);
        }
    }
}

/// The voices that were chosen for one provider: the program's own come before everybody's.
#[derive(Default)]
pub struct Chosen {
    own: Settings,
    voice: String,
    every: Settings,
}

impl Chosen {
    pub fn of(app: Option<&AppEntry>, config: &Config, provider: &str) -> Chosen {
        let mine = app.and_then(|a| a.settings.get("tts")).filter(|s| s.get(VOICE_OF).is_some_and(|of| of == provider));
        Chosen {
            own: mine.and_then(|s| s.get("voices")?.as_object()).cloned().unwrap_or_default(),
            voice: mine.and_then(|s| s.get("voice")?.as_str()).unwrap_or_default().into(),
            every: config.voices.get(provider).into_iter().flatten().map(|(l, v)| (l.clone(), v.clone().into())).collect(),
        }
    }

    pub fn languages(&self) -> Vec<String> {
        self.own.keys().chain(self.every.keys()).map(|l| language::short(l)).collect()
    }

    /// `known`: the voices of this provider, when it tells them with their languages. "" = the provider's own choice.
    pub fn voice(&self, spoken: Option<&str>, known: Option<&[Value]>) -> String {
        let there = |id: &str| known.is_none_or(|list| list.iter().any(|v| v["id"] == id));
        let named = |list: &Settings| {
            let spoken = spoken?;
            let exact = list.iter().find(|(l, _)| l.eq_ignore_ascii_case(spoken));
            let found = exact.or_else(|| list.iter().find(|(l, _)| language::short(l) == language::short(spoken)));
            found.and_then(|(_, v)| v.as_str()).filter(|v| there(v)).map(String::from)
        };
        let can = |id: &str| match (spoken, known.and_then(|list| list.iter().find(|v| v["id"] == id))) {
            (Some(spoken), Some(voice)) => speaks(voice, spoken),
            _ => true,
        };
        let usual = Some(&self.voice).filter(|v| !v.is_empty() && there(v));
        named(&self.own)
            .or_else(|| usual.filter(|v| can(v)).cloned())
            .or_else(|| named(&self.every))
            .or_else(|| known.and_then(|list| first(list, spoken?)))
            .or_else(|| usual.cloned())
            .unwrap_or_default()
    }
}

/// A voice that tells no language can be asked for any.
pub fn speaks(voice: &Value, spoken: &str) -> bool {
    let same = |l: &Value| l.as_str().is_some_and(|l| language::short(l) == language::short(spoken));
    match (&voice["languages"], &voice["language"]) {
        (Value::Array(list), _) => list.iter().any(same),
        (_, Value::Null) => true,
        (_, one) => same(one),
    }
}

/// The first voice for a language: of the exact place if it was named, one without a condition in its licence, and
/// one whose own language it is before one that also speaks it.
pub fn first(list: &[Value], spoken: &str) -> Option<String> {
    let good = |v: &&Value| v["note"].is_null();
    let mut fit = list.iter().filter(|v| speaks(v, spoken)).collect::<Vec<_>>();
    fit.sort_by_key(|v| (!v["language"].as_str().is_some_and(|l| l.eq_ignore_ascii_case(spoken)), !good(v), !v["language"].as_str().is_some_and(|l| language::short(l) == language::short(spoken))));
    fit.first().and_then(|v| v["id"].as_str()).map(String::from)
}

#[cfg(test)]
mod tests {
    use super::*;
    use serde_json::json;

    fn map(value: Value) -> Settings {
        value.as_object().unwrap().clone()
    }

    fn with(settings: Settings) -> AppEntry {
        let mut app: AppEntry = serde_json::from_value(json!({"id": "nixri", "name": "Nixri"})).unwrap();
        app.settings.insert("tts".into(), settings);
        app
    }

    #[test]
    fn only_what_is_known_and_fits_is_kept() {
        let first = change("tts", None, &map(json!({"voice": "F1", "speed": 1.2})), "supertonic").unwrap();
        let next = change("tts", Some(&first), &map(json!({"speed": null, "language": "bg"})), "supertonic").unwrap();
        assert_eq!(shown(Some(&with(next)), "tts"), map(json!({"voice": "F1", "language": "bg"})));
        for wrong in [json!({"speed": "fast"}), json!({"speed": 99}), json!({"language": "български"}), json!({"voices": {"bg": 1}}), json!({"model": "x"}), json!({"voice": ""})] {
            assert!(change("tts", None, &map(wrong.clone()), "x").is_err(), "{wrong}");
        }
        assert!(change("decision", None, &map(json!({"temperature": 1})), "x").is_err());
    }

    #[test]
    fn a_request_has_the_last_word() {
        let mut app = with(Settings::new());
        app.settings.insert("chat".into(), map(json!({"temperature": 0.3, "max_tokens": 500})));
        let mut body = map(json!({"temperature": 1.0, "max_completion_tokens": 9}));
        fill(Some(&app), "chat", &mut body);
        assert_eq!(body, map(json!({"temperature": 1.0, "max_completion_tokens": 9})));
        let mut body = map(json!({"temperature": null}));
        fill(Some(&app), "chat", &mut body);
        assert_eq!(body, map(json!({"temperature": 0.3, "max_tokens": 500})));
    }

    #[test]
    fn the_voice_follows_the_language() {
        let known = [json!({"id": "en1", "language": "en-US"}), json!({"id": "bg1", "language": "bg-BG", "note": "x"}), json!({"id": "bg2", "language": "bg-BG"}), json!({"id": "all", "languages": ["fi", "bg"]})];
        let config = Config { voices: [("p".to_string(), [("bg".to_string(), "bg1".to_string())].into())].into(), ..Default::default() };
        let mine = |s: Value| with(change("tts", None, &map(s), "p").unwrap());
        let say = |app: &AppEntry, provider: &str, spoken| Chosen::of(Some(app), &config, provider).voice(spoken, Some(&known));
        let one = mine(json!({"voice": "en1"}));
        assert_eq!([say(&one, "p", Some("en")), say(&one, "p", Some("bg")), say(&one, "p", None), say(&one, "p", Some("ja"))], ["en1", "bg1", "en1", "en1"]);
        let many = mine(json!({"voice": "all", "voices": {"bg": "bg2"}}));
        assert_eq!([say(&many, "p", Some("bg-BG")), say(&many, "p", Some("fi")), say(&many, "p", Some("en"))], ["bg2", "all", "en1"]);
        assert_eq!([say(&many, "other", Some("bg")), say(&many, "other", None)], ["bg2", ""], "its voices are not there");
        assert_eq!(Chosen::of(Some(&many), &config, "p").voice(Some("de"), None), "all", "a provider that tells no languages");
        let gone = mine(json!({"voice": "gone"}));
        assert_eq!(say(&gone, "p", None), "");
    }

    #[test]
    fn voices_of_two_providers_are_not_mixed() {
        let old = change("tts", None, &map(json!({"voice": "a", "voices": {"bg": "b"}, "speed": 1.5})), "one").unwrap();
        let new = change("tts", Some(&old), &map(json!({"voice": "c"})), "two").unwrap();
        assert_eq!(shown(Some(&with(new)), "tts"), map(json!({"voice": "c", "speed": 1.5})));
    }
}
