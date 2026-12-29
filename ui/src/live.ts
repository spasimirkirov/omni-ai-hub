// What a local engine says about itself (src-tauri/src/live.rs). Any field may be missing: another
// version of the engine must not break the page.

export interface LogLine { id: number; t: number | null; src: string; lvl: string; msg: string }
interface Slot { id?: number | string; state?: string; tok_s?: number; generated?: number; ctx_used?: number; n_ctx?: number; prompt_tokens?: number }
interface Past {
  id?: string; time?: number; slot?: number | null; prompt_tokens?: number; reused?: number | null; output_tokens?: number;
  decode_tok_s?: number | null; ttft_s?: number | null; duration_s?: number; finish?: string;
}
interface Gpu { index?: number; util?: number; mem_used?: number; mem_total?: number; temp?: number; power?: number }
export interface Live {
  metrics: {
    engine?: { model?: string; max_context?: number };
    live?: { state?: string; tok_s?: number | null; generated?: number | null; prompt_tokens?: number | null; slots?: { total?: number; active?: number; queue_depth?: number } };
    requests?: Past[];
    best?: { decode?: { tok_s?: number }; prefill?: { tok_s?: number } };
    totals?: { requests?: number };
    hardware?: { gpus?: Gpu[]; cpu?: number | null; ram_used?: number | null; ram_total?: number | null };
    hardware_static?: { gpus?: { index?: number; name?: string }[] };
    history?: { tok_s?: (number | null)[] };
  } | null;
  slots: Slot[] | null;
  logs: { lines?: LogLine[]; last?: number } | null;
}

const KEPT = 500;

/** The lines so far with the new ones. An engine that started again counts from the beginning. */
export function addLogs(have: LogLine[], logs: Live['logs']): LogLine[] {
  const last = have.at(-1)?.id ?? 0;
  const fresh = logs?.lines ?? [];
  if (logs?.last !== undefined && logs.last < last) return fresh.slice(-KEPT);
  const added = fresh.filter((l) => l.id > last);
  return added.length ? [...have, ...added].slice(-KEPT) : have;
}

export const gigabytes = (bytes: number | null | undefined): string => (typeof bytes === 'number' ? `${(bytes / 2 ** 30).toFixed(1)} GB` : '–');

/** Tokens read in a second, without those that came from the cache. */
export const share = (part: number | null | undefined, whole: number | null | undefined): string =>
  (typeof part === 'number' && whole ? `${Math.round((100 * part) / whole)}%` : '–');

/** The points of a small line chart, `width` by `height`. */
export function spark(values: (number | null)[], width: number, height: number): string {
  const top = Math.max(1, ...values.map((v) => v ?? 0));
  const step = width / Math.max(1, values.length - 1);
  return values.map((v, i) => `${(i * step).toFixed(1)},${(height - ((v ?? 0) / top) * height).toFixed(1)}`).join(' ');
}
