// The book of the app, inside it: how the Hub works, what each kind of model and each tool does, and what to begin with.
// What to use for what is also in docs/recommendations.md: change both.
import { Bot, Check, Download, Lightbulb, LifeBuoy, Link2, Wrench } from 'lucide-react';
import type { LucideIcon } from 'lucide-react';
import { useEffect, useState } from 'react';
import type { ReactNode } from 'react';
import * as api from '../api.ts';
import { ABILITY_ICONS } from '../icons.tsx';
import { can, choices, inUse, SERVICE_LABELS } from '../logic.ts';
import { Sections } from '../Sections.tsx';
import { useHub } from '../state.tsx';
import type { Service } from '../types.ts';
import { Button, Card, cx, Link, Screen } from '../ui.tsx';
import { saysOf, useDownload, useWork, work } from '../working.ts';

/** `from`: ids of presets, or a name when it is no provider of its own. */
/** `get`: what the Hub can download by itself. */
interface Pick { need: string; name: string; get?: string; why?: string; size?: string; from: string[]; best?: boolean }
interface Chapter { id: Service; what: string; when: string; here: Pick[]; online: Pick[]; tips: string[] }

const CHAPTERS: Chapter[] = [
  {
    id: 'chat',
    what: 'Reads what is written and answers. It writes, translates, explains, writes code, plays characters, and decides when to use a tool.',
    when: 'Nearly every program needs one. If you set up only one thing, set up this.',
    here: [
      { need: 'Small card, or a quick answer', name: 'qwen3.5:4b', get: 'ollama-local/qwen3.5:4b', why: 'Good for its size. Sees pictures and uses tools.', size: '3.3 GB', from: ['ollama-local'], best: true },
      { need: 'Card with 12 GB or more', name: 'qwen3.5:9b', get: 'ollama-local/qwen3.5:9b', why: 'Clearly better answers. Sees pictures and uses tools.', size: '6.6 GB', from: ['ollama-local'], best: true },
      { need: 'Another character, by Google', name: 'gemma4:e4b', get: 'ollama-local/gemma4:e4b', why: 'Bigger: gemma4:12b (8 GB).', size: '6.6 GB', from: ['ollama-local'] },
      { need: 'Weak computer', name: 'qwen3.5:2b', get: 'ollama-local/qwen3.5:2b', size: '2.7 GB', from: ['ollama-local'] },
    ],
    online: [
      { need: 'Hard questions, long work', name: 'The large models of Anthropic, OpenAI and Google', from: ['openrouter', 'anthropic', 'openai'], best: true },
      { need: 'Every day, many requests, little money', name: 'DeepSeek Flash, Qwen A3B, Xiaomi MiMo Flash', from: ['openrouter', 'deepseek'] },
      { need: 'The shortest wait', name: 'What Groq and Cerebras host', from: ['groq', 'cerebras'] },
    ],
    tips: [
      'To use tools, the model must be able to call them. The ones above can.',
      'For more, open Ollama or LM Studio under Providers and press Get models: it looks on Hugging Face and shows what fits your graphics card.',
      'With scores, on the same page, compares models: how much each knows and how freely it answers. Uncensored means that it refuses less, not that it knows more: look at both columns.',
      'A model that thinks first is better at hard questions and slower at simple ones.',
      'How much it can keep in mind is its context. A bigger one takes more memory of the card.',
    ],
  },
  {
    id: 'vision',
    what: 'Looks at a picture or a screenshot and tells what is in it, reads the text on it, or answers a question about it.',
    when: 'When you send pictures in a chat, or a program should see the screen. When the model for Chat sees too, you need nothing else.',
    here: [
      { need: 'One model for chat and pictures', name: 'qwen3.5:4b', get: 'ollama-local/qwen3.5:4b', why: 'Only one model stays in the memory.', size: '3.3 GB', from: ['ollama-local'], best: true },
      { need: 'The same, card with 12 GB or more', name: 'qwen3.5:9b', get: 'ollama-local/qwen3.5:9b', size: '6.6 GB', from: ['ollama-local'] },
      { need: 'Another opinion', name: 'gemma4:e4b', get: 'ollama-local/gemma4:e4b', size: '6.6 GB', from: ['ollama-local'] },
    ],
    online: [{ need: 'Small text, tables, difficult pictures', name: 'Gemini Flash, or the large models of Anthropic and OpenAI', from: ['openrouter', 'gemini'], best: true }],
    tips: ['A request with a picture goes to this model by itself, also when a program asks for Chat.', 'With a model of a provider online, the picture leaves your computer.'],
  },
  {
    id: 'images',
    what: 'Makes a picture from words. Many can also change a picture: another background, other clothes, another style.',
    when: 'For drawings, characters, posters and photos. In the Playground, under Pictures or in the chat, just say what you want to see.',
    here: [
      { need: 'Quick, new pictures and changes', name: 'FLUX.2 Klein 4B', get: 'comfyui/flux2-klein-4b', why: 'Four steps. Takes several pictures at once.', size: '16 GB', from: ['comfyui'], best: true },
      { need: 'Photos and people', name: 'Z-Image Turbo', get: 'comfyui/z-image-turbo', why: 'Also text in the picture. Only new pictures.', size: '14.6 GB', from: ['comfyui'] },
      { need: 'Posters and long texts', name: 'Qwen Image 2.1 Turbo', get: 'comfyui/qwen-image-2.1-turbo', size: '17.3 GB', from: ['comfyui'] },
      { need: 'Exact changes, the same person stays the same', name: 'Qwen Image Edit 2511', get: 'comfyui/qwen-image-edit-2511', why: 'Big and slower.', size: '31 GB', from: ['comfyui'] },
    ],
    online: [
      { need: 'Quick drafts', name: 'FLUX Klein', from: ['openrouter', 'deepinfra'] },
      { need: 'The best quality', name: 'GPT Image, Gemini image models, Seedream, FLUX', from: ['openrouter', 'openai'], best: true },
    ],
    tips: [
      'Pictures and videos are kept in sessions, on the left. New session begins an empty one; a video can start from any picture of the same session. The right button on a picture or a video opens it, shows its folder or deletes it, also from ComfyUI. Deleting a session or a chat deletes all that was made in it.',
      'All you have made is in the Library: Folders shows it by chat and session, Gallery as one wall. Press a picture to enlarge it, and go through them with the arrow keys.',
      'Playground, Pictures: press New for a new picture, or choose one you made or uploaded and say what should change. What was just made is chosen by itself, so you go on from it.',
      'Write as you talk, in your own language and with typos: “Write my prompt better first” lets your chat model correct it before the picture is made. Under the picture you can read what it wrote.',
      'A LoRA teaches a model a style or a character. New ones are under Providers, ComfyUI, Get LoRAs. Many need a sign-in to Civitai: Providers, LoRAs. Press a card there to read what its maker allows.',
      'Settings, on the right in the Playground: the shape, how many, the LoRAs and more. Only what your model takes is shown, and it is remembered. In a chat the same bar sets what the chat makes; Auto leaves it to the chat. It also chooses LoRAs that fit, for changes to a picture too.',
      'Let the AI choose, in the same bar: your chat model knows which models and LoRAs you have and what they do, takes those that fit what you ask for, and writes their trigger words. What you set yourself stays, and your switches do not move: what it chose has the mark AI, and stands under each picture.',
      'The wand under the message writes the prompt for you, in English when it is for a picture or a video. Read it, change it, and send it. Press again to get your own words back.',
      'Turn a LoRA on there and the next picture is made with it. Its trigger words open with the little arrow beside it: press those you want. What is on under Providers stays as it is.',
      'A seed is the number a picture grows from. Press it under a picture you like: the same seed with the same words gives the same picture, so you can change one thing at a time.',
      'Text to Image, Image Edit, Upscale, ControlNet: Providers, ComfyUI, Get workflows. Choose what it does, press Look and set up, and the Hub shows and gets the files it needs.',
      'Video packs, on the same page, are a video model with LoRAs that go with it: camera moves, effects and styles. Look inside, take away what you do not want, and press once.',
      'Delete, beside a model under Models, removes its files from your disk, with the LoRAs, the text encoder and the VAE that only it uses. You see the whole list first. One LoRA is deleted with the bin beside it, under LoRAs.',
      'You have a LoRA of your own? Providers, ComfyUI, LoRAs: press Add a LoRA under the model it is for and choose the file. In the Playground the same button is in the settings on the right.',
      'The sizes are all files together, on the disk. Not all of it is on the card at the same time.', 'The Hub starts ComfyUI by itself and closes it when nobody has used it for a while, or when the last program that used it closes.'],
  },
  {
    id: 'tts',
    what: 'Reads a text aloud.',
    when: 'To have answers read to you, to talk hands free, or to give a character of a game or a companion a voice.',
    here: [
      { need: 'Natural and simple', name: 'Kokoro', get: 'kokoro/kokoro-82m', why: 'English, Spanish, French, Italian, Portuguese, Hindi, Japanese, Chinese.', size: '0.35 GB', from: ['kokoro'], best: true },
      { need: 'One voice in every language', name: 'Supertonic', get: 'supertonic/supertonic-3', why: '31 languages, Bulgarian too.', size: '0.4 GB', from: ['supertonic'], best: true },
      { need: 'Characters', name: 'Kitten', get: 'kitten/kitten-tts-2-mini', why: '73 voices in 16 languages: a grandmother, an officer, a blues singer, a sports announcer.', size: '0.15 GB', from: ['kitten'] },
      { need: 'A copy of your own voice', name: 'MOSS', get: 'moss/moss-tts-nano', why: 'The only one here that learns a voice, from 5 to 20 seconds of recording. 20 languages. Slower than the others.', size: '0.75 GB', from: ['moss'] },
      { need: 'Comes with the Hub', name: 'Pocket TTS', get: 'pocket/pocket-tts', why: 'Speaks when another voice fails. 23 voices in English, French, German, Portuguese, Italian, Spanish and Dutch. Quick on the processor. Its page lists every voice: listen at once, tick some or all, download, delete.', size: '0.25 GB a language', from: ['pocket'] },
      { need: 'Many languages, very light', name: 'Piper', why: 'Bulgarian too. Sounds simpler. Steps in for what Pocket TTS does not speak.', size: '60 MB a voice', from: ['piper'] },
    ],
    online: [
      { need: 'Feeling and expression', name: 'ElevenLabs', from: ['elevenlabs'], best: true },
      { need: 'Free, over 300 voices', name: 'Edge voices', why: 'Unofficial: Microsoft can close them at any time.', from: ['edge'] },
    ],
    tips: ['A program can show the voices of all your voice models by language, so you pick a language and not a maker.', 'The Hub sees in which language a text is and takes a voice that speaks it. Under Voice you choose whose voice each language gets.', 'All of those on this computer work without a graphics card. With an NVIDIA card choose CUDA on their page: Supertonic, Kokoro and Kitten get quicker, for about 1 GB of the card. MOSS and Piper do not need it.', 'To copy a voice: Providers, MOSS, Your own voices. Only yours, or of a person who has agreed.'],
  },
  {
    id: 'stt',
    what: 'Understands speech and writes it down.',
    when: 'For dictating, for talking hands free, and for turning a recording into text.',
    here: [
      { need: 'Every language', name: 'Whisper', get: 'whisper/whisper-large-v3-turbo', why: 'Nearly 100 languages, on any graphics card, with less than 1 GB of it.', size: '0.6 GB', from: ['whisper'], best: true },
      { need: 'Without a graphics card', name: 'Parakeet', get: 'parakeet/parakeet-tdt-0.6b-v3', why: '25 European languages. Quick on the processor too.', size: '0.66 GB', from: ['parakeet'] },
      { need: 'The lightest', name: 'Cohere Nano', get: 'cohere-nano/cohere-transcribe-2.0-nano', why: '14 languages, Chinese, Japanese and Korean among them. Not Russian or Turkish.', size: '0.55 GB', from: ['cohere-nano'] },
    ],
    online: [{ need: 'Quick, without a strong computer', name: 'Whisper Large Turbo', from: ['groq', 'openrouter'], best: true }],
    tips: ['Whisper and Cohere Nano are surer when you tell them the language, on their page.', 'Automatic, on the page of each, uses the processor while the card makes a picture. Without it a model stays where you put it.', 'With the ones on this computer no recording leaves it.'],
  },
  {
    id: 'decision',
    what: 'Writes no text. It gets a situation and questions with allowed answers, and says how likely each answer is, in a fraction of a second.',
    when: 'For programs that choose often: which mood, which animation, is a tool needed, is this worth remembering. For chatting you do not need it.',
    here: [
      { need: 'Every computer', name: 'tev1:0.8b-q8_0', get: 'ollama-local/tev1:0.8b-q8_0', why: 'Very quick. Needs Ollama 0.35 or newer.', size: '0.8 GB', from: ['ollama-local'], best: true },
      { need: 'More exact', name: 'tev1', get: 'ollama-local/tev1:latest', size: '4.6 GB', from: ['ollama-local'] },
    ],
    online: [{ need: 'Without a model on this computer', name: 'TypeSafe Jev, Perplexity Decider, NVIDIA Nemotron Decision', from: ['openrouter', 'typesafe'], best: true }],
    tips: ['It stays in the memory beside the chat model, so take a small one.'],
  },
  {
    id: 'embeddings',
    what: 'Turns a text into numbers that stand for its meaning, so that a program finds what is related, also with other words or in another language.',
    when: 'For the memory of a companion, and for searching in documents. The program that uses it says so.',
    here: [
      { need: 'Small, many languages', name: 'embeddinggemma:300m', get: 'ollama-local/embeddinggemma:300m', why: 'Trained on more than 100 languages.', size: '0.6 GB', from: ['ollama-local'], best: true },
      { need: 'Longer texts', name: 'bge-m3', get: 'ollama-local/bge-m3:latest', size: '1.2 GB', from: ['ollama-local'] },
      { need: 'Others to compare', name: 'qwen3-embedding:0.6b', get: 'ollama-local/qwen3-embedding:0.6b', size: '0.6 GB', from: ['ollama-local'] },
      { need: 'The smallest', name: 'embeddinggemma-2:270m', get: 'ollama-local/embeddinggemma-2:270m', why: 'The newer one by Google, for text.', size: '0.3 GB', from: ['ollama-local'] },
    ],
    online: [{ need: 'Without a model on this computer', name: 'Qwen3 Embedding, BGE-M3', from: ['openrouter', 'deepinfra'], best: true }],
    tips: ['Choose once and stay with it. The numbers of two models cannot be compared: after a change, a program has to make all of them again.'],
  },
  {
    id: 'rerank',
    what: 'Gets a question and a list of texts that were found, and puts the most useful ones first.',
    when: 'After a search by meaning, when there are many results. Most people do not need it.',
    here: [],
    online: [{ need: 'Many languages', name: 'Cohere Rerank, Qwen3 Reranker', from: ['cohere', 'openrouter'], best: true }],
    tips: ['Set up Embeddings first: this only improves what they find.'],
  },
  {
    id: 'video',
    what: 'Makes a short video from words or from a picture.',
    when: 'For a few seconds of movement. It is the heaviest thing a computer can be asked for.',
    here: [
      { need: 'The best, from a picture', name: 'Wan 2.2 14B, from a picture', get: 'comfyui/wan2.2-14b-i2v', why: 'Five seconds. Most video LoRAs are for it.', size: '38 GB', from: ['comfyui'] },
      { need: 'The best, from words', name: 'Wan 2.2 14B, from words', get: 'comfyui/wan2.2-14b-t2v', why: 'Five seconds.', size: '38 GB', from: ['comfyui'] },
      { need: 'Small card', name: 'Wan 2.1 1.3B', get: 'comfyui/wan2.1-1.3b', why: 'Simple videos from words.', size: '9.8 GB', from: ['comfyui'] },
      { need: 'From words or from a picture', name: 'Wan 2.2 5B', get: 'comfyui/wan2.2-5b', why: 'A few seconds of video take minutes. Best with 12 GB or more on the card.', size: '18 GB', from: ['comfyui'], best: true },
    ],
    online: [{ need: 'Better quality, no waiting for your card', name: 'The video models of OpenRouter', why: 'One video can cost a few dollars. The chat asks every time.', from: ['openrouter'], best: true }],
    tips: ['Quick clip, on the right, makes a small video of two seconds from a picture: a wave, a smile, a heart with the hands. With Wan 2.2 14B and its LoRAs for four steps it takes under a minute on a good card. Programs can ask for the same.', 'Under your choice you see what will be made and how long it took the last time. Custom lets you set everything. A warning says when it is more than the model was made for.', 'More kinds, such as LTX, or from a first to a last picture: Providers, ComfyUI, Get workflows. The tabs there are Text to Video, Image to Video and more. One press gets all the files.', 'Playground, Video: choose a picture and say what should happen in it. That works better than words alone.', 'Choose a video, and the new one goes on from its last moment.', 'Only the models on this computer start from a picture here.'],
  },
];

