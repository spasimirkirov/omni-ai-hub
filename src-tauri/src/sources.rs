//! Where the answer of a tool comes from: its links, read from its own words. A model may leave them
//! out or write them wrong, so the window and the programs get them from here.

use std::sync::OnceLock;

use regex::Regex;
use serde::Serialize;

const MOST: usize = 20;

#[derive(Debug, Clone, PartialEq, Eq, Serialize)]
pub struct Source {
    pub title: String,
    pub url: String,
    /// The paper or the site.
    pub from: String,
    /// When it was published, as the tool says it; "" = not known.
    pub published: String,
}

fn site(url: &str) -> String {
    let host = url::Url::parse(url).ok().and_then(|u| u.host_str().map(String::from)).unwrap_or_default();
    host.strip_prefix("www.").unwrap_or(&host).into()
}

pub fn read(text: &str) -> Vec<Source> {
    static NEWS: OnceLock<Regex> = OnceLock::new();
    static PAGE: OnceLock<Regex> = OnceLock::new();
    // news_tool.py: `- title: about (BBC News, published Thu 31 Dec 09:12) https://…`
    let news = NEWS.get_or_init(|| Regex::new(r"(?m)^- (.+) \(([^()]+), (?:published ([^()]+)|no date given)\) (https://\S+)\r?$").unwrap());
    // The web search: `Title: …`, then `URL: …`.
    let page = PAGE.get_or_init(|| Regex::new(r"(?m)^Title: *(.*?)\r?\nURL: *(https://\S+)").unwrap());
    let part = |c: &regex::Captures, n: usize| c.get(n).map_or(String::new(), |m| m.as_str().trim().chars().take(300).collect());
    let mut found: Vec<Source> = Vec::new();
    for c in news.captures_iter(text) {
        found.push(Source { title: part(&c, 1), from: part(&c, 2), published: part(&c, 3), url: c[4].into() });
    }
    for c in page.captures_iter(text) {
        let from = site(&c[2]);
        let title = part(&c, 1);
        found.push(Source { title: if title.is_empty() { from.clone() } else { title }, from, published: String::new(), url: c[2].into() });
    }
    let mut seen = std::collections::HashSet::new();
    found.retain(|s| url::Url::parse(&s.url).is_ok() && seen.insert(s.url.clone()));
    found.truncate(MOST);
    found
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn the_sources_are_those_of_the_tool() {
        let news = "Headlines on Thursday:\n- Rain (heavy) in Rome: It rains. (BBC News, published Thu 31 Dec 09:12) https://a.b/1\n- Undated (The Guardian, no date given) https://a.b/2\n- Rain again (BBC News, no date given) https://a.b/1\n- No link (BBC News, no date given)";
        let found = read(news);
        assert_eq!(found.len(), 2);
        assert_eq!(found[0], Source { title: "Rain (heavy) in Rome: It rains.".into(), url: "https://a.b/1".into(), from: "BBC News".into(), published: "Thu 31 Dec 09:12".into() });
        let pages = read("Title: Rust\nURL: https://www.rust-lang.org/\nText: more\n\nTitle: \nURL: https://x.y/z");
        assert_eq!(pages.iter().map(|s| (s.title.as_str(), s.from.as_str())).collect::<Vec<_>>(), [("Rust", "rust-lang.org"), ("x.y", "x.y")]);
        assert!(read("Read https://a.b/ or - this").is_empty());
    }
}
