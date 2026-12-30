import { ChartColumn, List, Table2 } from 'lucide-react';
import { useCallback, useEffect, useState } from 'react';
import * as api from '../api.ts';
import { count, everyDay, money, pricesFrom, SERVICE_LABELS, sumMoney } from '../logic.ts';
import { Sections } from '../Sections.tsx';
import { useHub } from '../state.tsx';
import type { Report, Row, Service, Sum } from '../types.ts';
import { Button, Card, Confirm, Note, Screen, Select, Tabs, Toast } from '../ui.tsx';
import { appName, Requests } from './Home.tsx';

type Measure = 'cost_nano' | 'requests' | 'tokens';
const MEASURES: [Measure, string][] = [['cost_nano', 'Cost'], ['requests', 'Requests'], ['tokens', 'Tokens']];
const valueOf = (s: Sum, m: Measure) => (m === 'tokens' ? s.input + s.output : s[m]);
const show = (n: number, m: Measure) => (m === 'cost_nano' ? money(n) : count(n));
const shortDay = (name: string) => new Date(`${name}T12:00`).toLocaleDateString('en-US', { month: 'short', day: 'numeric' });

/** Weeks instead of days when there are too many to see. */
function grouped(days: Sum[]): Sum[] {
  if (days.length <= 92) return days;
  const out: Sum[] = [];
  for (let i = days.length % 7 ? (days.length % 7) - 7 : 0; i < days.length; i += 7) {
    const week = days.slice(Math.max(0, i), i + 7);
    const add = (k: 'requests' | 'errors' | 'input' | 'output' | 'cost_nano' | 'unknown') => week.reduce((n, d) => n + d[k], 0);
    out.push({ name: week[0]!.name, requests: add('requests'), errors: add('errors'), input: add('input'), output: add('output'), cost_nano: add('cost_nano'), unknown: add('unknown') });
  }
  return out;
}

function Bars({ days, measure }: { days: Sum[]; measure: Measure }) {
  const [at, setAt] = useState<number | null>(null);
  const bars = grouped(days);
  const most = Math.max(...bars.map((d) => valueOf(d, measure)), 0);
  const current = at === null ? null : bars[at];
  const weekly = bars.length !== days.length;
  return (
    <figure className="relative" onMouseLeave={() => setAt(null)}>
      <figcaption className="mb-1 flex justify-between text-[13px] text-muted">
        <span>{MEASURES.find(([m]) => m === measure)?.[1]} {weekly ? 'a week' : 'a day'}</span><span>most: {show(most, measure)}</span>
      </figcaption>
      <div className="flex h-40 items-end gap-[2px] border-b border-line" role="img" aria-label="Columns by day. The same numbers are in the table “By day”.">
        {bars.map((d, i) => {
          const share = most ? (valueOf(d, measure) / most) * 100 : 0;
          return (
            <div key={d.name} className="flex h-full min-w-0 flex-1 items-end justify-center" onMouseEnter={() => setAt(i)}>
              <div className="w-full max-w-6 rounded-t bg-bar" style={{ height: share ? `max(2px, ${share}%)` : 0, opacity: at === null || at === i ? 1 : 0.55 }} />
            </div>
          );
        })}
      </div>
      <div className="mt-1 flex justify-between text-[12px] text-muted"><span>{bars[0] && shortDay(bars[0].name)}</span>{bars.length > 1 && <span>{shortDay(bars.at(-1)!.name)}</span>}</div>
      {current && (
        <div className="pointer-events-none absolute top-6 z-10 -translate-x-1/2 rounded-lg border border-line bg-panel px-3 py-2 text-[13px] whitespace-nowrap shadow-lg"
          style={{ left: `clamp(90px, ${((at! + 0.5) / bars.length) * 100}%, calc(100% - 90px))` }}>
          <b>{weekly && 'Week from '}{shortDay(current.name)}</b>
          <div>{sumMoney(current)} · {count(current.requests)} requests</div>
          <div className="text-muted">{count(current.input + current.output)} tokens{current.unknown > 0 && ` · ${current.unknown} without a known price`}</div>
        </div>
      )}
    </figure>
  );
}