const TOOLS: [string, string, string][] = [
  ['Web search', 'Searches the internet and reads pages, so that the model knows what is new. Free, no account.', 'Install this one first. What is searched for is sent to Exa.'],
  ['Calendar', 'Says what is in your calendar, what comes next and when you are free.', 'It only reads. Its Settings say where Google Calendar has the secret address it needs.'],
  ['News', 'The headlines of today with their source and link, and what people search for.', 'For one special event the web search is better. Your own feeds go in its Settings.'],
  ['Files', 'Reads and writes files on your computer.', 'Give it only the folders it needs, in its Settings.'],
  ['Browser', 'Opens pages in a browser of its own, clicks and fills in forms.', 'For pages that have to be used, not only read. It has none of your sign-ins.'],
  ['ComfyUI', 'Works inside your ComfyUI: nodes and workflows.', 'You do not need it for pictures: the chat makes them without it.'],
];

const P = ({ children }: { children: ReactNode }) => <p className="max-w-[90ch] leading-relaxed">{children}</p>;
const List = ({ children }: { children: ReactNode }) => <ul className="flex max-w-[90ch] list-disc flex-col gap-1.5 pl-5 leading-relaxed">{children}</ul>;
const Step = ({ n, title, children, side }: { n: number; title: string; children: ReactNode; side?: ReactNode }) => (
  <li className="flex items-start gap-4 border-t border-line py-4 first:border-0 first:pt-0 last:pb-0">
    <span aria-hidden className="grid size-7 shrink-0 place-items-center rounded-full bg-accent-soft font-semibold text-accent">{n}</span>
    <div className="min-w-0 flex-1"><p className="font-medium">{title}</p><p className="mt-0.5 max-w-[80ch] text-muted">{children}</p></div>
    {side}
  </li>
);

