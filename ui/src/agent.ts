// One turn of a chat: ask the model, use the tools it wants, ask again, until it answers.
// No screen and no network here, so it can be tested; both come from outside.
import { addCalls, loopsAt } from './chat.ts';
import type { Call, Chunk } from './chat.ts';
import { contextError, plan, summaryRequest } from './context.ts';
import type { Message, Sizes } from './context.ts';
import type { Source } from './types.ts';

/** A tool as the model is told of it. */
export interface Tool { type: 'function'; function: { name: string; description: string; parameters: unknown } }
/** `made`: files that were made, by their paths. */
/** What a picture or a video was made with. `ai`: the part of it that the chat model chose. */
export interface With { film: boolean; model: string; loras: string[]; ai: { model: boolean; loras: string[] } }
export interface Result {
  text: string; failed?: boolean; made?: string[]; with?: With;
  /** What went wrong, for the user: shown under the call, whatever the model says of it. */
  trouble?: string;
  /** So many pictures the model should see, and the pictures themselves; those are not kept with the chat. */
  shown?: number; look?: string[];
  /** Where it comes from, for the user: a model can leave it out. */
  sources?: Source[];
}
export interface Used extends Call { result?: Result }
/** `unseen`: pictures for the tools, of a model that cannot look at them. */
export interface Question { role: 'user'; text: string; images?: string[]; unseen?: string[] }
export interface Answer { role: 'assistant'; text: string; thinking?: string; calls?: Used[]; error?: string; facts?: string;
  /** What the Hub did for it, for the user only. */
  steps?: { text: string; state: 'now' | 'done' | 'failed' | 'stopped'; took_ms: number }[];
}
export type Item = Question | Answer;
/** So many of the first messages are told by `text`. */
export interface Summary { count: number; text: string }
export interface Reply { status: number; raw: string; facts?: string }

export interface Turn {
  items: Item[];
  system: string;
  /** Asked before each question: tools that were found come later. */
  tools: () => Tool[];
  /** The model can look at pictures. */
  sees: boolean;
  /** `known` false: nobody says how much it reads, so the limit is only a guess. */
  sizes: Pick<Sizes, 'limit' | 'reserve'> & { known?: boolean };
  summary: Summary;
  ask: (messages: Message[], tools: Tool[], onChunk: (c: Chunk) => void, noThinking: boolean) => Promise<Reply>;
  /** The old part of the talk in a few words; '' when that did not work. */
  sumUp: (messages: Message[]) => Promise<string>;
  use: (call: Call, input: Record<string, unknown>) => Promise<Result>;
  onChange: (items: Item[], summary: Summary) => void;
  /** How much of what the model can read is taken, about, in tokens. */
  onSize?: (used: number, limit: number) => void;
  stopped: () => boolean;
  /** Ends the answer that is being written: the model says the same over and over. */
  enough?: () => void;
}

/** Questions to the model in one turn: a small one may go round and round. */
const ROUNDS = 15;
/** So often a model that ended without a word or a tool is told to go on. */
const NUDGES = 2;
const GO_ON = '[Your last answer was empty: nothing was done and the user saw nothing. Do now what is needed: call the tool, or answer in words.]';
/** The longest result of a tool a model gets. */
const LONGEST = 24_000;

