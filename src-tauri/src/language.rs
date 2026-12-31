//! Which language a text is in, for choosing a voice and for telling a program what was spoken.
//! Codes are the short ones of BCP 47: "bg", "en".

use whatlang::{Detector, Lang, Script};

/// (theirs, ours)
const KNOWN: [(Lang, &str); 46] = [
    (Lang::Ara, "ar"), (Lang::Bul, "bg"), (Lang::Ben, "bn"), (Lang::Cat, "ca"), (Lang::Ces, "cs"), (Lang::Dan, "da"), (Lang::Deu, "de"), (Lang::Ell, "el"),
    (Lang::Eng, "en"), (Lang::Spa, "es"), (Lang::Est, "et"), (Lang::Pes, "fa"), (Lang::Fin, "fi"), (Lang::Fra, "fr"), (Lang::Heb, "he"), (Lang::Hin, "hi"),
    (Lang::Hrv, "hr"), (Lang::Hun, "hu"), (Lang::Hye, "hy"), (Lang::Ind, "id"), (Lang::Ita, "it"), (Lang::Jpn, "ja"), (Lang::Kat, "ka"), (Lang::Kor, "ko"),
    (Lang::Lit, "lt"), (Lang::Lav, "lv"), (Lang::Mkd, "mk"), (Lang::Nob, "no"), (Lang::Nld, "nl"), (Lang::Pol, "pl"), (Lang::Por, "pt"), (Lang::Ron, "ro"),
    (Lang::Rus, "ru"), (Lang::Slk, "sk"), (Lang::Slv, "sl"), (Lang::Srp, "sr"), (Lang::Swe, "sv"), (Lang::Tam, "ta"), (Lang::Tel, "te"), (Lang::Tha, "th"),
    (Lang::Tur, "tr"), (Lang::Ukr, "uk"), (Lang::Urd, "ur"), (Lang::Vie, "vi"), (Lang::Cmn, "zh"), (Lang::Bel, "be"),
];

/// "bg-BG" and "BG" are "bg".
pub fn short(code: &str) -> String {
    let code = code.split(['-', '_']).next().unwrap_or("").trim().to_ascii_lowercase();
    if code == "nb" { "no".into() } else { code }
}

/// A code somebody typed: "bg", "pt-BR".
pub fn is_code(text: &str) -> bool {
    let mut parts = text.split('-');
    parts.next().is_some_and(|p| (2..=3).contains(&p.len()) && p.chars().all(|c| c.is_ascii_alphabetic()))
        && text.len() <= 16
        && parts.all(|p| !p.is_empty() && p.chars().all(|c| c.is_ascii_alphanumeric()))
}

fn script_of(code: &str) -> Script {
    match code {
        "ar" | "fa" | "ur" => Script::Arabic,
        "be" | "bg" | "mk" | "ru" | "sr" | "uk" => Script::Cyrillic,
        "bn" => Script::Bengali,
        "el" => Script::Greek,
        "he" => Script::Hebrew,
        "hi" => Script::Devanagari,
        "hy" => Script::Armenian,
        "ja" => Script::Hiragana,
        "ka" => Script::Georgian,
        "ko" => Script::Hangul,
        "ta" => Script::Tamil,
        "te" => Script::Telugu,
        "th" => Script::Thai,
        "zh" => Script::Mandarin,
        _ => Script::Latin,
    }
}

/// Only one of `among` is ever the answer (empty = any). `likely` decides when the text is too short to tell.
pub fn of(text: &str, among: &[String], likely: &[String]) -> Option<String> {
    let may = |code: &str| among.is_empty() || among.iter().any(|a| a == code);
    let script = whatlang::detect_script(text)?;
    // Letters that only one of them writes.
    if script == Script::Cyrillic {
        let has = |letters: &str| text.to_lowercase().chars().any(|c| letters.contains(c));
        let sure = if has("ыэё") { "" } else if has("іїєґ") { "uk" } else if has("ђћ") { "sr" } else if has("ѓќѕ") { "mk" } else if has("ъ") { "bg" } else { "" };
        if !sure.is_empty() && may(sure) {
            return Some(sure.into());
        }
    }
    let look = |fits: &dyn Fn(&str) -> bool| {
        let list: Vec<Lang> = KNOWN.iter().filter(|(_, code)| fits(code)).map(|(lang, _)| *lang).collect();
        let found = Detector::with_allowlist(list).detect(text)?;
        let code = KNOWN.iter().find(|(lang, _)| *lang == found.lang())?.1;
        fits(code).then_some((code, found.confidence()))
    };
    let first = look(&may);
    if let Some((code, _)) = first.filter(|(_, sure)| *sure > 0.9 || !matches!(script, Script::Latin | Script::Cyrillic)) {
        return Some(code.into());
    }
    // A few words: one of the languages that are used here, or English.
    let used = |code: &str| may(code) && script_of(code) == script && (code == "en" || likely.iter().any(|l| l == code));
    let few = text.chars().filter(|c| c.is_alphabetic()).count() < 25;
    let second = if few || first.is_some_and(|(code, _)| used(code)) { look(&used) } else { None };
    second.or(first).map(|(code, _)| code.into())
}

