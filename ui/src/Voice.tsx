// The microphone and the voice: dictating, reading aloud and talking hands free.
import { useCallback, useEffect, useRef, useState } from 'react';
import type { MicVAD } from '@ricky0123/vad-web';
import * as api from './api.ts';
import { wav } from './logic.ts';
import { Reader, Speaker } from './speaker.ts';
import { byLanguage, firstVoice } from './voices.ts';
import type { Speaking } from './voices.ts';
import { Mic } from 'lucide-react';
import { Button, Field, IconButton, Input, Select } from './ui.tsx';

const micProblem = (e: unknown) => (e instanceof DOMException && e.name === 'NotAllowedError'
  ? 'The microphone is not allowed. Allow it for Omni AI Hub in the settings of your system.' : 'No microphone could be used.');

/** Records until it is pressed again; at most five minutes. */
export function Microphone({ label = 'Record', small, rate = 16000, disabled, onDone, onError }: { label?: string; /** 16000 is enough for hearing. */ rate?: number; /** Only the picture of a microphone. */ small?: boolean; disabled?: boolean; onDone: (file: File) => void; onError: (text: string) => void }) {
  const [recorder, setRecorder] = useState<MediaRecorder | null>(null);
  const [since, setSince] = useState(0);
  useEffect(() => {
    if (!recorder) return;
    const timer = setInterval(() => setSince((s) => s + 1), 1000);
    const end = setTimeout(() => recorder.stop(), 5 * 60_000);
    return () => {
      clearInterval(timer);
      clearTimeout(end);
      // Leaving the page turns the microphone off.
      recorder.stream.getTracks().forEach((t) => t.stop());
    };
  }, [recorder]);
  const start = async () => {
    onError('');
    try {
      const stream = await navigator.mediaDevices.getUserMedia({ audio: true });
      const made = new MediaRecorder(stream);
      const parts: Blob[] = [];
      made.ondataavailable = (e) => parts.push(e.data);
      made.onstop = async () => {
        setRecorder(null);
        const context = new AudioContext({ sampleRate: rate });
        try {
          const sound = await context.decodeAudioData(await new Blob(parts).arrayBuffer());
          onDone(new File([wav(sound.getChannelData(0), sound.sampleRate)], 'recording.wav', { type: 'audio/wav' }));
        } catch { onError('Nothing was recorded.'); } finally { void context.close(); }
      };
      made.start();
      setSince(0);
      setRecorder(made);
    } catch (e) { onError(micProblem(e)); }
  };
  return recorder ? <Button look="danger" onClick={() => recorder.stop()}>Stop ({since} s)</Button> : small ? <IconButton icon={Mic} name={label} disabled={disabled} onClick={() => void start()} /> : <Button disabled={disabled} onClick={() => void start()}><Mic size={15} aria-hidden />{label}</Button>;
}

/** `inline`: without a label above it, for a row of buttons. */
export function VoiceSelect({ model, value, onChange, inline }: { inline?: boolean; model: string; value: string; onChange: (v: string) => void }) {
  const [voices, setVoices] = useState<Speaking[]>([]);
  const [auto, setAuto] = useState(false);
  const now = useRef(value);
  now.current = value;
  useEffect(() => {
    let current = true;
    setVoices([]);
    if (model) api.voices(model).then(({ data: list, auto }) => {
      if (!current) return;
      setVoices(list);
      setAuto(auto);
      if (!list.some((v) => v.id === now.current)) onChange(auto ? '' : firstVoice(list, navigator.language));
    }, () => {});
    return () => { current = false; };
  }, [model, onChange]);
  const control = (id?: string) => (voices.length
    ? <Select id={id} aria-label="Voice" value={value} onChange={(e) => onChange(e.target.value)}>{auto && <option value="">By the language of the text</option>}{byLanguage(voices, navigator.language).map(([language, some]) => {
        const list = some.map((v) => <option key={v.id} value={v.id}>{v.name}{language && v.gender && `, ${v.gender}`}</option>);
        return language ? <optgroup key={language} label={language}>{list}</optgroup> : list;
      })}</Select>
    : <Input id={id} aria-label="Name of a voice" value={value} placeholder="Name of a voice" onChange={(e) => onChange(e.target.value)} />);
  return inline ? <span className="w-44">{control()}</span> : <Field label="Voice">{control}</Field>;
}

/** What was said in a recording. */
export async function written(file: Blob, model: string): Promise<string> {
  const bytes = new Uint8Array(await file.arrayBuffer());
  let raw = '';
  for (let i = 0; i < bytes.length; i += 0x8000) raw += String.fromCharCode(...bytes.subarray(i, i + 0x8000));
  const answer = await api.ask({ path: `/audio/transcriptions?model=${encodeURIComponent(model)}`, audio: btoa(raw), contentType: 'audio/wav' });
  const problem = api.problemIn(answer.text);
  if (problem) throw new Error(problem);
  return (JSON.parse(answer.text) as { text: string }).text.trim();
}

