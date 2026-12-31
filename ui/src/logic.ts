// What the screens show and decide, without React: tested in logic.test.ts.
import type { Alias, Fit, MarketFlow, ModelEntry, OfferedModel, Preset, Provider, Service, Uses } from './types.ts';

export const SERVICE_LABELS: Record<Service, string> = {
  chat: 'Chat', vision: 'Vision', reasoning: 'Reasoning', tts: 'Voice (TTS)', images: 'Pictures', stt: 'Hearing (STT)',
  embeddings: 'Embeddings', rerank: 'Reranking', decision: 'Decisions', video: 'Video',
};
const ORDER = Object.keys(SERVICE_LABELS) as Service[];

/** What can be ticked for a provider's model. Any chat model may turn out to see or think. */
export function allowedServices(preset: Service[]): Service[] {
  const allowed = new Set(preset);
  if (allowed.has('chat')) allowed.add('vision').add('reasoning');
  return ORDER.filter((s) => allowed.has(s));
}

/** Flip one ability. Seeing and thinking are things a chat model does. */
export function toggleService(services: Service[], service: Service): Service[] {
  const wanted = new Set(services);
  if (wanted.has(service)) {
    wanted.delete(service);
    if (service === 'chat') ['vision', 'reasoning'].forEach((s) => wanted.delete(s as Service));
  } else {
    wanted.add(service);
    if (service === 'vision' || service === 'reasoning') wanted.add('chat');
  }
  return ORDER.filter((s) => wanted.has(s));
}

export interface ModelLine extends ModelEntry { on: boolean; free: boolean; listed: boolean; catalogPrice: OfferedModel['price'] }

/** Everything a model can do, also what is switched off for programs. */
export const does = (m: ModelEntry): Service[] => ORDER.filter((s) => m.services.includes(s) || m.off?.includes(s));

/** The same model that does these. What was switched off for programs stays off. */
export function doing(m: ModelEntry, services: Service[]): ModelEntry {
  const { off: before = [], ...rest } = m;
  const off = services.filter((s) => before.includes(s));
  return { ...rest, services: services.filter((s) => !off.includes(s)), ...(off.length && { off }) };
}

/** The provider's list and what is saved, as one table. Its order never depends on what is on. */
export function modelLines(saved: ModelEntry[], offered: OfferedModel[] | null, allowed: Service[]): ModelLine[] {
  const lines = new Map<string, ModelLine>();
  for (const m of offered ?? []) {
    const services = m.services.length ? m.services : allowed.slice(0, 1);
    lines.set(m.id, { id: m.id, services, on: false, free: m.free, listed: true, catalogPrice: m.price, ...(m.privacy && { privacy: m.privacy }) });
  }
  for (const m of saved) {
    const known = lines.get(m.id);
    lines.set(m.id, { ...(known?.privacy && { privacy: known.privacy }), ...m, on: true, free: known?.free ?? false, listed: !!known, catalogPrice: known?.catalogPrice ?? null });
  }
  return [...lines.values()].sort((a, b) => a.id.localeCompare(b.id));
}

/** What was on the page stays in its place, whatever is switched; one that vanished is still there, off. New ones come last. */
export function steady<T extends { id: string; on: boolean }>(lines: T[], before: T[]): T[] {
  const now = new Map(lines.map((l) => [l.id, l]));
  const known = new Set(before.map((l) => l.id));
  return [...before.map((l) => now.get(l.id) ?? { ...l, on: false }), ...lines.filter((l) => !known.has(l.id))];
}

/** The abilities with a menu of their own, and the rarer ones behind "More". */
export const ABILITIES: Service[] = ['chat', 'vision', 'images', 'tts', 'stt', 'decision'];
export const RARE: Service[] = ['embeddings', 'rerank', 'video'];

/** The models that answer for an ability. Seeing and deciding are left to the chat model when nothing else was chosen. */
/** What a program has set for itself, in words. */
export const settingsText = (settings: Record<string, unknown>): string => Object.entries(settings).filter(([name]) => name !== 'voice_of')
  .map(([name, value]) => `${name.replaceAll('_', ' ')}: ${value && typeof value === 'object' ? Object.entries(value).map(([k, v]) => `${k} ${v}`).join(', ') : value}`).join(' · ');