function How() {
  const { go, base } = useHub();
  return (
    <div className="flex flex-col gap-5">
      <Card title="In one minute">
        <div className="flex flex-col gap-3">
          <P>Omni AI Hub stands between your programs and the models. You set up your models once, here. Every program then asks the Hub, and the Hub passes the question to the right model, on your computer or online.</P>
          <div className="my-1 grid grid-cols-[1fr_auto_1fr_auto_1fr] items-center gap-3 text-center">
            {[['Your programs', 'Games, companions, editors, your own'], ['Omni AI Hub', 'One address, one place to choose'], ['The models', 'Ollama, LM Studio, ComfyUI, OpenRouter…']].map(([name, about], i) => [
              i > 0 && <span key={`${name}-`} aria-hidden className="text-muted">→</span>,
              <div key={name} className={cx('h-full rounded-xl border p-3', i === 1 ? 'border-accent bg-accent-soft' : 'border-line bg-raised')}><p className="font-semibold">{name}</p><p className="text-[13px] text-muted">{about}</p></div>,
            ])}
          </div>
          <P>So you change a model in one place and every program uses the new one. Your keys stay here, and no program sees them.</P>
        </div>
      </Card>
      <Card title="How to begin">
        <ol>
          <Step n={1} title="Add a provider" side={<Button onClick={() => go('providers')}>Open Providers</Button>}>A provider is where models come from: a program on your computer, such as Ollama, or a service online, such as OpenRouter. One is enough to begin.</Step>
          <Step n={2} title="Choose who does what" side={<Button onClick={() => go('chat')}>Open Chat</Button>}>Under “Models in use” there is a page for each thing a model can do, with the models you turned on in Providers. The switch says whether the Playground and your programs see one. Press Use beside the one that is to answer. Under “If it fails” choose a second one, and it answers when the first does not. For voices that is Piper by itself, when you have it.</Step>
          <Step n={3} title="Try it" side={<Button onClick={() => go('play')}>Open the Playground</Button>}>Talk to it, let it make a picture, or have it read aloud, without any other program.</Step>
          <Step n={4} title="Connect your programs" side={<Button onClick={() => go('connections')}>Open Connections</Button>}>A program that knows the Hub asks by itself, and you press Allow. Any other gets the address {base}/v1 and a key.</Step>
        </ol>
      </Card>
      <Card title="On this computer, or online?">
        <div className="grid grid-cols-2 gap-6">
          <div><p className="mb-2 font-medium">On this computer</p><List><li>Free, and works without internet.</li><li>What you write and say stays here.</li><li>How good and how quick depends on your graphics card.</li></List></div>
          <div><p className="mb-2 font-medium">Online</p><List><li>The strongest models, on any computer.</li><li>Paid by use. The Hub counts it under Usage &amp; Costs.</li><li>What you send goes to that provider.</li></List></div>
        </div>
        <p className="mt-4 max-w-[90ch] text-muted">You can mix them: a small model here for every day, and a large one online for hard questions.</p>
      </Card>
      <Card title="More than one computer" side={<Button onClick={() => go('providers')}>Open Providers</Button>}>
        <List>
          <li>Another computer at home can help: one model for Chat here, one for Vision there. Under Providers press “Another Ollama”, or LM Studio or ComfyUI, and enter its address. The card says what to turn on there.</li>
          <li>The Hub makes room, starts programs and downloads files only on this computer. The others are only asked.</li>
        </List>
      </Card>
      <Card title="Memory of the graphics card" side={<Button onClick={() => go('status')}>Open Hardware Usage</Button>}>
        <List>
          <li>A model needs about as much memory as its file is big, and somewhat more for long conversations. A file of 6.6 GB wants a card with about 8 GB free.</li>
          <li>When a new model does not fit, the Hub lets go of one that is not needed now. It never stops one that is answering.</li>
          <li>While ComfyUI makes a picture or a video, it gets the whole card: the models of Ollama and LM Studio leave, and are loaded again as soon as it is ready. Voices stay.</li>
          <li>Hardware Usage shows what is loaded and how much it takes. There you can unload it, and switch off that the Hub makes room by itself.</li>
        </List>
      </Card>
    </div>
  );
}

