import { X } from 'lucide-react';
import { useEffect, useState } from 'react';
import * as api from './api.ts';
import { useHub } from './state.tsx';
import type { Speaking } from './voices.ts';
import { languageName, languagesOf, speaking } from './voices.ts';
import { Card, IconButton, Select, Toast } from './ui.tsx';

/** Who speaks in which language, for the voices in use. Whoever sends a text gets the voice of its language. */
export function LanguageVoices({ model }: { model: string }) {
  const { all, reload } = useHub();
  const provider = model.split('/')[0]!;
  const [voices, setVoices] = useState<Speaking[] | null>(null);
  const [error, setError] = useState('');
  useEffect(() => {
    let current = true;
    setVoices(null);
    void api.voices(model).then((v) => { if (current) setVoices(v.auto ? v.data : []); }, () => { if (current) setVoices([]); });
    return () => { current = false; };
  }, [model]);
  const set = (language: string, voice: string) => void api.setVoice(provider, language, voice).then(reload, (e) => setError(api.errorText(e)));
  const chosen = Object.entries(all.voices[provider] ?? {});
  const languages = languagesOf(voices ?? [], navigator.language);
  if (voices && !languages.length) return null;
  return (
    <Card title="A voice for each language">
      {error && <Toast onClose={() => setError('')}>{error}</Toast>}
      <p className="mb-3 text-muted">The Hub sees in which language a text is and takes a voice that speaks it. Choose here whose voice it is. A program can have its own.</p>
      {!voices && <p role="status" className="text-muted">Asking for the voices…</p>}
      <ul className="divide-y divide-line">
        {voices && chosen.map(([language, voice]) => (
          <li key={language} className="flex items-center gap-3 py-2">
            <b className="w-48 truncate">{languageName(language)}</b>
            <Select aria-label={`Voice for ${languageName(language)}`} className="!w-80" value={voice} onChange={(e) => set(language, e.target.value)}>
              {!voices.some((v) => v.id === voice) && <option value={voice}>{voice} (not there any more)</option>}
              {speaking(voices, language).map((v) => <option key={v.id} value={v.id}>{v.name}{v.gender && `, ${v.gender}`}</option>)}
            </Select>
            <IconButton icon={X} name={`Let the Hub choose for ${languageName(language)}`} onClick={() => set(language, '')} />
          </li>
        ))}
      </ul>
      {voices && <Select aria-label="Add a language" className="mt-2 !w-48" value="" onChange={(e) => set(e.target.value, speaking(voices, e.target.value)[0]!.id)}>
        <option value="">Add a language</option>
        {languages.filter((l) => !chosen.some(([c]) => c === l)).map((l) => <option key={l} value={l}>{languageName(l)}</option>)}
      </Select>}
    </Card>
  );
}