export function inUse(uses: Uses, ability: Service): string[] {
  const own = uses[ability] ?? [];
  return own.length || (ability !== 'vision' && ability !== 'decision') ? own : uses.chat ?? [];
}

/** A chat model can also decide. */
export const can = (services: Service[], ability: Service): boolean => services.includes(ability) || (ability === 'decision' && services.includes('chat'));

export interface AbilityLine { id: string; name: string; provider: string; local: boolean; on: boolean; free: boolean; services: Service[] }

/** Every model that can do it, also those that are off: those made for it first, then those on this computer. */
export function abilityLines(providers: Provider[], ability: Service): AbilityLine[] {
  const lines = providers.flatMap((p) => p.models.filter((m) => can(does(m), ability)).map((m) =>
    ({ id: `${p.id}/${m.id}`, name: m.id, provider: p.name, local: p.local, on: can(m.services, ability), services: does(m), free: m.id.endsWith(':free') })));
  const made = (l: AbilityLine) => Number(l.services.includes(ability));
  return lines.sort((a, b) => made(b) - made(a) || Number(b.local) - Number(a.local) || a.id.localeCompare(b.id));
}

/** Providers that could do this, but the Hub has none of their models for it. */
export const couldDo = (providers: Provider[], presets: Preset[], ability: Service): Provider[] =>
  providers.filter((p) => presets.find((x) => x.id === p.preset)?.services.includes(ability) && !p.models.some((m) => can(does(m), ability)));

export interface Sort { by: string; down: boolean }
/** Those without a value stay last, whichever way it is sorted; equal ones keep their order. */
export function sorted<T>(rows: T[], by: (row: T) => string | number | null | undefined, down: boolean): T[] {
  const of = rows.map((row) => ({ row, value: by(row) ?? null }));
  return of.sort((a, b) => {
    if (a.value === null || b.value === null) return Number(a.value === null) - Number(b.value === null);
    const order = typeof a.value === 'number' && typeof b.value === 'number' ? a.value - b.value : String(a.value).localeCompare(String(b.value), 'en', { numeric: true });
    return down ? -order : order;
  }).map((x) => x.row);
}

/** A recording as a .wav file, which every hearing model reads. */
let last = 0;
/** The start of a new chat or session, which is its name. Two of one second would share their files, so the second gets the next one. */
export function begun(now = Date.now()): string {
  last = Math.max(Math.floor(now / 1000), last + 1);
  return moment(new Date(last * 1000));
}

/** The start of a session as the name of a folder: 261230140512, by the clock of this computer. */
export function moment(date: Date): string {
  const two = (n: number) => String(n).padStart(2, '0');
  return [date.getFullYear() % 100, date.getMonth() + 1, date.getDate(), date.getHours(), date.getMinutes(), date.getSeconds()].map(two).join('');
}

/** What to tell of a model that may or may not fit. */
export const FITS: Record<Fit, [string, 'good' | 'warn' | 'bad']> = {
  fits: ['Fits', 'good'], swap: ['Fits, another one leaves', 'good'], slower: ['Works, but slower', 'warn'], busy: ['Close other programs first', 'warn'],
  too_big: ['Too big', 'bad'],
};

export function wav(samples: Float32Array, rate: number): Uint8Array<ArrayBuffer> {
  const out = new DataView(new ArrayBuffer(44 + samples.length * 2));
  const text = (at: number, s: string) => [...s].forEach((c, i) => out.setUint8(at + i, c.charCodeAt(0)));
  text(0, 'RIFF'); out.setUint32(4, 36 + samples.length * 2, true); text(8, 'WAVEfmt '); out.setUint32(16, 16, true);
  out.setUint16(20, 1, true); out.setUint16(22, 1, true); out.setUint32(24, rate, true); out.setUint32(28, rate * 2, true);
  out.setUint16(32, 2, true); out.setUint16(34, 16, true); text(36, 'data'); out.setUint32(40, samples.length * 2, true);
  samples.forEach((s, i) => out.setInt16(44 + i * 2, Math.max(-1, Math.min(1, s)) * 0x7fff, true));
  return new Uint8Array(out.buffer);
}