function From({ ids, ability }: { ids: string[]; ability: Service }) {
  const { all, presets, go } = useHub();
  return (
    <span className="flex flex-wrap justify-end gap-2">
      {ids.map((id) => {
        const preset = presets.find((p) => p.id === id);
        if (!preset) return null;
        return all.providers.some((p) => p.preset === id)
          ? <span key={id} className="inline-flex items-center gap-1 py-1 text-[13px] text-good"><Check size={14} aria-hidden />{preset.name} is added</span>
          : <button key={id} type="button" onClick={() => go('providers', ability, id)} className="rounded-lg border border-line bg-raised px-2.5 py-1 text-[13px] hover:border-accent">Add {preset.name}</button>;
      })}
    </span>
  );
}

/** Of a model the Hub can get: Download, how far it is, then Use. */
function Get({ id, ability, ready }: { id: string; ability: Service; ready: string | undefined }) {
  const { all, reload } = useHub();
  const key = `book/${id}`;
  const now = useWork(key);
  // The voices are known by their engine, the others by their name.
  const [engine = '', name = ''] = [id.slice(0, id.indexOf('/')), id.slice(id.indexOf('/') + 1)];
  const d = useDownload(engine === 'ollama-local' ? id : engine === 'comfyui' ? `comfy/${name}` : `speech/${engine}`);
  const says = saysOf(d, now);
  const uses = inUse(all.uses, ability);
  if (says) return <span className="flex items-center justify-end gap-2 text-[13px] text-muted tabular-nums">{says}{d?.state === 'now' && d.can_stop && <Button look="quiet" className="!px-1.5 !py-0" onClick={() => void api.downloadStop(d.id)}>Stop</Button>}</span>;
  if (ready && uses[0] === ready) return <span className="inline-flex items-center justify-end gap-1 text-[13px] text-good"><Check size={14} aria-hidden />In use</span>;
  if (ready) return <Button onClick={() => void work(key, () => api.useModel(ability, [ready, ...uses.slice(1).filter((u) => u !== ready)]).then(reload))}>Use</Button>;
  return <span className="flex flex-col items-end gap-1"><Button onClick={() => void work(key, () => api.modelGet(id).then(reload))}><Download size={14} aria-hidden />Download</Button>
    {now.error && <span role="alert" className="max-w-56 text-right text-[12px] text-bad">{now.error}</span>}</span>;
}