/// The one of these languages that the text is in; None when it is surely in another.
pub fn one_of(text: &str, among: &[String]) -> Option<String> {
    if among.is_empty() {
        return None;
    }
    let sure = whatlang::detect(text).filter(|found| found.confidence() > 0.9).and_then(|found| KNOWN.iter().find(|(lang, _)| *lang == found.lang()));
    if sure.is_some_and(|(_, code)| !among.iter().any(|a| a == code)) {
        return None;
    }
    // Only numbers: any of them reads those.
    let Some(script) = whatlang::detect_script(text) else { return among.first().cloned() };
    of(text, among, among).filter(|code| script_of(code) == script)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_text_is_in_one_of_a_few_or_in_none() {
        let here = codes("bg en");
        for (text, code) in [
            ("Здравей! Как мина денят ти днес?", Some("bg")),
            ("Добре.", Some("bg")),
            ("Hello, how was your day today?", Some("en")),
            ("OK", Some("en")),
            ("Das Wetter ist heute schön, wir können im Park spazieren gehen.", None),
            ("今日はとても良い天気ですね。", None),
        ] {
            assert_eq!(one_of(text, &here).as_deref(), code, "{text}");
        }
        assert_eq!([one_of("Hello", &[]), one_of("12:30", &here)], [None, Some("bg".into())]);
    }

    fn codes(list: &str) -> Vec<String> {
        list.split_whitespace().map(String::from).collect()
    }

    #[test]
    fn sentences_are_told_apart() {
        for (text, code) in [
            ("Здравей! Днес времето е хубаво и можем да излезем на разходка в парка.", "bg"),
            ("Аз съм тук.", "bg"),
            ("Сегодня хорошая погода, и мы можем пойти гулять в парк.", "ru"),
            ("The weather is nice today, so we can go for a walk in the park.", "en"),
            ("Das Wetter ist heute schön, wir können im Park spazieren gehen.", "de"),
            ("Il fait beau aujourd'hui, nous pouvons nous promener dans le parc.", "fr"),
            ("Ο καιρός είναι ωραίος σήμερα.", "el"),
            ("今日は天気がいいですね。", "ja"),
        ] {
            assert_eq!(of(text, &[], &[]).as_deref(), Some(code), "{text}");
        }
    }

    #[test]
    fn short_ones_follow_what_is_likely() {
        assert_eq!(of("OK!", &[], &[]).as_deref(), Some("en"));
        assert_eq!(of("Добре.", &[], &codes("bg en")).as_deref(), Some("bg"));
        assert_eq!(of("Добре.", &codes("en bg de"), &[]).as_deref(), Some("bg"), "the only one with these letters");
        assert_eq!(of("Hallo, wie geht es dir?", &codes("en de"), &codes("de")).as_deref(), Some("de"));
        assert_eq!(of("Hello there!", &[], &codes("de bg")).as_deref(), Some("en"));
        assert_eq!(of("12:30", &[], &codes("bg")), None);
        assert_eq!(of("Здравей, как си?", &codes("en es fr"), &[]), None, "nobody there can say it");
    }

    #[test]
    fn codes_are_short() {
        assert_eq!([short("bg-BG"), short("EN"), short("nb_NO")], ["bg", "en", "no"]);
        assert!(is_code("bg") && is_code("pt-BR") && !is_code("") && !is_code("български") && !is_code("english") && !is_code("en-"));
    }
}
