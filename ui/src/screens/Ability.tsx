import { Play, Plus, Star } from 'lucide-react';
import { useState } from 'react';
import * as api from '../api.ts';
import type { AbilityLine } from '../logic.ts';
import { abilityLines, can, choices, inUse, SERVICE_LABELS, troublesHere } from '../logic.ts';
import { ABILITY_ICONS } from '../icons.tsx';
import { LanguageVoices } from '../LanguageVoices.tsx';
import { useLooking } from '../looking.ts';
import { useHub } from '../state.tsx';
import type { Offers, Service } from '../types.ts';
import { Button, Card, cx, Field, Input, Loading, Mark, Modal, ModelSelect, Note, Screen, Toast, Toggle, useSwitched } from '../ui.tsx';

const ABOUT: Record<Service, string> = {
  chat: 'Who talks with you in your programs.', vision: 'Who looks at the pictures your programs send.', reasoning: '',
  images: 'Who makes pictures.', tts: 'Who speaks.', stt: 'Who listens and writes down what was said.',
  decision: 'Who makes the small, quick decisions of your programs. A small and fast model is enough.',
  embeddings: 'Who compares texts by their meaning, for searching in documents and memories.', rerank: 'Who puts search results in the best order.',
  video: 'Who makes videos. One can cost a few dollars, so nobody is ever chosen for you.',
};
const SHOWN = 60;

/** What the providers offer, asked again after five minutes or when a provider changed. */
let known: { of: string; at: number; offers: Offers[] } | null = null;
function useOffers(): { offers: Offers[]; busy: boolean; first: boolean; found: Record<string, string> } {
  const { all } = useHub();
  const of = JSON.stringify(all.providers.map((p) => [p.id, p.base_url, p.key_hint, p.preset === 'comfyui' && p.models.length]));
  const [offers, setOffers] = useState<Offers[]>(known?.offers ?? []);
  const [busy, setBusy] = useState(false);
  const found = useLooking(() => {
    if (known?.of === of && Date.now() - known.at < 5 * 60_000) return setOffers(known.offers);
    setBusy(true);
    api.offers().then((list) => {
      known = { of, at: Date.now(), offers: list };
      setOffers(list);
    }, () => { known ??= { of, at: 0, offers: [] }; }).finally(() => setBusy(false));
  }, of);
  return { offers, busy, first: !known && all.providers.length > 0, found };
}

const Place = ({ local }: { local: boolean }) =>
  <span className={cx('rounded-full px-2 py-0.5 text-[12px]', local ? 'bg-good/10 text-good' : 'bg-raised text-muted')}>{local ? 'local' : 'online'}</span>;

/** The one in use is being turned off: who answers from now on? */
function TakesOver({ line, others, onChoose, onClose }: { line: AbilityLine; others: AbilityLine[]; onChoose: (id: string) => void; onClose: () => void }) {
  const [next, setNext] = useState(others[0]?.id ?? '');
  return (
    <Modal title={`Turn off ${line.name}?`} onClose={onClose}>
      <Field label="Your programs use it now. Who takes over?">{(id) => (
        <ModelSelect id={id} label="Who takes over" empty="Nobody" value={next} onChange={setNext}
          options={others.map((o) => ({ id: o.id, label: o.name, group: o.provider, services: o.services }))} />
      )}</Field>
      {!next && <p className="mt-2 text-warn">! Programs get an error until you choose one.</p>}
      <div className="mt-4 flex justify-end gap-2"><Button onClick={onClose}>Cancel</Button><Button look="main" onClick={() => onChoose(next)}>Turn it off</Button></div>
    </Modal>
  );
}