/** What is on already and not among the suggestions: nobody should download a second one because of this book. */
function Yours({ picks, ability }: { picks: Pick[]; ability: Service }) {
  const { all, reload } = useHub();
  const [ready, setReady] = useState<Record<string, string> | null>(null);
  useEffect(() => { void api.modelsReady(picks.flatMap((p) => p.get ?? [])).then(setReady, () => setReady({})); }, [picks, all]);
  const named = Object.values(ready ?? {});
  const uses = inUse(all.uses, ability);
  const mine = choices(all.providers, []).filter((m) => can(m.services, ability) && !named.includes(m.id));
  if (!ready || !mine.length) return null;
  const most = 8;
  return (
    <Card title="You also have">
      <p className="-mt-2 mb-2 text-muted">They are set up already. You need no other one.</p>
      <ul className="divide-y divide-line">
        {mine.slice(0, most).map((m) => (
          <li key={m.id} className="grid grid-cols-[minmax(0,1fr)_170px] items-center gap-4 py-3">
            <span className="min-w-0"><b className="font-semibold break-words select-text">{m.label}</b><span className="ml-2 text-[13px] text-muted">{m.group}</span></span>
            <span className="text-right">{uses[0] === m.id ? <span className="inline-flex items-center gap-1 text-[13px] text-good"><Check size={14} aria-hidden />In use</span>
              : <Button onClick={() => void work(`book/${m.id}`, () => api.useModel(ability, [m.id, ...uses.slice(1).filter((u) => u !== m.id)]).then(reload))}>Use</Button>}</span>
          </li>
        ))}
      </ul>
      {mine.length > most && <p className="mt-2 text-muted">And {mine.length - most} more: press Choose the model.</p>}
    </Card>
  );
}

