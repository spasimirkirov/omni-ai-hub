import { useCallback, useEffect, useState } from 'react';
import * as api from './api.ts';
import type { OwnVoice } from './types.ts';
import { Button, Card, Confirm, Field, Input, Note } from './ui.tsx';
import { Microphone } from './Voice.tsx';

const MOST = 25 * 1024 * 1024;

/** Voices made from a recording: MOSS learns one from some seconds. */
export function OwnVoices() {
  const [voices, setVoices] = useState<OwnVoice[]>([]);
  const [name, setName] = useState('');
  const [file, setFile] = useState<File | null>(null);
  const [mine, setMine] = useState(false);
  const [busy, setBusy] = useState(false);
  const [error, setError] = useState('');
  const [gone, setGone] = useState<OwnVoice | null>(null);
  const failed = (e: unknown) => setError(api.errorText(e));
  const look = useCallback(() => api.ownVoices().then(setVoices, (e) => setError(api.errorText(e))), []);
  useEffect(() => { void look(); }, [look]);
  const take = (next: File | undefined) => {
    setError(next && next.size > MOST ? 'This recording is too long. Take one under 25 MB.' : '');
    setFile(next && next.size <= MOST ? next : null);
  };
  const learn = async () => {
    setBusy(true);
    setError('');
    try {
      await api.learnVoice(name, file!);
      setName('');
      setFile(null);
      setMine(false);
      await look();
    } catch (e) { failed(e); } finally { setBusy(false); }
  };
  return (
    <Card title="Your own voices">
      <p className="text-muted">Record or choose 5 to 20 seconds of one person speaking, without music. The voice then speaks all 20 languages, and every program can use it. The recording itself is not kept.</p>
      <div className="mt-3 flex flex-wrap items-end gap-3">
        <div className="w-60"><Field label="Name of the voice">{(id) => <Input id={id} value={name} maxLength={60} onChange={(e) => setName(e.target.value)} />}</Field></div>
        <Microphone rate={48000} disabled={busy} onDone={take} onError={setError} />
        <label className="inline-flex h-9 cursor-pointer items-center rounded-lg border border-line bg-raised px-3.5 focus-within:outline-2 focus-within:outline-accent hover:border-accent">Choose a file
          <input type="file" accept="audio/*" className="sr-only" disabled={busy} onChange={(e) => { take(e.target.files?.[0]); e.target.value = ''; }} /></label>
        <span className="flex h-9 items-center text-[13px] text-muted">{file ? file.name : 'No recording yet'}</span>
      </div>
      <label className="mt-3 flex items-center gap-2"><input type="checkbox" className="accent-accent" checked={mine} onChange={(e) => setMine(e.target.checked)} />It is my voice, or the person who speaks has agreed</label>
      <div className="mt-3"><Button look="main" busy={busy} disabled={!name.trim() || !file || !mine} onClick={() => void learn()}>Make the voice</Button></div>
      {error && <div className="mt-3"><Note tone="bad">{error}</Note></div>}
      {voices.length > 0 && <ul className="mt-4 divide-y divide-line">{voices.map((v) => (
        <li key={v.id} className="flex items-center gap-3 py-2"><b className="min-w-0 flex-1 truncate">{v.name}{v.by && <span className="ml-2 text-[13px] font-normal text-muted">made by {v.by}, only for itself</span>}</b>
          <Button onClick={() => setGone(v)}>Delete</Button></li>
      ))}</ul>}
      {gone && <Confirm title={`Delete the voice ${gone.name}?`} text="Programs that use it get another voice or an error." action="Delete" onClose={() => setGone(null)}
        onConfirm={async () => { await api.forgetVoice(gone.id); await look(); }} />}
    </Card>
  );
}
