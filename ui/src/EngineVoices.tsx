import { useCallback, useEffect, useRef, useState } from 'react';
import * as api from './api.ts';
import { download as inBytes } from './Progress.tsx';
import type { Column } from './Table.tsx';
import { DataTable, usePicked } from './Table.tsx';
import type { ShelfVoice, SpeechShelf } from './types.ts';
import { Button, Card, Confirm, Field, Input, Note, Select } from './ui.tsx';
import { languageName } from './voices.ts';
import { lookAtDownloads, saysOf, useDownload, useWork, work } from './working.ts';

/** What is known of the model itself, from the pages of its makers. */
const FACTS: Record<string, [string, string][]> = {
  pocket: [['Made by', 'Kyutai'], ['Version', '4.0.1'], ['Size of the model', '100 million parameters'], ['Sound', '24 kHz, one channel'], ['Runs on', 'processor only'],
    ['Memory', 'about 340 MB'], ['Begins to speak', 'after about 0.1 s'], ['Licence', 'program MIT, model CC BY 4.0'], ['Copies a voice', 'not here yet']],
};
const SAY: Record<string, string> = {
  en: 'Hello! This is how I sound. It is nice to meet you.', de: 'Hallo! So klinge ich. Schön, dich kennenzulernen.', fr: 'Bonjour ! Voici ma voix. Ravi de vous rencontrer.',
  es: '¡Hola! Así sueno yo. Es un placer conocerte.', it: 'Ciao! Questa è la mia voce. È un piacere conoscerti.', pt: 'Olá! É assim que eu falo. É um prazer conhecer você.',
  nl: 'Hallo! Zo klink ik. Leuk je te ontmoeten.', bg: 'Здравей! Така звуча аз. Приятно ми е да се запознаем.', ru: 'Привет! Вот так я звучу. Приятно познакомиться.', uk: 'Привіт! Ось так я звучу. Приємно познайомитися.',
  pl: 'Cześć! Tak brzmi mój głos. Miło cię poznać.', cs: 'Ahoj! Takhle zním. Těší mě.', tr: 'Merhaba! Sesim böyle. Tanıştığımıza memnun oldum.',
  zh: '你好！这是我的声音。很高兴认识你。', ja: 'こんにちは。これが私の声です。はじめまして。', ko: '안녕하세요. 제 목소리예요. 만나서 반가워요.', hi: 'नमस्ते! मेरी आवाज़ ऐसी है। आपसे मिलकर खुशी हुई।',
};