function Picks({ title, about, picks, ability }: { title: string; about: string; picks: Pick[]; ability: Service }) {
  const { all } = useHub();
  const [ready, setReady] = useState<Record<string, string>>({});
  useEffect(() => { void api.modelsReady(picks.flatMap((p) => p.get ?? [])).then(setReady, () => {}); }, [picks, all]);
  if (!picks.length) return null;
  return (
    <Card title={title}>
      <p className="-mt-2 mb-2 text-muted">{about}</p>
      <ul className="divide-y divide-line">
        {picks.map((p) => (
          <li key={p.name} className="grid grid-cols-[minmax(0,1fr)_minmax(0,1.5fr)_170px] items-center gap-4 py-3">
            <span className="text-muted">{p.need}</span>
            <span className="min-w-0">
              <b className="font-semibold break-words select-text">{p.name}</b>
              {p.best && <span className="ml-2 inline-block whitespace-nowrap rounded-full bg-accent-soft px-2 py-0.5 text-[11px] font-semibold text-accent">Start here</span>}
              {(p.size || p.why) && <span className="mt-0.5 block text-[13px] text-muted">{[p.size, p.why].filter(Boolean).join(' · ')}</span>}
            </span>
            <span className="text-right">{p.get ? <Get id={p.get} ability={ability} ready={ready[p.get]} /> : <From ids={p.from} ability={ability} />}</span>
          </li>
        ))}
      </ul>
    </Card>
  );
}

let lastOpen: Service = 'chat';

