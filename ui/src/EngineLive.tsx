// What Basalt is doing now, by its own figures. Asked once a second, only while this is on the screen.
import { useEffect, useRef, useState } from 'react';
import * as api from './api.ts';
import type { Live, LogLine } from './live.ts';
import { addLogs, gigabytes, share, spark } from './live.ts';
import { count } from './logic.ts';
import { Button, Card, cx, Note, Tabs, Toggle } from './ui.tsx';

type Tab = 'now' | 'requests' | 'slots' | 'hardware' | 'logs';
const TABS: [Tab, string][] = [['now', 'Now'], ['requests', 'Requests'], ['slots', 'Slots'], ['hardware', 'Hardware'], ['logs', 'Logs']];
const rate = (n: number | null | undefined) => (typeof n === 'number' ? n.toFixed(1) : '–');
const clock = (s: number | null | undefined) => (s ? new Date(s * 1000).toLocaleTimeString([], { hour: '2-digit', minute: '2-digit', second: '2-digit' }) : '–');

function Figure({ name, value, unit }: { name: string; value: string; unit?: string }) {
  return <div><p className="text-[13px] text-muted">{name}</p><p className="text-[22px] font-semibold tabular-nums">{value}{unit && <span className="ml-1 text-[13px] font-normal text-muted">{unit}</span>}</p></div>;
}

function Bar({ part, whole, label }: { part?: number | null; whole?: number | null; label: string }) {
  const width = typeof part === 'number' && whole ? Math.min(100, (100 * part) / whole) : 0;
  return (
    <div role="img" aria-label={label} className="h-2 overflow-hidden rounded-full bg-raised">
      <div className="h-full rounded-full bg-accent" style={{ width: `${width}%` }} />
    </div>
  );
}

function Table({ head, rows }: { head: string[]; rows: (string | number)[][] }) {
  return (
    <div className="overflow-auto">
      <table className="w-full text-left text-[13px]">
        <thead className="text-muted"><tr>{head.map((h) => <th key={h} className="py-1 pr-3 font-medium whitespace-nowrap">{h}</th>)}</tr></thead>
        <tbody>{rows.map((r, i) => <tr key={i} className="border-t border-line">{r.map((c, n) => <td key={n} className="py-1.5 pr-3 whitespace-nowrap tabular-nums">{c}</td>)}</tr>)}</tbody>
      </table>
    </div>
  );
}

function Logs({ lines }: { lines: LogLine[] }) {
  const [warnings, setWarnings] = useState(false);
  const end = useRef<HTMLDivElement>(null);
  const shown = warnings ? lines.filter((l) => l.lvl !== 'info') : lines;
  // Follows the newest line, unless one is reading further up.
  useEffect(() => {
    const box = end.current;
    if (box && box.scrollHeight - box.scrollTop - box.clientHeight < 120) box.scrollTop = box.scrollHeight;
  }, [shown.length]);
  useEffect(() => { if (end.current) end.current.scrollTop = end.current.scrollHeight; }, [warnings]);
  return (
    <>
      <div className="mb-2 flex items-center gap-2"><Toggle label="Only warnings" on={warnings} onChange={setWarnings} /><span>Only warnings and errors</span></div>
      <div ref={end} className="h-[46vh] overflow-auto rounded-lg border border-line bg-bg p-2 font-mono text-[12px] select-text">
        {shown.map((l) => <p key={l.id} className={cx('break-words whitespace-pre-wrap', l.lvl === 'err' ? 'text-bad' : l.lvl === 'warn' && 'text-warn')}><span className="text-muted">{clock(l.t)}</span> {l.msg}</p>)}
        {!shown.length && <p className="text-muted">{warnings ? 'No warnings.' : 'Nothing yet.'}</p>}
      </div>
      <p className="mt-1 text-[13px] text-muted">Only shown here: the Hub does not save them.</p>
    </>
  );
}

