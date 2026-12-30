import { useEffect, useState } from 'react';
import * as api from '../api.ts';
import type { AbilityLine } from '../logic.ts';
import { abilityLines, can, choices, inUse, SERVICE_LABELS } from '../logic.ts';
import { useHub } from '../state.tsx';
import type { Offers, Service } from '../types.ts';
import { Button, Card, Field, Input, Modal, ModelSelect, Note, Screen, Toggle } from '../ui.tsx';

const ABOUT: Record<Service, string> = {
  chat: 'Who talks with you in your programs.', vision: 'Who looks at the pictures your programs send.', reasoning: '',
  images: 'Who makes pictures.', tts: 'Who speaks.', stt: 'Who listens and writes down what was said.',
  decision: 'Who makes the small, quick decisions of your programs. A small and fast model is enough.',
  embeddings: 'Who compares texts by their meaning, for searching in documents and memories.', rerank: 'Who puts search results in the best order.',
  video: 'Who makes videos. One can cost a few dollars, so nobody is ever chosen for you.',
};
const SHOWN = 60;
/** What the Hub can run itself, with models it knows. */
const LOCAL: Service[] = ['chat', 'vision', 'decision'];

/** What the providers offer, asked again after five minutes or when a provider changed. */
let known: { of: string; at: number; offers: Offers[] } | null = null;
function useOffers(): { offers: Offers[]; busy: boolean } {
  const { all } = useHub();
  const of = JSON.stringify(all.providers.map((p) => [p.id, p.base_url, p.key_hint, ['this-computer', 'comfyui', 'stable-diffusion'].includes(p.preset) && p.models.length]));
  const [offers, setOffers] = useState<Offers[]>(known?.offers ?? []);
  const [busy, setBusy] = useState(false);
  useEffect(() => {
    if (known?.of === of && Date.now() - known.at < 5 * 60_000) return setOffers(known.offers);
    let current = true;
    setBusy(true);
    api.offers().then((found) => {
      known = { of, at: Date.now(), offers: found };
      if (current) setOffers(found);
    }, () => {}).finally(() => current && setBusy(false));
    return () => { current = false; };
  }, [of]);
  return { offers, busy };
}

const Place = ({ local }: { local: boolean }) =>
  <span className={local ? 'text-[12px] text-good' : 'text-[12px] text-muted'}>{local ? 'local' : 'online'}</span>;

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
  const { all, reload, go } = useHub();
  const { offers, busy } = useOffers();
  const [search, setSearch] = useState('');
  const [error, setError] = useState('');
  const [leaving, setLeaving] = useState<AbilityLine | null>(null);
  const label = SERVICE_LABELS[ability];
  const chosen = inUse(all.uses, ability);
  const own = (all.uses[ability] ?? []).length > 0;
  const lines = abilityLines(all.providers, offers, all.uses, ability);
  const first = lines.find((l) => l.id === chosen[0]);
  const backup = own ? chosen[1] ?? '' : '';
  const words = search.toLowerCase().split(/\s+/).filter(Boolean);
  const shown = lines.filter((l) => words.every((w) => `${l.id} ${l.provider}`.toLowerCase().includes(w)));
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
  const blind = ability === 'vision' && !own && !!chosen[0] && !first;
  return (
    <Screen title={label} about={ABOUT[ability]} side={<Button disabled={!lines.some((l) => l.on)} onClick={() => go('play', ability)}>Try it</Button>}>
      {error && <Note tone="bad">{error}</Note>}
      <Card>
        <div className="flex flex-wrap items-end gap-x-8 gap-y-3">
          <div className="min-w-[240px] flex-1">
            <p className="text-[13px] text-muted">In use{!own && first && ', the same as for Chat'}</p>
            {first ? <p className="text-[17px] font-semibold">{first.name} <span className="text-[13px] font-normal text-muted">{first.provider}</span> <Place local={first.local} /></p>
              : <p className="text-[17px] font-semibold text-warn">{blind ? 'The model for Chat does not see pictures' : 'Nobody'}</p>}
            {!first && <p className="text-muted">Press Use beside a model below.</p>}
            {own && (ability === 'vision' || ability === 'decision') && <Button look="quiet" className="!px-0" onClick={() => void run(() => api.useModel(ability, []))}>Use the same as for Chat</Button>}
          </div>
          {own && first && (
            <div className="w-72">
              <Field label="If it fails" hint={backup && !lines.find((l) => l.id === backup)?.local && first.local ? <span className="text-warn">! Then what you say goes out to the internet.</span> : undefined}>{(id) => (
                <ModelSelect id={id} label="If it fails" empty="Nobody else" value={backup} onChange={(next) => void run(() => api.useModel(ability, [chosen[0]!, ...(next ? [next] : [])]))}
                  options={choices(all.providers, []).filter((c) => can(c.services, ability) && c.id !== chosen[0])} />
              )}</Field>
            </div>
          )}
        </div>
      </Card>
      <Card title="Models that can do it" side={<span className="text-[13px] text-muted" role="status">{busy ? 'Asking your providers…' : ''}</span>}>
        {lines.length > 5 && <Input aria-label="Search models" placeholder="Search by name or provider" className="mb-2" value={search} onChange={(e) => setSearch(e.target.value)} />}
        {offers.filter((o) => o.problem).map((o) => <p key={o.provider} className="mb-1 text-[13px] text-warn">! {all.providers.find((p) => p.id === o.provider)?.name}: {o.problem}</p>)}
        {!lines.length && !busy && <Note side={<>{LOCAL.includes(ability) && <Button onClick={() => go('computer')}>Run one here</Button>}<Button look="main" onClick={() => go('providers')}>Add a provider</Button></>}>None of your providers has a model for this.</Note>}
        <ul>
          {shown.slice(0, SHOWN).map((l) => {
            // A chat model that decides is switched in Chat.
            const borrowed = !l.services.includes(ability);
            return (
              <li key={l.id} className="flex items-center gap-3 border-t border-line py-1.5">
                {borrowed ? <span className="w-9 text-center text-[12px] text-muted">chat</span> : <Toggle label={l.id} on={l.on} onChange={(on) => flip(l, on)} />}
                <span className="min-w-0 flex-1 truncate" title={l.id}>{l.name} <span className="text-[13px] text-muted">{l.provider}</span>{l.free && <span className="ml-2 text-[12px] text-good">free</span>}</span>
                <Place local={l.local} />
                <span className="w-20 text-right">{l.id === chosen[0] ? <b className="text-accent">★ In use</b> : <Button look="quiet" className="!py-0.5" aria-label={`Use ${l.id}`} onClick={() => void use(l)}>Use</Button>}</span>
              </li>
            );
          })}
        </ul>
        {shown.length > SHOWN && <p className="border-t border-line pt-2 text-muted">{shown.length - SHOWN} more. Search to find them.</p>}
        {lines.length > 0 && <p className="mt-2 text-[13px] text-muted">The switch says whether programs may ask for a model by its name. The one in use answers when they name none.</p>}
      </Card>
      {leaving && <TakesOver line={leaving} others={lines.filter((l) => l.on && l.id !== leaving.id)} onClose={() => setLeaving(null)} onChoose={(next) => leave(leaving, next)} />}
    </Screen>
  );
}
