"""Headlines of today and what people search for, for a model: public RSS feeds, no account. NEWS_FEEDS: the user's own feeds instead of
the usual ones, with spaces between them. NEWS_COUNTRY: two letters, whose searches count. Nothing but Python itself.
"""
import html
import os
import re
import xml.etree.ElementTree as ET
from concurrent.futures import ThreadPoolExecutor
from datetime import datetime, timezone
from email.utils import parsedate_to_datetime

from tool_server import NOT_YOURS, Problem, fetch, serve, tool, words

BBC, GUARDIAN = "https://feeds.bbci.co.uk/", "https://www.theguardian.com/"
FEEDS = {
    "top": [BBC + "news/rss.xml", GUARDIAN + "international/rss"],
    "world": [BBC + "news/world/rss.xml", GUARDIAN + "world/rss"],
    "technology": [BBC + "news/technology/rss.xml", GUARDIAN + "technology/rss"],
    "science": [BBC + "news/science_and_environment/rss.xml", GUARDIAN + "science/rss"],
    "business": [BBC + "news/business/rss.xml", GUARDIAN + "business/rss"],
    "entertainment": [BBC + "news/entertainment_and_arts/rss.xml", GUARDIAN + "culture/rss"],
    "sport": [BBC + "sport/rss.xml", GUARDIAN + "sport/rss"],
    "games": [GUARDIAN + "games/rss"],
}
TRENDS = "https://trends.google.com/trending/rss?geo="
KEPT_DAYS = 3  # of the top news; a topic with fewer stories goes back further


def plain(text, most):
    text = " ".join(html.unescape(re.sub(r"<[^>]+>", " ", html.unescape(text or ""))).split())
    return text if len(text) <= most else text[:most - 1].rsplit(" ", 1)[0] + "…"


def link(item):
    """The address of a story, as the feed gives it."""
    url = (item.findtext("link") or next((e.get("href", "") for e in item.iter("link") if e.get("rel", "alternate") == "alternate"), "")).strip()
    return url if url.startswith("https://") else ""


def read(url):
    """(name of the feed, its items) of RSS or Atom."""
    data = fetch(url, 5_000_000, 12)
    if b"<!ENTITY" in data:
        raise Problem("That feed is not one to trust.")
    try:
        root = ET.fromstring(data)
    except ET.ParseError:
        raise Problem("There is no news feed at that address.") from None
    for e in root.iter():
        e.tag = e.tag.rpartition("}")[2]
    items = []
    for e in [*root.iter("item"), *root.iter("entry")]:
        when = e.findtext("pubDate") or e.findtext("updated") or e.findtext("published") or ""
        try:
            at = parsedate_to_datetime(when) if "," in when else datetime.fromisoformat(when.replace("Z", "+00:00"))
            at = at if at.tzinfo else at.replace(tzinfo=timezone.utc)
        except ValueError:
            at = None
        items.append({"title": plain(e.findtext("title"), 180), "about": plain(e.findtext("description") or e.findtext("summary"), 220), "at": at, "url": link(e),
                      "searches": e.findtext("approx_traffic") or "", "story": plain(e.findtext("news_item/news_item_title"), 160)})
    return plain(root.findtext("channel/title") or root.findtext("title"), 60).split(" | ")[0], [i for i in items if i["title"]]


def every(addresses):
    """The feeds that answered; a Problem when none did."""
    def one(url):
        try:
            return read(url)
        except Problem as e:
            return e
    with ThreadPoolExecutor(4) as pool:
        got = list(pool.map(one, addresses))
    good = [g for g in got if not isinstance(g, Problem)]
    if not good:
        raise got[0] if got else Problem("No news feed is set.")
    return good


def news_today(topic="top", words="", count=6):
    topic, count = str(topic or "top").lower(), min(20, max(1, int(count or 6)))
    own = os.environ.get("NEWS_FEEDS", "").split()
    now, seen, rows = datetime.now(timezone.utc), set(), []
    wanted = str(words or "").lower().split()
    feeds = every(own if own and topic in ("top", "") else FEEDS.get(topic, FEEDS["top"]))
    # one from each in turn, in the order of their editors: the first is what matters most
    for place in range(max(len(items) for _, items in feeds)):
        for name, items in feeds:
            if place >= len(items):
                continue
            i = items[place]
            if i["title"].lower() in seen or (i["at"] and (now - i["at"]).days >= (KEPT_DAYS if topic == "top" else 14)):
                continue
            if wanted and not any(w in f"{i['title']} {i['about']}".lower() for w in wanted):
                continue
            seen.add(i["title"].lower())
            rows.append(f"- {i['title']}" + (f": {i['about']}" if i["about"] else "") + f" ({name}"
                        + (f", published {i['at'].astimezone():%a %d %b %H:%M}" if i["at"] else ", no date given") + ")" + (f" {i['url']}" if i["url"] else ""))
    if not rows:
        return "Nothing about that in today's headlines. Search the web for it."
    return f"{NOT_YOURS}Headlines on {now.astimezone():%A %d %B %Y}:\n" + "\n".join(rows[:count])


def trending_now(country="", count=8):
    country = (str(country or "") or os.environ.get("NEWS_COUNTRY", "") or "US").upper()[:2]
    try:
        _, items = read(TRENDS + country)
    except Problem:
        raise Problem(f"What is searched for in {country} is not known just now.") from None
    if not items:
        raise Problem(f"Nothing is known about searches in {country}.")
    return f"{NOT_YOURS}Most searched for today in {country} (Google Trends):\n" + "\n".join(
        f"- {i['title']}" + (f" ({i['searches']} searches)" if i["searches"] else "") + (f": {i['story']}" if i["story"] else "") for i in items[:min(20, max(1, int(count or 8)))])


TOOLS = {
    "news_today": (news_today, tool("news_today", "Today's news", "The headlines of today, each with its source, the time it was published and its link (never read a link aloud). They go back a day or two: for the last week, another day or one special event search the web instead.", {
        "topic": words("Usual: top", enum=list(FEEDS)), "words": words("Only headlines with one of these words"),
        "count": words("How many, at most 20. Usual: 6", "integer")})),
    "trending_now": (trending_now, tool("trending_now", "What is trending", "What most people search for on Google today, in one country. These are searches, not news.", {
        "country": words("Two letters, such as US or DE. Leave it out for the country of the user"), "count": words("How many, at most 20. Usual: 8", "integer")})),
}

if __name__ == "__main__":
    serve(TOOLS, "news")