/** Suggests the provider a key belongs to by its unmistakable beginning. The key is sent nowhere. */
export function presetForKey(key: string, presets: Preset[]): Preset | null {
  const text = key.trim();
  const found = presets.filter((p) => p.key_prefix && text.startsWith(p.key_prefix));
  return found.sort((a, b) => b.key_prefix.length - a.key_prefix.length)[0] ?? null;
}

export interface Choice { id: string; label: string; services: Service[]; group: string }

/** Everything a program can ask for: the user's own names first. */
export function choices(providers: Provider[], aliases: Alias[], service?: Service): Choice[] {
  const models = providers.flatMap((p) =>
    p.models.filter((m) => m.services.length).map((m) => ({ id: `${p.id}/${m.id}`, label: m.id, services: m.services, group: p.name })));
  const byId = new Map(models.map((m) => [m.id, m]));
  const names = aliases.map((a) => ({
    id: a.name, label: a.name, group: 'Your names',
    services: ORDER.filter((s) => a.targets.some((t) => byId.get(t.model)?.services.includes(s))),
  }));
  return [...names, ...models].filter((c) => !service || c.services.includes(service));
}

/** The first model that answers a program: Claude Code and Codex have formats of their own, which few providers speak. */
export function modelFor(agent: string | undefined, providers: Provider[], aliases: Alias[], presets: Preset[], allowed?: string[]): string | null {
  const speaks = (id: string) => {
    const preset = presets.find((p) => p.id === id);
    return !preset || preset.category !== 'cloud' || preset.agents.includes(agent ?? '');
  };
  const usable = agent ? choices(providers.filter((p) => speaks(p.preset)), [], 'chat') : choices(providers, aliases, 'chat');
  return usable.find((c) => !allowed || allowed.includes(c.id))?.id ?? null;
}

/** The model a new connection is tried with: a free one if it has one, a new account may hold no credit. */
export const trialModel = (provider: Provider): ModelEntry | undefined => {
  const chats = provider.models.filter((m) => m.services.includes('chat'));
  return chats.find((m) => m.id === 'openrouter/free' || m.id.endsWith(':free')) ?? chats[0];
};

/** How far a download is; `total` is 0 when its size is not known. */
export function downloaded(done: number, total: number): { part: number | null; text: string } {
  const mb = (n: number) => (n / 1e6).toFixed(1);
  if (!done) return { part: 0, text: 'Starting…' };
  if (!total) return { part: null, text: `${mb(done)} MB` };
  return done >= total ? { part: 1, text: 'Installing…' } : { part: done / total, text: `${mb(done)} of ${mb(total)} MB` };
}

const NANO = 1e9;

/** Never shows an unknown price as $0. */
export function money(nano: number | null | undefined): string {
  if (nano === null || nano === undefined) return 'unknown';
  if (nano === 0) return '$0';
  const dollars = nano / NANO;
  if (dollars < 0.0001) return '<$0.0001';
  return `$${dollars < 1 ? dollars.toFixed(4) : dollars.toLocaleString('en-US', { minimumFractionDigits: 2, maximumFractionDigits: 2 })}`;
}

/** The cost of many requests: "unknown" when no price of theirs is known. */
export const sumMoney = (s: { cost_nano: number; unknown: number }): string => money(s.cost_nano === 0 && s.unknown > 0 ? null : s.cost_nano);

/** Where the prices come from: "checked today". */
export function pricesFrom(checked: number | null, now = Date.now()): string {
  if (checked === null) return 'built into this version';
  const days = Math.round((new Date(now).setHours(0, 0, 0, 0) - new Date(checked).setHours(0, 0, 0, 0)) / 86_400_000);
  return `checked ${days <= 0 ? 'today' : days === 1 ? 'yesterday' : `${days} days ago`}`;
}

