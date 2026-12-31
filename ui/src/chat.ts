// Reading a chat answer while it is written: its text, its tool calls, and sentences to speak.

/** One use of a tool, as the model asks for it. `args` is JSON in text. */
export interface Call { id: string; name: string; args: string }
/** A piece of a call; its place says which one it belongs to. */
interface Piece { index?: number; id?: string; function?: { name?: string; arguments?: string } }
export interface Chunk { text: string; thinking: string; calls: Piece[] }

/** Reads the events of a streamed chat answer, whatever way the text was cut. */
export function chatReader(onChunk: (chunk: Chunk) => void): (text: string) => void {
  let rest = '';
  return (text) => {
    rest += text;
    const lines = rest.split('\n');
    rest = lines.pop() ?? '';
    for (const line of lines) {
      if (!line.startsWith('data:') || line.includes('data: [DONE]')) continue;
      try {
        const delta = JSON.parse(line.slice(5)).choices?.[0]?.delta;
        const thinking = delta?.reasoning_content ?? delta?.reasoning;
        const calls: Piece[] = Array.isArray(delta?.tool_calls) ? delta.tool_calls : [];
        if (delta?.content || thinking || calls.length) onChunk({ text: delta.content ?? '', thinking: typeof thinking === 'string' ? thinking : '', calls });
      } catch {
        // A comment or a broken line: the next ones still count.
      }
    }
  };
}

/** Where a text begins to say the same over and over, at its end; -1 when it does not. A list or a table with alike rows is not one. */
export function loopsAt(text: string): number {
  const end = text.slice(-6000);
  if (end.length < 400) return -1;
  const tail = end.slice(-40);
  const before = end.lastIndexOf(tail, end.length - 41);
  const long = end.length - 40 - before;
  // Four times the same, letter by letter, and long enough not to be a line of a drawing.
  const times = Math.max(4, Math.ceil(400 / long));
  if (before < 0 || !/\p{L}{2}/u.test(tail) || end.length < long * times) return -1;
  for (let i = end.length - long * (times - 1); i < end.length; i++) if (end[i] !== end[i - long]) return -1;
  return text.length - long * (times - 1);
}

/** Puts the pieces of tool calls together, in place. */
export function addCalls(calls: Call[], pieces: Piece[]): void {
  pieces.forEach((piece, i) => {
    const at = piece.index ?? (piece.id || piece.function?.name ? calls.length + i : calls.length - 1);
    if (!Number.isInteger(at) || at < 0 || at > 63) return;
    while (calls.length <= at) calls.push({ id: `call_${calls.length}`, name: '', args: '' });
    const call = calls[at]!;
    if (piece.id) call.id = piece.id;
    if (piece.function?.name) call.name = piece.function.name;
    call.args += piece.function?.arguments ?? '';
  });
}

/** What a voice should say of written text: no marks, no addresses. */
const spoken = (text: string) => text.replace(/!?\[([^\]]*)\]\([^)]*\)/g, '$1').replace(/https?:\/\/\S+/g, '').replace(/^\s*(?:#+|[-*+]|\d+\.)\s+/, '')
  .replace(/[*`|]+|__/g, '').replace(/\s+/g, ' ').trim();

/** The whole sentences of an answer that is still being written, and what is left for later. Code is not spoken. */
export function sentences(text: string, ended: boolean): [string[], string] {
  let rest = text.replace(/```[\s\S]*?```/g, '\n');
  let later = '';
  const code = rest.indexOf('```');
  if (code >= 0) {
    later = ended ? '' : rest.slice(code);
    rest = rest.slice(0, code);
  }
  const out: string[] = [];
  const add = (part: string) => { const said = spoken(part); if (/[\p{L}\p{N}]/u.test(said)) out.push(said); };
  let from = 0;
  for (const m of rest.matchAll(/\n|[.!?…。！？]+["”»)*]*(?=\s)/gu)) {
    const end = m.index + m[0].length;
    // "e.g." and "1." end no sentence.
    if (m[0] === '.' && /(?:^|\s)(?:(?:\p{L}\.)*\p{L}|\d+)$/u.test(rest.slice(from, m.index))) continue;
    add(rest.slice(from, end));
    from = end;
  }
  if (ended || later) { add(rest.slice(from)); from = rest.length; }
  return [out, rest.slice(from) + later];
}
