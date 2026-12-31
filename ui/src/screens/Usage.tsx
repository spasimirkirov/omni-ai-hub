import { ChartColumn, List, Table2 } from 'lucide-react';
import { useCallback, useEffect, useState } from 'react';
import * as api from '../api.ts';
import { count, everyDay, pricesFrom, SERVICE_LABELS, sumMoney } from '../logic.ts';
import { Sections } from '../Sections.tsx';
import { useHub } from '../state.tsx';
import type { Report, Row, Service, Sum } from '../types.ts';
import { valueOf } from '../usageChart.ts';
import type { Measure } from '../usageChart.ts';
import { DataTable } from '../Table.tsx';
import { shortDay, UsageChart } from '../UsageColumns.tsx';
import { Button, Card, Confirm, Note, Screen, Select, Tabs, Toast } from '../ui.tsx';
import { appName, Requests } from './Home.tsx';

const MEASURES: [Measure, string][] = [['cost_nano', 'Cost'], ['requests', 'Requests'], ['tokens', 'Tokens']];
type Split = 'model' | 'app' | 'provider';
const HOURS = Array.from({ length: 24 }, (_, i) => String(i).padStart(2, '0'));

function Table({ rows, name, measure }: { rows: Sum[]; name: (s: Sum) => string; measure: Measure }) {
  const most = Math.max(...rows.map((r) => valueOf(r, measure)), 0);
  return <DataTable id="usage" label="Who used what" rows={rows} keyOf={(r) => r.name} of={`${rows.length} ${rows[0]?.name}`} empty="Nothing yet." columns={[
    { id: 'name', title: 'Name', by: (r) => name(r).toLowerCase(), cell: (r) => <span className="block truncate" title={name(r)}>{name(r)}</span> },
    { id: 'bar', title: 'How much of the most', quiet: true, className: 'w-32 @max-[700px]:hidden', cell: (r) => <div className="h-1.5 rounded bg-bar" style={{ width: `${most ? (valueOf(r, measure) / most) * 100 : 0}%` }} aria-hidden /> },
    { id: 'cost', title: 'Cost', by: (r) => r.cost_nano, right: true, biggest: true, className: 'w-24', cell: (r) => <>{sumMoney(r)}{r.unknown > 0 && r.cost_nano > 0 && <span className="text-muted" title={`${r.unknown} requests without a known price`}> + ?</span>}</> },
    { id: 'requests', title: 'Requests', by: (r) => r.requests, right: true, biggest: true, className: 'w-24', cell: (r) => count(r.requests) },
    { id: 'failed', title: 'Failed', by: (r) => r.errors, right: true, biggest: true, className: 'w-20 @max-[700px]:hidden', cell: (r) => count(r.errors) },
    { id: 'in', title: 'Tokens in', by: (r) => r.input, right: true, biggest: true, className: 'w-24', cell: (r) => count(r.input) },
    { id: 'out', title: 'Tokens out', by: (r) => r.output, right: true, biggest: true, className: 'w-28 @max-[700px]:hidden', cell: (r) => count(r.output) },
  ]} />;
}

const PERIODS: [number, string][] = [[1, 'Today'], [7, '7 days'], [30, '30 days'], [90, '90 days'], [365, 'A year']];

/** The page as it was left: shown at once, until the new numbers are ready. */
const left: { days: number; app: string; provider: string; split: Split; report: Report | null; rows: Row[] } = { days: 30, app: '', provider: '', split: 'model', report: null, rows: [] };

export default function Usage() {
  const { all } = useHub();
  const [days, setDays] = useState(left.days);
  const [app, setApp] = useState(left.app);
  const [provider, setProvider] = useState(left.provider);
  const [picked, setMeasure] = useState<Measure | null>(null);
  const [by, setBy] = useState<'by_model' | 'by_app' | 'by_provider' | 'by_kind' | 'by_day'>('by_model');
  const [split, setSplit] = useState(left.split);
  const [report, setReport] = useState(left.report);
  const [rows, setRows] = useState(left.rows);
  const [message, setMessage] = useState<{ tone: 'good' | 'bad'; text: string } | null>(null);
  const [clearing, setClearing] = useState(false);
  const look = useCallback(async () => {
    try {
      const of = { ...(app && { app }), ...(provider && { provider }) };
      const [report, rows] = await Promise.all([api.usageReport({ days, split, ...of }), api.usageRecent(50, of)]);
      Object.assign(left, { days, app, provider, split, report, rows });
      setReport(report);
      setRows(rows);
    } catch (e) { setMessage({ tone: 'bad', text: `The statistics cannot be read: ${api.errorText(e)}` }); }
  }, [days, app, provider, split]);
  useEffect(() => {
    void look();
    const timer = setInterval(() => { if (!document.hidden) void look(); }, 5000);
    return () => clearInterval(timer);
  }, [look]);
  const t = report?.total;
  const measure = picked ?? (t && t.cost_nano === 0 ? 'requests' : 'cost_nano');
  const named = (what: string, id: string) => (what === 'app' ? appName(all.apps, id) : what === 'provider' ? all.providers.find((p) => p.id === id)?.name ?? id : id);
  const name = (s: Sum) => (by === 'by_app' ? named('app', s.name) : by === 'by_provider' ? named('provider', s.name)
    : by === 'by_kind' ? SERVICE_LABELS[s.name as Service] ?? s.name : by === 'by_day' ? shortDay(s.name) : s.name);
  const nothing = <div className="pt-3"><Note>Nothing was used in this period.</Note></div>;
  // As the numbers that are shown: a new period is drawn when its numbers are here.
  const hourly = report?.over_time[0]?.at.length === 2;
  const times = hourly ? HOURS : everyDay([], days, (name) => ({ name })).map((d) => d.name);
  return (
    <Screen title="Usage & Costs" about="Who used what, and what it cost. What was said is never saved." side={<>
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
      {t && report && <Sections label="Parts of Usage & Costs" parts={[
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
        <Card title={hourly ? 'Today, by the hour' : days > 92 ? 'By week' : 'By day'} side={<div className="flex flex-wrap justify-end gap-2">
          <Tabs label="Split by" tabs={[['model', 'By model'], ['app', 'By app'], ['provider', 'By provider']]} value={split} onChange={setSplit} />
          <Tabs label="Measure" tabs={MEASURES} value={measure} onChange={setMeasure} /></div>}>
          <UsageChart times={times} parts={report.over_time} measure={measure} name={(id) => named(split, id)} />
        </Card>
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