/** Micro-dollars per million tokens -> "$2.50" */
export const perMillion = (micro: number): string => `$${Number((micro / 1e6).toPrecision(3))}`;

export function count(n: number | null | undefined): string {
  if (n === null || n === undefined) return '–';
  if (n < 10_000) return n.toLocaleString('en-US');
  return new Intl.NumberFormat('en-US', { notation: 'compact', maximumFractionDigits: 1 }).format(n);
}

/** "850 ms", "12.3 s", "17 min 5 s", "1 h 4 min" */
export function seconds(ms: number | null): string {
  if (ms === null) return '–';
  if (ms < 1000) return `${ms} ms`;
  if (ms < 59_950) return `${(ms / 1000).toFixed(1)} s`;
  const all = Math.round(ms / 1000);
  return all < 3600 ? `${Math.floor(all / 60)} min ${all % 60} s` : `${Math.floor(all / 3600)} h ${Math.floor((all % 3600) / 60)} min`;
}
/** A guess is said without false precision: "about 40 s", "about 3 min". */
export const about = (ms: number): string => (ms < 5000 ? 'a few seconds' : ms < 55_000 ? `about ${Math.ceil(ms / 5000) * 5} s` : ms < 3_570_000 ? `about ${Math.round(ms / 60_000)} min` : `about ${(ms / 3_600_000).toFixed(1)} h`);

/** "2.50" dollars -> micro-dollars; undefined for an empty or impossible one. */
export function dollarsToMicro(text: string): number | undefined {
  const value = Number(text.trim().replace(',', '.'));
  return text.trim() && Number.isFinite(value) && value >= 0 ? Math.round(value * 1e6) : undefined;
}

/** The days of a report, also the ones nothing happened on. */
export function everyDay<T extends { name: string }>(days: T[], count: number, empty: (name: string) => T, today = new Date()): T[] {
  const known = new Map(days.map((d) => [d.name, d]));
  return Array.from({ length: count }, (_, i) => {
    const date = new Date(today.getFullYear(), today.getMonth(), today.getDate() - (count - 1 - i));
    const pad = (n: number) => String(n).padStart(2, '0');
    const name = `${date.getFullYear()}-${pad(date.getMonth() + 1)}-${pad(date.getDate())}`;
    return known.get(name) ?? empty(name);
  });
}

export interface FlowWish { words: string; kinds: string[]; runs: string[]; forms: string[]; sources: string[] }
/** Those of the catalogue that fit, and how many each filter hides. Paid ones are shown only when asked for; nothing else is hidden unasked. */
export function flowsFor(all: MarketFlow[], wish: FlowWish): { shown: MarketFlow[]; hidden: Record<string, number> } {
  const asked = wish.words.toLowerCase().split(/\s+/).filter(Boolean);
  const some = (chosen: string[], has: string[]) => !chosen.length || has.some((h) => chosen.includes(h));
  const checks: [string, (f: MarketFlow) => boolean][] = [
    ['Runs in a paid cloud', (f) => f.runs !== 'cloud' || wish.runs.includes('cloud')],
    ['Other words', (f) => { if (!asked.length) return true; const text = `${f.name} ${f.about} ${f.by} ${f.tags.join(' ')} ${f.files.join(' ')}`.toLowerCase(); return asked.every((w) => text.includes(w)); }],
    ['Does something else', (f) => some(wish.kinds, f.kinds)],
    ['Runs in another way', (f) => some(wish.runs, [f.runs])],
    ['Another form of the model', (f) => some(wish.forms, f.forms)],
    ['Another source', (f) => some(wish.sources, [f.source.split('/')[0]!])],
  ];
  const hidden: Record<string, number> = {};
  const shown = all.filter((f) => {
    const why = checks.find(([, fits]) => !fits(f))?.[0];
    if (why) hidden[why] = (hidden[why] ?? 0) + 1;
    return !why;
  });
  return { shown, hidden };
}
