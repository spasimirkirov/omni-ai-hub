// What is being downloaded or added, for every page at once: a page that is left and opened again
// still knows it. The Hub itself says what it downloads; the window adds what it has asked for.
import { useSyncExternalStore } from 'react';
import * as api from './api.ts';
import { partOf } from './downloads.ts';
import type { Download } from './types.ts';

export interface Work { busy: boolean; error: string; result?: unknown }
let list: Download[] | null = null;
let jobs: Record<string, Work> = {};
const listeners = new Set<() => void>();
const tell = () => listeners.forEach((l) => l());
const subscribe = (l: () => void) => { listeners.add(l); return () => void listeners.delete(l); };

export async function lookAtDownloads(): Promise<void> {
  const next = await api.downloads().catch(() => null);
  if (!next || JSON.stringify(next) === JSON.stringify(list)) return;
  list = next;
  tell();
}

/** Asks for as long as the window is open. `ended`: something that went on is over. */
export function watchDownloads(ended: () => void): () => void {
  let timer = 0;
  let over = false;
  const look = async () => {
    const before = list?.filter((d) => d.state === 'now').map((d) => d.id) ?? [];
    if (!document.hidden) await lookAtDownloads();
    if (before.some((id) => list?.find((d) => d.id === id)?.state !== 'now')) ended();
    if (!over) timer = window.setTimeout(() => void look(), list?.some((d) => d.state === 'now') ? 700 : 2000);
  };
  void look();
  return () => { over = true; clearTimeout(timer); };
}

export const useDownloads = (): Download[] | null => useSyncExternalStore(subscribe, () => list);
/** The last download for this, such as "speech/parakeet". */
export const useDownload = (key: string): Download | undefined => useDownloads()?.find((d) => d.key === key);
const IDLE: Work = { busy: false, error: '' };
export const useWork = (key: string): Work => useSyncExternalStore(subscribe, () => jobs[key] ?? IDLE);

/** Goes on when its page is left. What goes wrong is kept until it is tried again. */
export async function work(key: string, job: () => Promise<unknown>): Promise<void> {
  if (jobs[key]?.busy) return;
  const set = (w: Work) => { jobs = { ...jobs, [key]: w }; tell(); };
  set({ busy: true, error: '' });
  try { set({ busy: false, error: '', result: await job() }); } catch (e) {
    const error = api.errorText(e);
    set({ busy: false, error: error === 'Stopped.' ? '' : error });
  }
}

/** In a few words, for a card; '' when nothing goes on. */
export function saysOf(d: Download | undefined, work: Work): string {
  if (d?.state !== 'now') return work.busy ? 'Starting…' : '';
  if (d.waiting) return 'Waits its turn';
  const part = d.note ? null : partOf(d);
  return part === null ? 'Almost ready…' : part === 100 ? 'Checking…' : `Downloading ${part}%`;
}