function Models() {
  const { all, go } = useHub();
  const [open, setOpen] = useState<Service>(lastOpen);
  const c = CHAPTERS.find((x) => x.id === open)!;
  const chosen = inUse(all.uses, open)[0];
  const now = choices(all.providers, []).some((x) => x.id === chosen && can(x.services, open)) ? chosen : undefined;
  return (
    <div className="grid grid-cols-[180px_minmax(0,1fr)] items-start gap-6">
      <nav aria-label="Kinds of models" className="sticky top-16 flex flex-col gap-0.5">
        {CHAPTERS.map(({ id }) => {
          const Icon: LucideIcon = ABILITY_ICONS[id];
          return (
            <button key={id} type="button" aria-current={id === open ? 'true' : undefined} onClick={() => { lastOpen = id; setOpen(id); }}
              className={cx('flex items-center gap-2.5 rounded-lg px-3 py-2 text-left', id === open ? 'bg-accent-soft text-accent' : 'hover:bg-raised')}><Icon size={16} aria-hidden />{SERVICE_LABELS[id]}</button>
          );
        })}
      </nav>
      <div className="flex min-w-0 flex-col gap-5">
        <Card title={SERVICE_LABELS[open]} side={<Button look="main" onClick={() => go(open)}>Choose the model</Button>}>
          <div className="flex flex-col gap-3">
            <P>{c.what}</P>
            <P><b className="font-semibold">Do I need it? </b>{c.when}</P>
            <p className="text-muted">In use now: <span className={cx('select-text', now && 'text-ink')}>{now ?? 'nothing chosen'}</span></p>
          </div>
        </Card>
        <Yours key={open} picks={c.here} ability={open} />
        <Picks title="On this computer" about="Free and private. The size is what is downloaded. Those for Ollama need Ollama running, and those for pictures your ComfyUI." picks={c.here} ability={open} />
        <Picks title="Online" about="No strong computer needed. Take the newest version of each family." picks={c.online} ability={open} />
        {!c.here.length && <p className="text-muted">There is none for this computer yet: Ollama and LM Studio cannot do it.</p>}
        <Card title="Good to know"><List>
          {c.tips.map((t) => <li key={t}>{t}</li>)}
          {open === 'chat' && <li><b className="font-semibold">Who shortens long chats</b>, on the page Chat: when a chat gets too long, this model sums up its older part. Leave “The same as for Chat”, or take a small one such as qwen3:4b-instruct-2507-q4_K_M (2.5 GB, Ollama).</li>}
        </List></Card>
      </div>
    </div>
  );
}

function ToolsPart() {
  const { go } = useHub();
  return (
    <div className="flex flex-col gap-5">
      <Card title="What a tool is" side={<Button look="main" onClick={() => go('tools')}>Open Tools</Button>}>
        <div className="flex flex-col gap-3">
          <P>A model alone can only write. With a tool it can also do something: look on the internet, open a file, use a web page. You install a tool once, and the Playground and all of your programs can share it. In a chat you turn nothing on: the model looks for the tool it needs, and you are asked before it is used. When one is missing, such as Mail or Blender, it asks whether to install it.</P>
          <List>
            <li>In a chat turn it on under the message. A program may use it after you allow that under Connections, or switch it on in the settings of a program that has a page for the Hub.</li>
            <li>Before a tool is used you see what it wants to do: <b>Allow once</b>, <b>Always allow this one</b> or <b>No</b>.</li>
            <li>Under an answer from the news or a web search you see its <b>Sources</b>. The Hub takes them from the tool, so the model cannot make them up. Open one to check what the model wrote.</li>
            <li>Turn on only what you need now. With many tools a small model gets confused.</li>
            <li><b>Auto start</b> has a tool ready from the beginning, so the first use is quicker.</li>
          </List>
        </div>
      </Card>
      <Card title="Ready to install">
        <ul className="divide-y divide-line">
          {TOOLS.map(([name, what, tip]) => (
            <li key={name} className="grid grid-cols-[130px_minmax(0,1fr)_minmax(0,1fr)] gap-4 py-3"><b className="font-semibold">{name}</b><span>{what}</span><span className="text-muted">{tip}</span></li>
          ))}
        </ul>
        <p className="mt-3 text-muted">Any other MCP server can be added too, under Tools. Add only those you trust: a tool can do on this computer what you can do.</p>
      </Card>
    </div>
  );
}