function Table({ rows, name, measure }: { rows: Sum[]; name: (s: Sum) => string; measure: Measure }) {
  const most = Math.max(...rows.map((r) => valueOf(r, measure)), 0);
  return (
    <div className="overflow-auto">
      <table className="w-full text-left text-[13px]">
        <thead className="sticky top-0 bg-panel text-muted"><tr>{['', '', 'Cost', 'Requests', 'Failed', 'Tokens in', 'Tokens out'].map((h, i) => <th key={i} className={`py-1 pr-3 font-medium ${i > 1 ? 'text-right' : ''}`}>{h}</th>)}</tr></thead>
        <tbody>{rows.map((r) => (
          <tr key={r.name} className="border-t border-line tabular-nums">
            <td className="max-w-[300px] truncate py-1.5 pr-3" title={name(r)}>{name(r)}</td>
            <td className="w-32 pr-3"><div className="h-1.5 rounded bg-bar" style={{ width: `${most ? (valueOf(r, measure) / most) * 100 : 0}%` }} aria-hidden /></td>
            <td className="pr-3 text-right whitespace-nowrap">{sumMoney(r)}{r.unknown > 0 && r.cost_nano > 0 && <span className="text-muted" title={`${r.unknown} requests without a known price`}> + ?</span>}</td>
            {[r.requests, r.errors, r.input, r.output].map((n, i) => <td key={i} className="pr-3 text-right">{count(n)}</td>)}
          </tr>
        ))}</tbody>
      </table>
    </div>
  );
}

const PERIODS: [number, string][] = [[1, 'Today'], [7, '7 days'], [30, '30 days'], [90, '90 days'], [365, 'A year']];

/** The page as it was left: shown at once, until the new numbers are ready. */
const left: { days: number; app: string; provider: string; report: Report | null; rows: Row[] } = { days: 30, app: '', provider: '', report: null, rows: [] };