/** The voices of an engine of this computer: what each is, and which are downloaded. `model`: its full name, for listening. */
export function EngineVoices({ engine, model }: { engine: string; model: string }) {
  const key = `voices/${engine}`;
  const [job, got] = [useWork(key), useDownload(`speech/${engine}`)];
  const [language, setLanguage] = useState('en');
  const [shelf, setShelf] = useState<SpeechShelf | null>(null);
  const [search, setSearch] = useState('');
  const [getting, setGetting] = useState<string | null>(null);
  const [playing, setPlaying] = useState('');
  const [error, setError] = useState('');
  /** No ids: the whole language. */
  const [gone, setGone] = useState<{ ids: string[]; name: string } | null>(null);
  const busy = job.busy || got?.state === 'now';
  const asked = useRef('');
  const look = useCallback(() => {
    asked.current = language;
    return api.speechShelf(engine, language).then((s) => { if (asked.current === language) setShelf(s); }, (e) => setError(api.errorText(e)));
  }, [engine, language]);
  useEffect(() => { void look(); }, [look, busy]);
  const sound = useRef<HTMLAudioElement | null>(null);
  useEffect(() => () => { sound.current?.pause(); }, []);
  const apart = engine === 'pocket' || engine === 'piper';
  const words = search.trim().toLowerCase();
  const shown = (shelf?.voices ?? []).filter((v) => `${v.name} ${v.id} ${v.gender} ${v.licence} ${v.from}`.toLowerCase().includes(words));
  const picked = usePicked(shown.map((v) => v.id));
  if (!shelf) return error ? <Note tone="bad">{error}</Note> : null;

  const tongue = shelf.languages.find((l) => l.code === language);
  const chosen = shown.filter((v) => picked.has(v.id));
  const [missing, here] = [chosen.filter((v) => !v.here), chosen.filter((v) => v.here)];
  const needs = (list: ShelfVoice[]) => list.reduce((sum, v) => sum + v.size, tongue?.here ? 0 : tongue?.size ?? 0);
  const get = (voices: string[]) => {
    setGetting(voices.length === 1 ? voices[0]! : '');
    void work(key, () => api.speechGetVoices(engine, language, voices));
    setTimeout(() => void lookAtDownloads(), 300);
  };
  const listen = async (v: ShelfVoice) => {
    sound.current?.pause();
    setError('');
    setPlaying(v.id);
    try {
      const a = await api.ask({ path: '/audio/speech', json: { model, voice: v.id, language, input: SAY[language] ?? '1, 2, 3, 4, 5.' } });
      if (!a.base64) throw new Error(api.problemIn(a.text) || 'The voice gave no sound.');
      sound.current = new Audio(`data:${a.contentType};base64,${a.base64}`);
      await sound.current.play();
    } catch (e) { setError(api.errorText(e)); } finally { setPlaying(''); void look(); }
  };
  const status = saysOf(got, job);
  const columns: Column<ShelfVoice>[] = [
    { id: 'name', title: 'Voice', by: (v) => v.name, cell: (v) => <span className="block truncate" title={v.id}><b>{v.licence ? v.name.replace(`, ${v.licence}`, '') : v.name}</b></span> },
    { id: 'gender', title: 'Gender', by: (v) => v.gender || null, className: 'w-24', cell: (v) => v.gender || <span className="text-muted">–</span> },
    { id: 'licence', title: 'Licence', by: (v) => v.licence || null, className: 'w-1/5 @max-[600px]:hidden', cell: (v) => <span className="block truncate" title={v.licence}>{v.licence || <span className="text-muted">{engine === 'piper' ? 'on its page' : 'of the model'}</span>}</span> },
    ...(engine === 'pocket' ? [{ id: 'from', title: 'Recorded by', by: (v) => v.from, className: 'w-1/4 @max-[700px]:hidden', cell: (v) => <span className="block truncate text-muted" title={v.from}>{v.from}</span> }] satisfies Column<ShelfVoice>[] : []),
    ...(apart ? [{ id: 'size', title: 'Size', by: (v) => v.size, biggest: true, right: true, className: 'w-24', cell: (v) => inBytes(v.size) }] satisfies Column<ShelfVoice>[] : []),
    { id: 'more', title: 'Actions', quiet: true, right: true, className: 'w-44', cell: (v) => (
      <span className="inline-flex justify-end gap-1">
        {(v.here || apart) && <Button look="quiet" className="!px-1.5 !py-0 text-[13px]" busy={playing === v.id} disabled={!!playing || busy} aria-label={`Listen to ${v.name}`}
          title={v.here ? undefined : `Downloads it first, ${inBytes(needs([v]))}`} onClick={() => void listen(v)}>Listen</Button>}
        {v.here ? <>
          {apart && <Button look="quiet" className="!px-1.5 !py-0 text-[13px]" disabled={busy || !!playing} aria-label={`Delete ${v.name}`} onClick={() => setGone({ ids: [v.id], name: v.name })}>Delete</Button>}
        </> : apart ? <Button look="quiet" className="!px-1.5 !py-0 text-[13px]" busy={busy && getting === v.id} disabled={busy} aria-label={`Download ${v.name}`} onClick={() => get([v.id])}>Download</Button>
          : <span className="text-[13px] text-muted">not here yet</span>}
      </span>) },
  ];
  const codes = shelf.languages.map((l) => ({ ...l, name: languageName(l.code) })).sort((a, b) => a.name.localeCompare(b.name));
  return (
    <Card title={`Voices (${shelf.voices.filter((v) => v.here).length} of ${shelf.voices.length} here)`}>
      {FACTS[engine] && <dl className="mb-4 grid grid-cols-[repeat(auto-fit,minmax(180px,1fr))] gap-x-6 gap-y-2 text-[13px]">
        {FACTS[engine].map(([name, text]) => <div key={name}><dt className="text-muted">{name}</dt><dd>{text}</dd></div>)}</dl>}
      <div className="mb-3 flex flex-wrap items-end gap-3">
        <div className="w-72"><Field label="Language">{(id) => <Select id={id} value={language} onChange={(e) => setLanguage(e.target.value)}>
          {codes.map((l) => <option key={l.code} value={l.code}>{l.name}{apart && (l.here ? `, ${l.voices} here` : l.size ? `, ${inBytes(l.size)} to download` : '')}</option>)}</Select>}</Field></div>
        <Input aria-label="Search voices" placeholder="Search" className="!w-auto min-w-40 flex-1" value={search} onChange={(e) => setSearch(e.target.value)} />
        {engine === 'pocket' && tongue?.here && <Button disabled={busy} onClick={() => setGone({ ids: [], name: languageName(language) })}>Delete {languageName(language)}</Button>}
      </div>
      <p role="status" className="mb-3 min-h-5 text-[13px] text-muted">{busy ? `${status} You can leave this page: it goes on.`
        : engine === 'pocket' && !tongue?.here ? `${languageName(language)} is not here. It comes with the first voice you download: ${inBytes(tongue?.size ?? 0)}, once for all of them.`
          : apart ? 'Listen works for every voice: one that is not here is downloaded first.' : 'All voices come with the model.'}</p>
      {(error || job.error) && !busy && <div className="mb-3"><Note tone="bad">{error || job.error}</Note></div>}
      {apart && <div className="mb-3 flex min-h-9 items-center gap-2">
        <Button disabled={busy || !missing.length} onClick={() => get(missing.map((v) => v.id))}>Download selected{missing.length > 0 && ` (${missing.length}), ${inBytes(needs(missing))}`}</Button>
        <Button disabled={busy || !!playing || !here.length} onClick={() => setGone({ ids: here.map((v) => v.id), name: here.length === 1 ? here[0]!.name : `${here.length} voices` })}>Delete selected{here.length > 0 && ` (${here.length})`}</Button>
        <span className="min-w-0 truncate text-[13px] text-muted">{chosen.length ? `${chosen.length} of ${shown.length} selected` : 'Tick voices, or all with the box on top.'}</span>
      </div>}
      <DataTable id={`voices-${engine}`} label="Voices" rows={shown} columns={columns} keyOf={(v) => v.id} of={`${language} ${search}`} {...(apart && { picked })} empty="No such voice." />
      {gone && <Confirm title={`Delete ${gone.name}?`} text={gone.ids.length ? 'What you delete leaves the disk. It can be downloaded again.' : 'The language and all its voices leave the disk. When another voice fails, Pocket TTS no longer steps in for it. It can be downloaded again.'}
        action="Delete" onClose={() => setGone(null)} onConfirm={async () => {
          try { for (const id of gone.ids.length ? gone.ids : ['']) await api.speechDropVoice(engine, language, id); picked.clear(); } finally { await look(); }
        }} />}
    </Card>
  );
}