function ProgramsPart() {
  const { go, base } = useHub();
  return (
    <div className="flex flex-col gap-5">
      <Card title="Programs that know the Hub" side={<Button look="main" onClick={() => go('connections')}>Open Connections</Button>}>
        <List>
          <li>They find the Hub and ask. You press Allow, and nothing is copied.</li>
          <li>All of them get the models you have in use here, so you choose once. Their voice and settings stay their own. To give each its own models, turn off “One choice for all programs” under Connections.</li>
          <li>When two ask at the same time, one waits for its turn. Active Tasks shows who waits.</li>
          <li>It can ask for a model or a tool that is missing. You are asked before anything is downloaded, unless you allowed that program once and for all.</li>
          <li>Using the Hub is a choice: a program can also keep its own models.</li>
        </List>
      </Card>
      <Card title="Every other program">
        <div className="flex flex-col gap-3">
          <P>If it lets you enter an “OpenAI compatible” address, it works. Make a key under Connections, “Programs with a key”, and enter:</P>
          <dl className="grid max-w-xl grid-cols-[120px_1fr] gap-y-1.5"><dt className="text-muted">Address</dt><dd className="font-mono select-text">{base}/v1</dd><dt className="text-muted">Key</dt><dd>the one you made</dd><dt className="text-muted">Model</dt><dd>empty, or <code className="font-mono">chat</code>: the one you have chosen here answers</dd></dl>
          <P>For a key you can set which models it may use and how much it may spend in a month.</P>
        </div>
      </Card>
      <Card title="You write programs?"><P>Everything the Hub can do for yours is in one guide: <Link url="https://github.com/spasimirkirov/omni-ai-hub/blob/main/docs/connect.md">Using Omni AI Hub from your program</Link></P></Card>
    </div>
  );
}

const HELP: [string, ReactNode][] = [
  ['Nothing answers', 'Look at the page of that ability: is a model in use? Then press Try it. The message says what the provider answered.'],
  ['The first answer is slow', 'The model is being loaded into the memory. The next answers are quick. Hardware Usage shows when it is ready.'],
  ['Every answer is slow', 'The model is probably too big for the card and a part of it works in the memory of the computer. Take a smaller one, or a smaller context.'],
  ['It forgets the beginning of a long chat', 'The chat is longer than the model can keep in mind. Type /compact in the Playground: the older part is summed up.'],
  ['The chat changes the wrong picture, or changes one when I want a new one', 'Beside the message it says what it works on. Press it and choose another picture, or New. A model that only changes pictures, such as Qwen Image Edit, always gets the one that stands there.'],
  ['A picture is not what I asked for', 'Under Playground, Pictures open “The prompt it got”. If your chat model changed your wish, turn off “Write my prompt better first”, or say it in shorter sentences.'],
  ['A workflow says it needs a picture', 'It works on one. In the Playground choose a picture under the big one, or press Upload. When it needs two, press + on the second.'],
  ['A picture or a video was not made', 'The reason stands in red under the call, whatever the model says of it. When it is not clear, the model can search the web for it, if Web search is on under Tools, and tells you what to do.'],
  ['A workflow needs nodes I do not have', 'They are small programs made by others, so the Hub does not install them. The Hub gets the other files and puts the workflow in ComfyUI. Open it there, press Manager, Install missing custom nodes, then take it under UI workflows.'],
  ['It says it cannot search or open files', 'Turn on the tool under the message. If it still does not use it, the model cannot call tools: take one from this book.'],
  ['The voice has the wrong accent', 'The voice does not speak that language. Under Voice choose whose voice each language gets.'],
  ['The Edge voices closed the connection', 'Microsoft does that at times. The Hub tries five times by itself. Try again in a minute, or take another voice.'],
  ['A LoRA cannot be downloaded', 'Its maker wants an account. Sign in to Civitai or Hugging Face under Providers, LoRAs. For Civitai tick “Stay connected” there, or the sign-in lasts an hour. On Hugging Face you may also have to agree to the terms on the page of the LoRA.'],
  ['Something takes too long', 'Active Tasks shows what is being made now, how far it is, for which program, and what waits for its turn. There you can stop it.'],
  ['A download does not go on', 'Downloads shows how far each one is and what went wrong. There you can stop it. Start it again from where you began it.'],
  ['The window is closed, but programs still work', 'The ✕ only hides the window. “Close Omni AI Hub” at the bottom left ends it.'],
];

const Help = () => (
  <Card>
    <dl className="divide-y divide-line">
      {HELP.map(([what, how]) => <div key={what} className="grid grid-cols-[minmax(0,1fr)_minmax(0,2fr)] gap-6 py-3.5 first:pt-0 last:pb-0"><dt className="font-medium">{what}</dt><dd className="text-muted">{how}</dd></div>)}
    </dl>
    <p className="mt-4">Something else? <Link url="https://github.com/spasimirkirov/omni-ai-hub/issues">Tell us on GitHub</Link></p>
  </Card>
);

export default function Handbook() {
  return (
    <Screen title="Handbook" about="How the Hub works, what each model and tool is for, and what to begin with.">
      <Sections label="Handbook" parts={[
        { id: 'how', title: 'How it works', icon: Lightbulb, body: <How /> },
        { id: 'models', title: 'Which model for what', icon: Bot, about: 'Suggestions to begin with, not test results. Try two or three in the Playground, in your own language.', body: <Models /> },
        { id: 'tools', title: 'Tools', icon: Wrench, body: <ToolsPart /> },
        { id: 'programs', title: 'Your programs', icon: Link2, body: <ProgramsPart /> },
        { id: 'help', title: 'If something does not work', icon: LifeBuoy, body: <Help /> },
      ]} />
    </Screen>
  );
}