export default function Usage() {
  const { all } = useHub();
  const [days, setDays] = useState(left.days);
  const [app, setApp] = useState(left.app);
  const [provider, setProvider] = useState(left.provider);
  const [picked, setMeasure] = useState<Measure | null>(null);
  const [by, setBy] = useState<'by_model' | 'by_app' | 'by_provider' | 'by_kind' | 'by_day'>('by_model');
  const [report, setReport] = useState(left.report);
  const [rows, setRows] = useState(left.rows);
  const [message, setMessage] = useState<{ tone: 'good' | 'bad'; text: string } | null>(null);
  const [clearing, setClearing] = useState(false);
  const look = useCallback(async () => {
    try {
      const of = { ...(app && { app }), ...(provider && { provider }) };
      const [report, rows] = await Promise.all([api.usageReport({ days, ...of }), api.usageRecent(50, of)]);
      Object.assign(left, { days, app, provider, report, rows });
      setReport(report);
      setRows(rows);
    } catch (e) { setMessage({ tone: 'bad', text: `The statistics cannot be read: ${api.errorText(e)}` }); }
  }, [days, app, provider]);
  useEffect(() => {
    void look();
    const timer = setInterval(() => { if (!document.hidden) void look(); }, 5000);
    return () => clearInterval(timer);
  }, [look]);
  const t = report?.total;
  const measure = picked ?? (t && t.cost_nano === 0 ? 'requests' : 'cost_nano');
  const name = (s: Sum) => (by === 'by_app' ? appName(all.apps, s.name) : by === 'by_provider' ? all.providers.find((p) => p.id === s.name)?.name ?? s.name
    : by === 'by_kind' ? SERVICE_LABELS[s.name as Service] ?? s.name : by === 'by_day' ? shortDay(s.name) : s.name);
  const nothing = <div className="pt-3"><Note>Nothing was used in this period.</Note></div>;
  const empty = (n: string): Sum => ({ name: n, requests: 0, errors: 0, input: 0, output: 0, cost_nano: 0, unknown: 0 });
  return (
    <Screen title="Usage" about="Who used what, and what it cost. What was said is never saved." side={<>
      <Button onClick={() => void api.usageCsv().then((path) => setMessage({ tone: 'good', text: `Saved: ${path}` }), (e) => setMessage({ tone: 'bad', text: api.errorText(e) }))}>Export CSV</Button>
      <Button look="danger" onClick={() => setClearing(true)}>Delete</Button></>}>
      {message && <Toast tone={message.tone} onClose={() => setMessage(null)}>{message.text}</Toast>}
      <div className="flex flex-wrap gap-2">
        <Select aria-label="Period" className="!w-36" value={days} onChange={(e) => setDays(Number(e.target.value))}>{PERIODS.map(([n, l]) => <option key={n} value={n}>{l}</option>)}</Select>
        <Select aria-label="App" className="!w-44" value={app} onChange={(e) => setApp(e.target.value)}>
          <option value="">Every app</option>{all.apps.map((a) => <option key={a.id} value={a.id}>{a.name}</option>)}<option value="playground">Playground</option>{!all.apps.some((a) => a.id === 'pal-engine') && (app === 'pal-engine' || report?.by_app.some((a) => a.name === 'pal-engine')) && <option value="pal-engine">Pal Engine</option>}
        </Select>
        <Select aria-label="Provider" className="!w-44" value={provider} onChange={(e) => setProvider(e.target.value)}><option value="">Every provider</option>{all.providers.map((p) => <option key={p.id} value={p.id}>{p.name}</option>)}</Select>
      </div>
      {t && report && <Sections label="Parts of Usage" parts={[
        { id: 'sum', title: 'Overview', icon: ChartColumn, body: !t.requests ? nothing : <div className="flex flex-col gap-5 pt-3">
        <div className="grid grid-cols-4 gap-3">
          {([['Cost', sumMoney(t), t.unknown ? `${t.unknown} requests without a known price` : 'estimated'], ['Requests', count(t.requests), `${count(t.errors)} failed`],
            ['Tokens in', count(t.input), ''], ['Tokens out', count(t.output), '']] as const).map(([label, value, note]) => (
            <Card key={label}><p className="text-muted">{label}</p><p className="text-[24px] font-semibold">{value}</p><p className="text-[13px] text-muted">{note}</p></Card>
          ))}
        </div>
        <p className="text-[13px] text-muted">
          Costs are estimated from the public prices of models.dev, {pricesFrom(all.prices_checked)}. OpenRouter reports its own. Your provider’s bill is what counts.
        </p>
        <Card side={<Tabs label="Measure" tabs={MEASURES} value={measure} onChange={setMeasure} />} title="Over time"><Bars days={everyDay(report.by_day, days, empty)} measure={measure} /></Card>
        </div> },
        { id: 'who', title: 'Who used what', icon: Table2, body: !t.requests ? nothing : <div className="pt-3"><Card title={<Tabs label="Table" value={by} onChange={setBy} tabs={[['by_model', 'By model'], ['by_app', 'By app'], ['by_provider', 'By provider'], ['by_kind', 'By kind'], ['by_day', 'By day']]} />}>
          <Table rows={by === 'by_day' ? [...report.by_day].reverse() : report[by]} name={name} measure={measure} />
        </Card></div> },
        { id: 'last', title: 'Last requests', icon: List, body: <div className="pt-3">{rows.length ? <Card><Requests rows={rows} /></Card> : <Note>No requests yet.</Note>}</div> },
      ]} />}
      {clearing && <Confirm title="Delete the statistics?" text="Every number here is deleted for good, also those the monthly limits count with." action="Delete" onClose={() => setClearing(false)} onConfirm={async () => { await api.usageClear(); await look(); }} />}
    </Screen>
  );
}
