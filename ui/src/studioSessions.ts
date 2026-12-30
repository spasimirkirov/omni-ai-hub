import { useCallback, useEffect, useRef, useState } from 'react';
import { nameOf } from './agent.ts';
import * as api from './api.ts';
import { begun } from './logic.ts';
import { useSession } from './Sessions.tsx';
import type { ChatEntry } from './types.ts';
import { tellDeleted, useDeleted } from './WorkMenu.tsx';

/** How one picture or video was made. */
export interface Made { path: string; facts: string; asked: string; seed?: number }
interface Kept { name: string; changed: number; items: Made[] }

/** The session that Pictures and Videos work in: a video can start from a picture of the same one. */
export function useStudio(visible: boolean) {
  const [list, setList] = useState<ChatEntry[]>([]);
  const [id, setId] = useState(() => begun());
  const [paths, setPaths] = useState<string[]>([]);
  const [items, setItems] = useState<Made[]>([]);
  /** Those with something nobody has looked at yet. */
  const [news, setNews] = useState<ReadonlySet<string>>(new Set());
  const now = useRef(id);
  now.current = id;
  const saving = useRef(Promise.resolve());

  const look = useCallback(async () => {
    const of = now.current;
    const [all, one] = await Promise.all([api.sessions(), api.readSession<Kept>(of)]);
    setList(all);
    // Another one may have been opened meanwhile.
    if (now.current === of) { setPaths(one.paths); setItems(one.kept?.items ?? []); }
  }, []);
  const go = (next: string) => { now.current = next; setId(next); setPaths([]); setItems([]); return look(); };
  useEffect(() => { if (visible) void look().catch(() => {}); }, [visible, look]);
  useDeleted((path) => { setPaths((all) => all.filter((p) => p !== path)); void look().catch(() => {}); });

  useSession(false, (what, of) => void (what === 'open' ? go(of) : of === now.current ? go(begun()) : look()).catch(() => {}));

  // On the screen it is seen.
  useEffect(() => { if (visible && news.has(id)) setNews((all) => new Set([...all].filter((n) => n !== id))); }, [visible, id, news]);

  /** One after another: pictures and a video may be ready at once. */
  const change = (of: string, how: (kept: Kept) => Kept) => {
    const work = saving.current.then(async () => {
      const { kept } = await api.readSession<Kept>(of);
      await api.saveSession(of, { ...how(kept ?? { name: '', changed: 0, items: [] }) });
    });
    saving.current = work.catch(() => {});
    return work.then(look);
  };
  return {
    list, id, paths, items, look, news,
    isNew: (of: string) => setNews((all) => new Set([...all, of])),
    open: go,
    begin: () => go(begun()),
    add: (of: string, prompt: string, made: Made[]) => change(of, (k) => ({ name: k.name || nameOf(prompt), changed: Date.now(), items: [...made, ...k.items] })),
    rename: (of: string, name: string) => change(of, (k) => ({ ...k, name, changed: k.changed || Date.now() })),
    remove: async (of: string) => {
      const { paths: gone } = await api.readSession<Kept>(of);
      await api.deleteSession(of);
      await (of === now.current ? go(begun()) : look());
      // The chat shows them too.
      gone.forEach(tellDeleted);
    },
  };
}
export type StudioSession = ReturnType<typeof useStudio>;
