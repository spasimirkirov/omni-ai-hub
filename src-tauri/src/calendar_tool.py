"""The user's calendars for a model, for reading only: the secret iCal address Google Calendar gives (also Outlook.com, iCloud public
links, any .ics address). CALENDAR_LINKS holds one or more, with spaces or new lines between them. Needs icalendar and recurring-ical-events.
"""
import os
from datetime import date, datetime, time, timedelta

from tool_server import NOT_YOURS, Problem, fetch, serve, tool, words

MOST = 40
DAY_FROM, DAY_TO = time(8), time(22)


def links():
    found = [("https://" + a[9:]) if a.lower().startswith("webcal://") else a for a in os.environ.get("CALENDAR_LINKS", "").split()]
    if not found:
        raise Problem("No calendar is connected. Paste its secret iCal address in the settings.")
    return found


def first_day(day):
    day, today = str(day or "today").strip().lower(), date.today()
    if day in ("today", ""):
        return today
    if day == "tomorrow":
        return today + timedelta(days=1)
    try:
        return date.fromisoformat(day[:10])
    except ValueError:
        raise Problem("Give the day as today, tomorrow or 2026-12-31.") from None


def local(moment):
    """(whole day?, when it is here)"""
    if not isinstance(moment, datetime):
        return True, datetime.combine(moment, time()).astimezone()
    return False, moment.astimezone()  # one without a time zone is meant as local time


def events(begin, until, words=""):
    """(start, is it at an hour?, end, does it take the time?, its line) of all calendars, in order."""
    import icalendar
    import recurring_ical_events

    wanted, rows, broken = str(words or "").lower().split(), [], 0
    addresses = links()
    for url in addresses:
        try:
            calendar = icalendar.Calendar.from_ical(fetch(url))
        except ValueError:
            broken += 1
            continue
        for e in recurring_ical_events.of(calendar, skip_bad_series=True).between(begin, until):
            if str(e.get("STATUS", "")).upper() == "CANCELLED" or not e.get("DTSTART"):
                continue
            title, place = " ".join(str(e.get("SUMMARY") or "(no title)").split()), " ".join(str(e.get("LOCATION") or "").split())
            if wanted and not all(w in f"{title} {place} {e.get('DESCRIPTION') or ''}".lower() for w in wanted):
                continue
            whole, starts = local(e["DTSTART"].dt)
            _, ends = local(e["DTEND"].dt) if e.get("DTEND") else (whole, starts)
            clock = "all day" if whole else f"{starts:%H:%M}" + (f" to {ends:%H:%M}" if ends > starts else "")
            busy = not whole and str(e.get("TRANSP", "")).upper() != "TRANSPARENT"
            rows.append((starts, not whole, ends, busy, f"{starts:%a %d %b}, {clock}: {title[:160]}" + (f" ({place[:120]})" if place else "")))
    if broken == len(addresses):
        raise Problem("There is no calendar at that address. It must be the secret address in iCal format, ending in .ics.")
    return sorted(rows, key=lambda r: r[:2])


def between(day, days):
    start = first_day(day)
    end = start + timedelta(days=min(366, max(1, int(days or 1))))
    return start, end, datetime.combine(start, time()).astimezone(), datetime.combine(end, time()).astimezone()


def calendar_events(day="today", days=1, words=""):
    start, end, begin, until = between(day, days)
    rows = events(begin, until, words)
    span = f"{start:%A %d %B %Y}" + (f" to {end - timedelta(days=1):%A %d %B %Y}" if (end - start).days > 1 else "")
    if not rows:
        return f"Nothing in the calendar: {span}."
    return f"{NOT_YOURS}{span}, {len(rows)} found:\n" + "\n".join(r[4] for r in rows[:MOST]) + (f"\n({len(rows) - MOST} more)" if len(rows) > MOST else "")


def next_event(words=""):
    now = datetime.now().astimezone()
    row = next((r for r in events(now, now + timedelta(days=366), words) if r[1] and r[0] > now), None)
    return f"{NOT_YOURS}Next: {row[4]}" if row else "Nothing with an hour is planned in the next year."


def free_time(day="today", days=1, minutes=30):
    """The gaps between DAY_FROM and DAY_TO of each day."""
    start, end, begin, until = between(day, min(14, max(1, int(days or 1))))
    now, long = datetime.now().astimezone(), timedelta(minutes=max(5, int(minutes or 30)))
    taken, lines = [(r[0], r[2]) for r in events(begin, until) if r[3]], []
    while start < end:
        at = max(datetime.combine(start, DAY_FROM).astimezone(), now)
        close, gaps = datetime.combine(start, DAY_TO).astimezone(), []
        for a, b in [*taken, (close, close)]:
            if min(a, close) - at >= long:
                gaps.append(f"{at:%H:%M} to {min(a, close):%H:%M}")
            at = max(at, b)
        lines.append(f"{start:%a %d %b}: {', '.join(gaps) or 'no free time'}")
        start += timedelta(days=1)
    return f"Free, from {DAY_FROM:%H:%M} to {DAY_TO:%H:%M} (events that last all day are not counted):\n" + "\n".join(lines)


TOOLS = {
    "calendar_events": (calendar_events, tool("calendar_events", "Look in the calendar", "What is in the calendar of the user on a day or in the days after it. "
        "It can only read: it cannot add or change anything.", {
            "day": words("today, tomorrow or a date such as 2026-12-31. Usual: today"), "days": words("How many days from there. Usual: 1; a week: 7", "integer"),
            "words": words("Only events with these words, for example dentist. Look over many days then")})),
    "next_event": (next_event, tool("next_event", "The next event", "The next thing planned in the calendar, whatever the day.", {
        "words": words("Only an event with these words, for example dentist")})),
    "free_time": (free_time, tool("free_time", "Find free time", "When the user is free, between the events of the calendar.", {
        "day": words("today, tomorrow or a date such as 2026-12-31. Usual: today"), "days": words("How many days from there, at most 14. Usual: 1", "integer"),
        "minutes": words("The shortest gap that counts. Usual: 30", "integer")})),
}

if __name__ == "__main__":
    serve(TOOLS, "calendar")