/** What the model is sent. Grows only at the end, so a summary of the first ones stays true. */
export function toMessages(items: Item[], sees = true): Message[] {
  const pictures = (text: string, urls: string[] | undefined): Message['content'] => (sees && urls?.length ? [{ type: 'text', text }, ...urls.map((url) => ({ type: 'image_url' as const, image_url: { url } }))] : text);
  const out: Message[] = [];
  for (const item of items) {
    if (item.role === 'user') {
      out.push({ role: 'user', content: pictures(item.text, item.images) });
    } else if (item.calls?.length) {
      out.push({ role: 'assistant', content: item.text, tool_calls: item.calls.map((c) => ({ id: c.id, type: 'function', function: { name: c.name, arguments: c.args || '{}' } })) });
      for (const c of item.calls) out.push({ role: 'tool', tool_call_id: c.id, content: (c.result?.text ?? 'The user stopped this.').slice(0, LONGEST) });
      // The result of a tool can only be text, so its pictures come right after. The message is there
      // also without them: the count of messages must not change when a chat is opened again.
      const shown = item.calls.flatMap((c) => c.result?.look ?? []);
      if (item.calls.some((c) => c.result?.shown)) out.push({ role: 'user', content: pictures(shown.length && sees ? '[Pictures from the tools]' : '[The tools gave pictures. The user sees them, you do not.]', shown) });
    } else if (item.text) out.push({ role: 'assistant', content: item.text });
  }
  return out;
}

function input(call: Call): Record<string, unknown> | null {
  if (!call.args.trim()) return {};
  try {
    const read: unknown = JSON.parse(call.args);
    return read && typeof read === 'object' && !Array.isArray(read) ? (read as Record<string, unknown>) : null;
  } catch { return null; }
}