export default function Ability({ ability }: { ability: Service }) {
  const { all, presets, reload, go } = useHub();
  const { offers, busy, first: looking, found } = useOffers();
  const [search, setSearch] = useState('');
  const [error, setError] = useState('');
  const [leaving, setLeaving] = useState<AbilityLine | null>(null);
  const label = SERVICE_LABELS[ability];
  const chosen = inUse(all.uses, ability);
  const own = (all.uses[ability] ?? []).length > 0;
  const words = search.toLowerCase().split(/\s+/).filter(Boolean);
  const { all: lines, shown, tabs } = useSwitched(abilityLines(all.providers, offers, ability), `${ability} ${busy} ${offers.length}`,
    (l) => words.every((w) => `${l.id} ${l.provider}`.toLowerCase().includes(w)));
  const first = lines.find((l) => l.id === chosen[0]);
  const backup = own ? chosen[1] ?? '' : '';
  const run = (job: () => Promise<unknown>) => job().then(() => setError(''), (e) => setError(api.errorText(e))).then(reload);
  // One that is off and in no other menu comes with everything it can do.
  const turnOn = (l: AbilityLine) => api.switchModel(ability, l.id, true, l.services);
  const use = (l: AbilityLine) => run(async () => {
    if (!l.on) await turnOn(l);
    await api.useModel(ability, [l.id, ...(own ? chosen.slice(1) : [])]);
  });
  const flip = (l: AbilityLine, on: boolean) => {
    if (!on && own && l.id === chosen[0]) setLeaving(l);
    else void run(() => (on ? turnOn(l) : api.switchModel(ability, l.id, false, [])));
  };
  const leave = (l: AbilityLine, next: string) => {
    setLeaving(null);
    void run(async () => {
      await api.useModel(ability, [next, ...chosen.slice(1)].filter((id, i, list) => id && id !== l.id && list.indexOf(id) === i));
      await api.switchModel(ability, l.id, false, []);
    });
  };
  const Icon = ABILITY_ICONS[ability];
  // Free and here first: the quickest way to begin.
  const order = ['own', 'unofficial', 'local', 'cloud'];
  const addable = presets.filter((p) => order.includes(p.category) && p.services.includes(ability) && !all.providers.some((x) => x.preset === p.id))
    .sort((a, b) => order.indexOf(a.category) - order.indexOf(b.category) || a.services.length - b.services.length).slice(0, 6);
  const blind = ability === 'vision' && !own && !!chosen[0] && !first;
  if (looking) {
    return (
      <Screen title={label} about={ABOUT[ability]}>
        <Loading steps={all.providers.map((p) => [p.id, `Asking ${p.name} for its models`])} found={found} />
      </Screen>
    );
  }
  return (
    <Screen title={label} about={ABOUT[ability]}>
      {error && <Toast onClose={() => setError('')}>{error}</Toast>}
      {(lines.length > 0 || busy) && <Card>
        <div className="flex flex-wrap items-center gap-x-6 gap-y-4">
          <span className="grid size-12 shrink-0 place-items-center rounded-2xl bg-accent-soft text-accent"><Icon size={22} aria-hidden /></span>
          <div className="min-w-[240px] flex-1">
            {/* One line, whatever it says: the page below must not move. */}
            <p className="flex h-6 items-center gap-2 text-[13px] text-muted">{first ? (own ? 'In use' : 'In use, the same as for Chat') : 'Press Use beside a model below'}
              {first && (backup && !lines.find((l) => l.id === backup)?.local && first.local ? <span className="text-warn">! If it fails, what you say goes out to the internet.</span>
                : own && (ability === 'vision' || ability === 'decision') && <Button look="quiet" className="!px-1 !py-0" onClick={() => void run(() => api.useModel(ability, []))}>Use the same as for Chat</Button>)}
            </p>
            {first ? <p className="flex flex-wrap items-center gap-x-2.5 text-[18px] font-semibold">{first.name}<span className="text-[13px] font-normal text-muted">{first.provider}</span><Place local={first.local} /></p>
              : <p className="text-[18px] font-semibold text-warn">{blind ? 'The model for Chat does not see pictures' : 'Nobody'}</p>}
          </div>
          {(
            <div className={cx('flex items-center gap-3', !(own && first) && 'invisible')}>
              <label htmlFor="backup" className="text-[13px] text-muted">If it fails</label>
              <div className="w-64"><ModelSelect id="backup" label="If it fails" empty="Nobody else" value={backup} onChange={(next) => void run(() => api.useModel(ability, [chosen[0]!, ...(next ? [next] : [])]))}
                options={choices(all.providers, []).filter((c) => can(c.services, ability) && c.id !== chosen[0])} /></div>
            </div>
          )}
          <Button look="main" disabled={!lines.some((l) => l.on)} onClick={() => go('play', ability)}><Play size={15} aria-hidden />Try it</Button>
        </div>
      </Card>}
      {ability === 'tts' && first && <LanguageVoices model={first.id} />}
      {ability === 'chat' && first && <Card>
        <div className="flex flex-wrap items-center gap-3">
          <label htmlFor="compact" className="min-w-[240px] flex-1"><b className="block">Who shortens long chats</b><span className="text-[13px] text-muted">When a chat gets too long, its older part is summed up. A small, quick model is enough.</span></label>
          <div className="w-72"><ModelSelect id="compact" label="Who shortens long chats" empty="The same as for Chat" value={all.uses.compact?.[0] ?? ''} onChange={(next) => void run(() => api.useModel('compact', next ? [next] : []))}
            options={choices(all.providers, []).filter((c) => can(c.services, 'chat'))} /></div>
        </div>
      </Card>}
      {!lines.length && !busy && (
        <section>
          <div className="mb-5 flex items-center gap-4">
            <span className="grid size-12 shrink-0 place-items-center rounded-2xl bg-accent-soft text-accent"><Icon size={22} aria-hidden /></span>
            <div><h2 className="text-[17px] font-semibold">Choose who does it</h2><p className="text-muted">None of your providers has a model for this yet. Add one of these:</p></div>
          </div>
          <div className="grid grid-cols-[repeat(auto-fill,minmax(320px,1fr))] gap-3">
            {addable.map((p) => (
              <button key={p.id} type="button" onClick={() => go('providers', ability, p.id)} className="group flex items-start gap-3 rounded-2xl border border-line bg-panel p-5 text-left transition hover:border-accent">
                <Mark name={p.name} />
                <span className="min-w-0 flex-1"><b>{p.name}</b><span className="ml-2 text-[12px] text-good">{p.category === 'cloud' ? '' : p.category === 'unofficial' ? 'free, online' : 'on this computer'}</span><span className="mt-0.5 block text-[13px] text-muted">{p.description}</span></span>
                <Plus size={18} aria-hidden className="shrink-0 text-muted group-hover:text-accent" />
              </button>
            ))}
          </div>
          <Button look="quiet" className="mt-3 !px-0" onClick={() => go('providers', ability)}>Show all providers for this</Button>
        </section>
      )}
      {(lines.length > 0 || busy) && <Card title="Models that can do it" side={<>
        {busy && <span className="text-[13px] text-muted" role="status">Asking your providers…</span>}
        {tabs}
        {lines.length > 5 && <Input aria-label="Search models" placeholder="Search by name or provider" className="!w-72" value={search} onChange={(e) => setSearch(e.target.value)} />}
        <Button onClick={() => go('providers', ability)}><Plus size={15} aria-hidden />Add a provider</Button></>}>
        {lines.length > 0 && <div className="flex items-center gap-4 border-b border-line px-3 pb-2 text-[12px] text-muted"><span className="flex-1">Model</span><span className="w-44 text-center">Programs may name it</span><span className="w-24 text-right">Who answers</span></div>}
        <ul className="divide-y divide-line">
          {shown.slice(0, SHOWN).map((l) => {
            // A chat model that decides is switched in Chat.
            const borrowed = !l.services.includes(ability);
            const now = l.id === chosen[0];
            return (
              <li key={l.id} className={cx('flex items-center gap-4 px-3 py-2.5', now && 'bg-accent-soft/40', !l.on && !now && 'opacity-75')}>
                <Mark name={l.provider} />
                <span className="min-w-0 flex-1" title={l.id}><span className={cx('block truncate', now && 'font-semibold')}>{l.name}</span><span className="flex items-center gap-2 text-[13px] text-muted">{l.provider}<Place local={l.local} />{l.free && <span className="text-[12px] text-good">free</span>}</span></span>
                <span className="flex w-44 justify-center">{borrowed ? <span className="text-[12px] text-muted">switched in Chat</span> : <Toggle label={l.id} on={l.on} onChange={(on) => flip(l, on)} />}</span>
                <span className="flex h-8 w-24 items-center justify-end">{now ? <b className="inline-flex items-center gap-1.5 text-accent"><Star size={15} fill="currentColor" aria-hidden />In use</b> : <Button className="!py-1" aria-label={`Use ${l.id}`} onClick={() => void use(l)}>Use</Button>}</span>
              </li>
            );
          })}
        </ul>
        {lines.length > 0 && !shown.length && <p className="px-3 py-6 text-center text-muted">Nothing here. Look under another tab.</p>}
        {shown.length > SHOWN && <p className="border-t border-line px-3 pt-3 text-muted">{shown.length - SHOWN} more. Search to find them.</p>}
        {lines.length > 0 && <p className="mt-3 px-3 text-[13px] text-muted">The one in use answers when a program names no model.</p>}
      </Card>}
      {troublesHere(all.providers, presets, offers, ability).map((t) => <Note key={t.name} tone="warn" side={<Button onClick={() => go('providers', ability)}>Open Providers</Button>}><b>{t.name}</b>: {t.problem}</Note>)}
      {leaving && <TakesOver line={leaving} others={lines.filter((l) => l.on && l.id !== leaving.id).sort((a, b) => Number(b.id === backup) - Number(a.id === backup))} onClose={() => setLeaving(null)} onChoose={(next) => leave(leaving, next)} />}
    </Screen>
  );
}
