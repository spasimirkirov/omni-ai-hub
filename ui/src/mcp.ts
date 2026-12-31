// The user's own tools (MCP) in a chat: which ones the model is told of, and finding the others.
import type { Tool } from './agent.ts';
import type { ToolOffer, ToolServer, ToolsView } from './types.ts';

/** One tool of a server that is on in this chat. */
export interface Ready { server: string; from: string; name: string; call: string; about: string; input: unknown }

/** Every tool that is on, in every chat. Not those that cannot start now: they would stand in the way of each message. */
export const usable = (servers: ToolServer[]): string[] => servers.filter((s) => s.on && !['failed', 'set_up', 'sign_in'].includes(s.status.state)).map((s) => s.id);

/** With more than these a small model gets lost, so it looks for them first. */
const MANY = 12;
const FOUND = 6;
export const FIND = 'find_tools';
export const GET = 'get_tool';

/** The Hub cannot fetch it: a person does, by its steps. */
export const byHand = (o: ToolOffer): boolean => !o.program && !o.url;

/** What the model may ask the user to install. Not the one for ComfyUI: the chat makes pictures without it. */
export const notHere = (view: ToolsView): ToolOffer[] => view.ready.filter((o) => o.id !== 'comfyui' && !view.servers.some((s) => s.ready === o.id || (byHand(o) && s.name.toLowerCase().includes(o.name.toLowerCase()))));

export const getTool = (offers: ToolOffer[]): Tool[] => (!offers.length ? [] : [{ type: 'function', function: {
  name: GET, description: `Asks the user to install a tool that is not here yet. Call it when what they want needs one of these: ${offers.map((o) => `${o.id} (${o.about})`).join('; ')}`,
  parameters: { type: 'object', properties: { id: { type: 'string', enum: offers.map((o) => o.id) } }, required: ['id'] },
} }]);

/** What the user reads before saying yes: also what will run here, or which address will be asked. */
export const askFor = (o: ToolOffer): string => [`The model needs it for this. ${o.about}`, `By ${o.by}. ${byHand(o) ? 'You get it from their page.' : o.url ? `It asks ${new URL(o.url).host}.` : `It runs on this computer: ${[o.program, ...o.args].join(' ').replace('{hub}/', '')}`}`, o.note, ...(o.steps.length ? [`${byHand(o) ? 'How' : 'Then'}:\n${o.steps.map((s, i) => `${i + 1}. ${s}`).join('\n')}`] : [])].join('\n\n');

export const ready = (servers: ToolServer[], on: string[]): Ready[] => servers.filter((s) => s.on && on.includes(s.id))
  .flatMap((s) => s.tools.filter((t) => t.on).map((t) => ({ server: s.id, from: s.name, name: t.name, call: t.call, about: t.about || t.title, input: t.input })));

const asTool = (t: Ready): Tool => ({ type: 'function', function: { name: t.call, description: t.about.slice(0, 2000), parameters: t.input } });

/** What the model is told of: all, or when they are many, those it has found or used and a way to find more. */
export function told(all: Ready[], known: Set<string>): Tool[] {
  if (all.length <= MANY) return all.map(asTool);
  const names = all.map((t) => t.call).join(', ');
  return [{ type: 'function', function: {
    name: FIND, description: `Finds tools by what they do, and makes them ready to use. There are ${all.length}: ${names.length > 3000 ? `${names.slice(0, 3000)}…` : names}`,
    parameters: { type: 'object', properties: { words: { type: 'string', description: 'What you need, in a few English words, or the name of a tool' } }, required: ['words'] },
  } }, ...all.filter((t) => known.has(t.call)).map(asTool)];
}

/** The tools that suit the words best. */
export function find(all: Ready[], words: string): Ready[] {
  const wanted = words.toLowerCase().split(/[^\p{L}\p{N}]+/u).filter((w) => w.length > 1);
  const points = (t: Ready) => {
    const name = t.call.toLowerCase();
    const about = t.about.toLowerCase();
    if (words.includes(t.call)) return 1000;
    return wanted.reduce((n, w) => n + (name.includes(w) ? 3 : 0) + (about.includes(w) ? 1 : 0), 0);
  };
  return all.map((t) => [points(t), t] as const).filter(([n]) => n > 0).sort((a, b) => b[0] - a[0]).slice(0, FOUND).map(([, t]) => t);
}
