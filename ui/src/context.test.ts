import assert from 'node:assert/strict';
import { test } from 'node:test';
import { contextError, plan, tokens } from './context.ts';
import type { Message } from './context.ts';

const user = (n: number, mark = 'u'): Message => ({ role: 'user', content: mark.repeat(n) });
const said = (n: number, mark = 'a'): Message => ({ role: 'assistant', content: mark.repeat(n) });
const used = (id: string, n: number): Message[] => [
  { role: 'assistant', content: '', tool_calls: [{ id, type: 'function', function: { name: 'web_search', arguments: '{}' } }] },
  { role: 'tool', tool_call_id: id, content: 'r'.repeat(n) },
];

test('Cyrillic takes more tokens than English, a picture takes a fixed number', () => {
  assert.ok(tokens(user(400, 'я')) > tokens(user(400)));
  const picture: Message = { role: 'user', content: [{ type: 'image_url', image_url: { url: 'data:' + 'x'.repeat(4_000_000) } }] };
  assert.ok(tokens(picture) < 3000);
});

test('a short talk is sent as it is', () => {
  const all = [user(40), said(40), user(40)];
  const p = plan(all, { limit: 8000, reserve: 1000, fixed: 0, scale: 1 });
  assert.equal(p.messages, all);
  assert.deepEqual([p.cleared, p.summarize], [0, 0]);
});

test('old results of tools go first, the newest three stay', () => {
  const all = [user(40), ...['1', '2', '3', '4', '5'].flatMap((id) => used(id, 8000)), user(40)];
  const p = plan(all, { limit: 12000, reserve: 1000, fixed: 0, scale: 1 });
  const results = p.messages.filter((m) => m.role === 'tool').map((m) => String(m.content).length > 200);
  assert.deepEqual(results, [false, false, true, true, true]);
  assert.equal(p.cleared, 2);
  assert.equal(p.summarize, 0);
  assert.equal(p.messages.length, all.length, 'the record of the calls stays');
});

test('then the old part is summed up, from a question on, and the new part stays whole', () => {
  const all = Array.from({ length: 20 }, (_, i) => (i % 2 ? said(2000) : user(2000)));
  const p = plan([...all, user(40)], { limit: 8000, reserve: 1000, fixed: 0, scale: 1 });
  assert.ok(p.summarize > 0 && p.summarize < 20);
  assert.equal(all[p.summarize]?.role, 'user');
  assert.ok(p.messages.reduce((n, m) => n + tokens(m), 0) < 8000 / 2);
});

test('one question with many tools is never cut between a call and its result', () => {
  const all = [user(40), ...Array.from({ length: 12 }, (_, i) => used(String(i), 3000)).flat()];
  const p = plan(all, { limit: 6000, reserve: 1000, fixed: 0, scale: 1 });
  assert.equal(p.summarize, 0, 'there is no older question to sum up');
  const calls = p.messages.flatMap((m) => m.tool_calls ?? []).map((c) => c.id);
  assert.deepEqual(p.messages.filter((m) => m.role === 'tool').map((m) => m.tool_call_id), calls);
  assert.equal(p.messages[0]?.role, 'user');
  assert.equal(p.tooLong, false);
});

test('a result of a tool that does not fit is cut, and the talk goes on', () => {
  const p = plan([user(40), ...used('a', 90_000)], { limit: 8000, reserve: 1000, fixed: 0, scale: 1 });
  assert.equal(p.tooLong, false);
  const result = p.messages[2]!.content as string;
  assert.ok(result.length > 5000 && result.endsWith('it did not fit.]') && result.split('cut off').length === 2);
});

test('one message that is bigger than the model can read is told', () => {
  assert.equal(plan([user(90_000)], { limit: 8000, reserve: 1000, fixed: 0, scale: 1 }).tooLong, true);
});

test('the size is read from the errors of the engines', () => {
  assert.equal(contextError('{"error":{"code":400,"type":"exceed_context_size_error","message":"x","n_prompt_tokens":9000,"n_ctx":8192}}'), 8192);
  assert.equal(contextError("This model's maximum context length is 128000 tokens. However, your messages resulted in 130000 tokens"), 128000);
  assert.equal(contextError('context_length_exceeded'), 0);
  assert.equal(contextError('Invalid API key'), null);
});
