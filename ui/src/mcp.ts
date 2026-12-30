// The user's own tools (MCP) in a chat: which ones the model is told of, and finding the others.
import type { Tool } from './agent.ts';
import type { ToolServer } from './types.ts';

/** One tool of a server that is on in this chat. */
export interface Ready { server: string; from: string; name: string; call: string; about: string; input: unknown }

const RUNS = ['ready', 'starting', 'downloading'];

/** The tools that are on in a chat: every one that runs, without those turned off in it, and those turned on in it. */
export const onIn = (chat: { tools: string[]; off: string[] }, servers: ToolServer[]): string[] => servers
  .filter((s) => s.on && (chat.tools.includes(s.id) || (RUNS.includes(s.status.state) && !chat.off.includes(s.id)))).map((s) => s.id);

/** With more than these a small model gets lost, so it looks for them first. */
const MANY = 12;
const FOUND = 6;
export const FIND = 'find_tools';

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
