import { useEffect, useRef, useState } from 'react';
import * as api from './api.ts';
import { keepPlace, PER_PAGE, placeOf, read, START } from './pages.ts';
import type { Place } from './pages.ts';
import { Pager } from './ui.tsx';

/** A search on a site, page by page. `key` names the question: each goes on from the page it was left at; '' asks nothing yet. */
export function usePaging<T>(key: string, ask: (cursor: string) => Promise<{ found: T[]; next: string }>, onError: (text: string) => void) {
  /** What the site gave last, for which question and cursor. */
  const [page, setPage] = useState<{ key: string; cursor: string; found: T[] } | null>(null);
  const [place, setPlace] = useState<Place>(START);
  const [busy, setBusy] = useState(true);
  const turn = useRef(0);
  const top = useRef<HTMLDivElement>(null);
  const show = async (to: Place) => {
    const mine = ++turn.current;
    const [cursor] = to.steps[to.at]!;
    setPlace(to);
    if (page?.key === key && page.cursor === cursor) { setBusy(false); keepPlace(key, to); return; }
    setBusy(true);
    try {
      const got = await ask(cursor);
      // An answer to an older question comes too late.
      if (mine !== turn.current) return;
      const now = read(to, got.found.length, got.next);
      setPage({ key, cursor, found: got.found });
      setPlace(now);
      keepPlace(key, now);
    } catch (e) {
      if (mine !== turn.current) return;
      setPage(null);
      onError(api.errorText(e));
    }
    setBusy(false);
  };
  const begin = useRef(show);
  begin.current = show;
  useEffect(() => { if (key) void begin.current(placeOf(key)); }, [key]);
  const go = (at: number) => { void show({ ...place, at }); top.current?.scrollIntoView({ block: 'start' }); };
  const current = page?.key === key;
  const [cursor, part] = place.steps[place.at]!;
  const from = busy ? 0 : part * PER_PAGE;
  const last = place.steps.length - 1;
  return {
    top, busy, current, failed: !busy && !page, again: () => void show(START),
    cards: current && (busy || page.cursor === cursor) ? page.found.slice(from, from + PER_PAGE) : [],
    pager: last > 0 ? <Pager at={place.at} total={last + 1} busy={busy} more={place.steps[last]![1] === 0 && place.at < last} onGo={go} className="py-2" /> : null,
  };
}