/** `look` asks for the figures and the log lines after a number; it stays the same while this is open. */
export default function EngineLive({ name: engine, look: ask }: { name: string; look: (after: number | null) => Promise<Live> }) {
  const [tab, setTab] = useState<Tab>('now');
  const [live, setLive] = useState<Live | null>(null);
  const [logs, setLogs] = useState<LogLine[]>([]);
  const [error, setError] = useState('');
  const last = useRef<number | null>(null);
  const [again, setAgain] = useState(0);
  useEffect(() => {
    let current = true;
    let timer = 0;
    const look = async () => {
      let wait = 1000;
      if (!document.hidden) {
        try {
          const next = await ask(last.current);
          if (!current) return;
          setLive(next);
          setError('');
          setLogs((have) => { const all = addLogs(have, next.logs); last.current = all.at(-1)?.id ?? null; return all; });
        } catch (e) {
          if (!current) return;
          setLive(null);
          setError(api.errorText(e));
          wait = 5000;
        }
      }
      if (current) timer = window.setTimeout(() => void look(), wait);
    };
    void look();
    return () => { current = false; clearTimeout(timer); };
  }, [ask, again]);
  if (error) return <Note tone="warn" side={<Button onClick={() => setAgain(again + 1)}>Look again</Button>}>{error} Its figures come here once it runs.</Note>;
  if (!live) return <p role="status" className="text-muted">Asking {engine}…</p>;
  const { metrics, slots } = live;
  const now = metrics?.live;
  const gpus = metrics?.hardware?.gpus ?? [];
  const name = (i: number | undefined) => metrics?.hardware_static?.gpus?.find((g) => g.index === i)?.name ?? `Graphics card ${(i ?? 0) + 1}`;
  const has: Record<Tab, boolean> = { now: !!metrics, requests: !!metrics?.requests, slots: !!slots, hardware: !!metrics?.hardware, logs: !!live.logs };
  const tabs = TABS.filter(([t]) => has[t]);
  const at = has[tab] ? tab : tabs[0]?.[0];
  const line = metrics?.history?.tok_s ?? [];
  return (
    <Card title={metrics?.engine?.model ?? engine} side={now?.state && <span className="text-[13px] text-muted"><span aria-hidden className={['unloaded', 'asleep', 'not started', 'nothing loaded'].includes(now.state) ? 'text-muted' : 'text-good'}>● </span>{now.state}</span>}>
      {at && <div className="mb-3"><Tabs label="Parts" tabs={tabs} value={at} onChange={setTab} /></div>}
      {!at && <p className="text-muted">This version of it does not give any figures.</p>}
      {at === 'now' && <>
        <div className="mb-4 grid grid-cols-4 gap-4">
          <Figure name="Speed" value={rate(now?.tok_s ?? 0)} unit="tokens a second" />
          <Figure name="Requests running" value={count(now?.slots?.active)} />
          <Figure name="Waiting" value={count(now?.slots?.queue_depth)} />
          {metrics?.best && <Figure name="Best so far" value={rate(metrics.best.decode?.tok_s)} unit="tokens a second" />}
        </div>
        {line.length > 1 && <figure>
          <svg viewBox="0 0 600 90" preserveAspectRatio="none" className="h-24 w-full border-b border-line" role="img" aria-label={`Tokens a second in the last minute, at most ${rate(Math.max(...line.map((v) => v ?? 0)))}`}>
            <polyline points={spark(line, 600, 86)} transform="translate(0 2)" fill="none" stroke="currentColor" strokeWidth="2" vectorEffect="non-scaling-stroke" className="text-accent" />
          </svg>
          <figcaption className="mt-1 text-[13px] text-muted">Tokens a second in the last minute, at most {rate(Math.max(...line.map((v) => v ?? 0)))}</figcaption>
        </figure>}
      </>}
      {at === 'requests' && (metrics?.requests?.length
        ? <Table head={['Time', 'Slot', 'Tokens in', 'From cache', 'First token', 'Tokens out', 'Speed', 'Took', 'Ended']} rows={metrics.requests.map((r) => [
          clock(r.time), r.slot ?? '–', count(r.prompt_tokens), share(r.reused, r.prompt_tokens), typeof r.ttft_s === 'number' ? `${r.ttft_s} s` : '–', count(r.output_tokens),
          rate(r.decode_tok_s), typeof r.duration_s === 'number' ? `${r.duration_s} s` : '–', r.finish ?? '–'])} />
        : <p className="text-muted">No requests since it started.</p>)}
      {at === 'slots' && (slots?.length ? <div className="grid grid-cols-2 gap-3">{slots.map((s, i) => (
        <div key={s.id ?? i} className="rounded-lg border border-line p-3">
          <p className="mb-1 flex justify-between"><b>Slot {s.id ?? i}</b><span className="text-muted">{s.state ?? '–'}{s.tok_s ? `, ${rate(s.tok_s)} tokens a second` : ''}</span></p>
          <Bar part={s.ctx_used} whole={s.n_ctx} label={`Context used: ${share(s.ctx_used, s.n_ctx)}`} />
          <p className="mt-1 text-[13px] text-muted tabular-nums">Context {count(s.ctx_used)} of {count(s.n_ctx)} ({share(s.ctx_used, s.n_ctx)})</p>
        </div>))}</div> : <p className="text-muted">No model is loaded.</p>)}
      {at === 'hardware' && <div className="flex flex-col gap-4">
        {gpus.map((g, i) => (
          <div key={g.index ?? i}>
            <p className="mb-1 flex flex-wrap justify-between gap-2"><b>{name(g.index ?? i)}</b><span className="text-muted tabular-nums">{g.util ?? '–'}% busy · {g.temp ?? '–'} °C · {typeof g.power === 'number' ? Math.round(g.power) : '–'} W</span></p>
            <Bar part={g.mem_used} whole={g.mem_total} label={`Graphics memory used: ${share(g.mem_used, g.mem_total)}`} />
            <p className="mt-1 text-[13px] text-muted tabular-nums">Graphics memory {gigabytes(g.mem_used)} of {gigabytes(g.mem_total)}</p>
          </div>))}
        <div>
          <p className="mb-1 flex justify-between"><b>Computer</b><span className="text-muted tabular-nums">{typeof metrics?.hardware?.cpu === 'number' && `processor ${Math.round(metrics.hardware.cpu)}% busy`}</span></p>
          <Bar part={metrics?.hardware?.ram_used} whole={metrics?.hardware?.ram_total} label={`Memory used: ${share(metrics?.hardware?.ram_used, metrics?.hardware?.ram_total)}`} />
          <p className="mt-1 text-[13px] text-muted tabular-nums">Memory {gigabytes(metrics?.hardware?.ram_used)} of {gigabytes(metrics?.hardware?.ram_total)}</p>
        </div>
      </div>}
      {at === 'logs' && <Logs lines={logs} />}
    </Card>
  );
}