export async function turn(o: Turn): Promise<Item[]> {
  let { items, summary } = o;
  let noTools = false;
  let limit = o.sizes.limit;
  let again = 0;
  let empty = 0;
  /** Calls that failed in this turn: small models ask for the very same again and again. */
  const failed = new Set<string>();
  const show = () => o.onChange(items, summary);
  const change = (f: (a: Answer) => Answer) => { items = [...items.slice(0, -1), f(items.at(-1) as Answer)]; show(); };
  for (let round = 0; round < ROUNDS && !o.stopped(); round++) {
    const all = toMessages(items, o.sees);
    const tools = noTools ? [] : o.tools();
    const fixed = Math.ceil((o.system.length + summary.text.length + JSON.stringify(tools).length) / 3.5);
    const fits = plan(all.slice(summary.count), { limit, reserve: Math.min(o.sizes.reserve, Math.floor(limit / 3)), fixed, scale: 1.1 });
    o.onSize?.(fits.used, limit);
    items = [...items, { role: 'assistant', text: '' }];
    show();
    if (fits.summarize) {
      const text = await o.sumUp(summaryRequest(all.slice(summary.count, summary.count + fits.summarize), summary.text, Math.floor(limit / 2)));
      if (o.stopped()) break;
      // When it could not be summed up, the old part is still left out: otherwise nothing could be asked any more.
      summary = { count: summary.count + fits.summarize, text: text || summary.text };
    }
    // When nobody says how much it reads, the model decides itself.
    if (fits.tooLong && (o.sizes.known !== false || again > 0)) {
      const n = (tokens: number) => tokens.toLocaleString('en-US');
      change((a) => ({ ...a, error: `The Hub did not send this: with your message, the instructions and the tools it is about ${n(fits.used)} tokens, and with room for the answer the model can take ${n(Math.max(256, limit - Math.min(o.sizes.reserve, Math.floor(limit / 3))))}. Choose a model that reads more, send less, or turn off tools you do not need.` }));
      break;
    }
    const system = summary.text ? `${o.system}\n\nWhat was said before, summed up:\n${summary.text}` : o.system;
    const calls: Call[] = [];
    let looping = false;
    const reply = await o.ask([{ role: 'system', content: system }, ...fits.messages, ...(empty ? [{ role: 'user' as const, content: GO_ON }] : [])], tools, (c) => {
      if (looping) return;
      addCalls(calls, c.calls);
      if (c.text || c.thinking) change((a) => ({ ...a, text: a.text + c.text, thinking: (a.thinking ?? '') + c.thinking }));
      const now = items.at(-1) as Answer;
      const at = loopsAt(c.text ? now.text : now.thinking ?? '');
      if (at < 0) return;
      looping = true;
      change((a) => (c.text ? { ...a, text: `${a.text.slice(0, at).trimEnd()} …` } : { ...a, thinking: `${a.thinking!.slice(0, at).trimEnd()} …` }));
      o.enough?.();
    }, empty > 0);
    if (reply.status >= 300 && !o.stopped()) {
      const size = contextError(reply.raw);
      const cannot = tools.length > 0 && reply.status < 500 && /\btools?\b|function call|--jinja/i.test(reply.raw);
      if (again < 2 && (size !== null || cannot)) {
        again++;
        if (size !== null) limit = size > 0 && size < limit ? size : Math.floor(limit * 0.6);
        else noTools = true;
        items = items.slice(0, -1);
        continue;
      }
      change((a) => ({ ...a, error: reply.raw || `HTTP ${reply.status}` }));
      break;
    }
    const wanted: Used[] = calls.filter((c) => c.name);
    // Small models think of what they will do, and end there.
    const before = items.at(-2);
    const made = before?.role === 'assistant' && before.calls?.some((c) => c.result?.made?.length);
    // A picture that was just made says enough by itself.
    if (!wanted.length && !made && !(items.at(-1) as Answer).text.trim() && !o.stopped()) {
      if (empty < NUDGES) {
        empty++;
        items = items.slice(0, -1);
        continue;
      }
      change((a) => ({ ...a, facts: reply.facts, error: 'The model ended without an answer, also when it was asked again. Send it once more in other words, or choose a bigger model.' }));
      break;
    }
    empty = 0;
    change((a) => ({ ...a, facts: reply.facts, ...(wanted.length && { calls: wanted }) }));
    if (!wanted.length || o.stopped()) break;
    for (const [i, call] of wanted.entries()) {
      if (o.stopped()) break;
      const read = input(call);
      const known = tools.some((t) => t.function.name === call.name);
      let result: Result;
      if (!known) result = { failed: true, text: `There is no tool "${call.name}".` };
      else if (!read) result = { failed: true, text: 'The input is not a valid JSON object. Try again.' };
      else if (failed.has(call.name + call.args)) {
        // It is made to answer in words.
        noTools = true;
        result = { failed: true, text: 'This very call has just failed, so it was not done again. Tell the user what is wrong and what they can do.' };
      } else result = await o.use(call, read).catch((e: unknown) => ({ failed: true, text: e instanceof Error ? e.message : String(e) }));
      // After something that worked, such as a download, it may work too.
      if (result.failed) failed.add(call.name + call.args); else failed.clear();
      change((a) => ({ ...a, calls: a.calls!.map((c, n) => (n === i ? { ...c, result } : c)) }));
    }
    if (round === ROUNDS - 1) { items = [...items, { role: 'assistant', text: '', error: 'It used its tools too many times without an answer, so it was stopped.' }]; show(); }
  }
  show();
  return items;
}

/** Under the last words of a turn: where all that its tools found comes from. */
export function sourcesAt(items: Item[], at: number): Source[] {
  const next = items[at + 1];
  if (items[at]?.role !== 'assistant' || (next && next.role !== 'user')) return [];
  const from = items.slice(0, at + 1).findLastIndex((i) => i.role === 'user');
  const all = items.slice(from + 1, at + 1).flatMap((i) => (i.role === 'assistant' ? i.calls ?? [] : [])).flatMap((c) => c.result?.sources ?? []);
  return all.filter((s, i) => all.findIndex((o) => o.url === s.url) === i);
}

/** The name of a chat: its first sentence. */
export function nameOf(text: string): string {
  const line = text.trim().split('\n')[0]?.trim() ?? '';
  const first = /^.*?[.!?…。！？](?=\s|$)/u.exec(line)?.[0] ?? line;
  const name = first.replace(/[.。…]+$/, '');
  return (name.length > 60 ? `${name.slice(0, 59).replace(/\s+\S*$/, '')}…` : name) || 'New chat';
}
