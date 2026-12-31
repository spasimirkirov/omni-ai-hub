// Asking the Hub for pictures, videos and texts, so that each can be stopped.
import * as api from './api.ts';
import type { Row } from './types.ts';

/** One piece of work: `stop` ends what goes on now. */
export interface Job { stopped: boolean; stop: () => void }
export const newJob = (): Job => ({ stopped: false, stop: () => {} });
export const STOPPED = 'The user stopped this.';

async function whole(path: string, json: unknown, job: Job): Promise<{ status: number; raw: string; row: Row | null }> {
  let raw = '';
  let status = 0;
  let row: Row | null = null;
  const playing = api.play({ path, json }, (e) => { if (e.event === 'start') status = e.status; else if (e.event === 'text') raw += e.text; else if (e.event === 'end') row = e.row; });
  job.stop = playing.stop;
  await playing.done;
  if (job.stopped) throw new Error(STOPPED);
  return { status, raw, row };
}

/** What the user wrote, made by a chat model into the prompt it needs: for a picture, a change to one, a video, or a clearer message. */
export async function improve(model: string, text: string, picture: boolean, job: Job): Promise<string> {
  const { status, raw } = await whole('/hub/improve', { model, text, for: 'auto', has_picture: picture }, job);
  if (status >= 300 || !status) throw new Error(api.problemIn(raw) || `HTTP ${status}`);
  return (JSON.parse(raw) as { text: string }).text;
}

/** They are kept as files at once; gives their paths. */
export async function makePictures(session: string, body: Record<string, unknown>, change: boolean, job: Job): Promise<{ paths: string[]; row: Row | null; asked: string; seeds: number[] }> {
  const { status, raw, row } = await whole(change ? '/images/edits' : '/images/generations', body, job);
  if (status >= 300 || !status) throw new Error(api.problemIn(raw) || `The picture was not made (${status}).`);
  let made: { b64_json: string; revised_prompt?: string; seed?: number }[];
  // Some servers answer 200 with an error.
  try { made = (JSON.parse(raw) as { data: typeof made }).data; if (!made.length) throw new Error(); } catch { throw new Error(api.problemIn(raw) || 'The model answered without a picture.'); }
  const paths: string[] = [];
  for (const d of made) paths.push(await api.keepMade('images', session, d.b64_json));
  return { paths, row, asked: made[0]!.revised_prompt ?? '', seeds: made.flatMap((d) => d.seed ?? []) };
}

export async function makeFilm(session: string, body: Record<string, unknown>, job: Job, onNote: (text: string) => void): Promise<{ paths: string[]; cost?: number; asked: string; seeds: number[] }> {
  const begun = await whole('/videos', body, job);
  if (begun.status >= 300 || !begun.status) throw new Error(api.problemIn(begun.raw) || `The video was not begun (${begun.status}).`);
  const { id, revised_prompt: asked = '', seed } = JSON.parse(begun.raw) as { id: string; revised_prompt?: string; seed?: number };
  const start = Date.now();
  // One at a provider goes on there; only the waiting ends.
  let wake = () => {};
  const cancel = () => { void api.ask({ path: `/videos/${id}/cancel`, json: {} }).catch(() => {}); wake(); };
  job.stop = cancel;
  if (job.stopped) cancel();
  let failures = 0;
  while (!job.stopped) {
    const past = Math.round((Date.now() - start) / 1000);
    onNote(`is being made… ${Math.floor(past / 60)}:${String(past % 60).padStart(2, '0')}`);
    const now = await api.ask({ path: `/videos/${id}` }).then((a) => { failures = 0; return JSON.parse(a.text) as { status: string; error?: unknown; usage?: { cost?: number } }; }, (e) => { if (++failures > 5) throw e; return null; });
    if (now?.status === 'completed') return { paths: [await api.keepMade('videos', session, (await api.ask({ path: `/videos/${id}/content` })).base64)], cost: now.usage?.cost, asked, seeds: seed === undefined ? [] : [seed] };
    if (now && ['failed', 'cancelled', 'expired'].includes(now.status) && !job.stopped) throw new Error(`The video was not made: ${typeof now.error === 'string' ? now.error : (now.error as { message?: string } | undefined)?.message ?? now.status}`);
    if (!job.stopped) await new Promise<void>((resolve) => { wake = resolve; setTimeout(resolve, 3000); });
  }
  throw new Error(STOPPED);
}