function playSound(url: string, signal: AbortSignal): Promise<void> {
  const audio = new Audio(url);
  const { promise, resolve, reject } = Promise.withResolvers<void>();
  audio.onended = () => resolve();
  audio.onerror = () => reject(new Error('The voice gave a sound that cannot be played.'));
  audio.play().catch(reject);
  signal.addEventListener('abort', () => { audio.onerror = null; audio.pause(); resolve(); });
  return promise;
}

export type Hands = 'off' | 'starting' | 'listening' | 'hearing';

/** Reading aloud and hands free, for a chat. `onHeard` gets what the person said. */
export function useTalk({ stt, tts, onHeard, onError }: { stt: string; tts: string; onHeard: (text: string) => void; onError: (text: string) => void }) {
  const [reading, setReading] = useState(false);
  const [speaking, setSpeaking] = useState(false);
  const [hands, setHands] = useState<Hands>('off');
  const [voice, setVoice] = useState(() => localStorage.getItem('voice') ?? '');
  useEffect(() => localStorage.setItem('voice', voice), [voice]);
  const now = useRef({ stt, tts, voice, reading, onHeard, onError });
  now.current = { stt, tts, voice, reading, onHeard, onError };

  const silent = useRef(false);
  const said = useRef(0);
  const [{ speaker, reader }] = useState(() => {
    const made = new Speaker(async (input) => {
      const { tts: model, voice: by } = now.current;
      const a = await api.ask({ path: '/audio/speech', json: { model, input, ...(by && { voice: by }) } });
      if (!a.base64) throw new Error(api.problemIn(a.text) || 'The voice gave no sound.');
      return `data:${a.contentType};base64,${a.base64}`;
    }, playSound, (e) => now.current.onError(api.errorText(e)));
    return {
      speaker: made,
      reader: new Reader((s) => {
        if (!now.current.reading || silent.current) return;
        made.say(s);
        setSpeaking(true);
        const turn = ++said.current;
        void made.quiet().then(() => { if (turn === said.current) setSpeaking(false); });
      }),
    };
  });
  /** Silent at once, also for the rest of this answer. */
  const hush = useCallback(() => { silent.current = true; said.current += 1; speaker.stop(); setSpeaking(false); }, [speaker]);
  /** A new answer: what is still being said of the old one ends. */
  const begin = useCallback(() => { hush(); reader.reset(); silent.current = false; }, [hush, reader]);

  const mic = useRef<MicVAD | null>(null);
  // Turning it off while it is starting must win.
  const wanted = useRef(false);
  const release = useCallback(() => {
    wanted.current = false;
    const old = mic.current;
    mic.current = null;
    setHands('off');
    void old?.destroy().catch(() => {});
  }, []);
  const listen = useCallback(async () => {
    if (wanted.current) return;
    wanted.current = true;
    now.current.onError('');
    setHands('starting');
    // One after another: what was said first comes first.
    let order: Promise<void> = Promise.resolve();
    try {
      const { MicVAD: Detector } = await import('@ricky0123/vad-web');
      const made = await Detector.new({
        model: 'v5', baseAssetPath: '/vad/', onnxWASMBasePath: '/vad/', startOnLoad: false, redemptionMs: 700, minSpeechMs: 250, preSpeechPadMs: 300,
        ortConfig: (ort) => { ort.env.logLevel = 'error'; ort.env.wasm.numThreads = 1; },
        onSpeechStart: () => setHands('hearing'),
        // Only real speech interrupts the voice, not a cough.
        onSpeechRealStart: hush,
        onVADMisfire: () => setHands('listening'),
        onSpeechEnd: (sound) => {
          setHands('listening');
          order = order.then(async () => {
            const words = await written(new Blob([wav(sound, 16000)]), now.current.stt);
            if (mic.current === made && /[\p{L}\p{N}]/u.test(words)) now.current.onHeard(words);
          }).catch((e) => now.current.onError(api.errorText(e)));
        },
      });
      if (!wanted.current) return void made.destroy();
      mic.current = made;
      await made.start();
      if (mic.current !== made) return void made.destroy();
      setHands('listening');
    } catch (e) {
      release();
      now.current.onError(e instanceof DOMException ? micProblem(e) : `Listening could not start: ${api.errorText(e)}`);
    }
  }, [release, hush]);
  useEffect(() => {
    // Nobody is listened to by a window that cannot be seen.
    const hidden = () => { if (document.hidden) release(); };
    document.addEventListener('visibilitychange', hidden);
    return () => { document.removeEventListener('visibilitychange', hidden); release(); hush(); };
  }, [release, hush]);

  return { reading, setReading: (on: boolean) => { setReading(on); if (!on) hush(); }, speaking, hush, begin, hands, listen, release, reader, voice, setVoice };
}
