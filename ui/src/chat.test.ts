import assert from 'node:assert/strict';
import { test } from 'node:test';
import { addCalls, chatReader, loopsAt, sentences } from './chat.ts';
import type { Call } from './chat.ts';

test('a streamed answer is read wherever it is cut', () => {
  const text = 'data: {"choices":[{"delta":{"reasoning_content":"hm"}}]}\n\n: ping\n\ndata: {"choices":[{"delta":{"content":"Hi"}}]}\n\ndata: [DONE]\n\n';
  for (const size of [1, 5, 1000]) {
    let said = '';
    let thought = '';
    const read = chatReader((c) => { said += c.text; thought += c.thinking; });
    for (let i = 0; i < text.length; i += size) read(text.slice(i, i + size));
    assert.deepEqual([said, thought], ['Hi', 'hm']);
  }
});

test('a tool call that comes in pieces is put together', () => {
  const seen: Call[] = [];
  const read = chatReader((c) => addCalls(seen, c.calls));
  const line = (tool_calls: unknown) => `data: ${JSON.stringify({ choices: [{ delta: { tool_calls } }] })}\n`;
  read(line([{ index: 0, id: 'a', function: { name: 'web_search', arguments: '' } }]));
  read(line([{ index: 0, function: { arguments: '{"query":' } }, { index: 1, id: 'b', function: { name: 'now' } }]));
  read(line([{ index: 0, function: { arguments: '"cats"}' } }]));
  assert.deepEqual(seen, [{ id: 'a', name: 'web_search', args: '{"query":"cats"}' }, { id: 'b', name: 'now', args: '' }]);
  // Some servers send no index and no id, but whole calls.
  const whole: Call[] = [];
  chatReader((c) => addCalls(whole, c.calls))(line([{ function: { name: 'x', arguments: '{}' } }]));
  assert.equal(whole[0]?.name, 'x');
  assert.ok(whole[0]?.id);
});

test('an answer is spoken sentence by sentence while it is written', () => {
  assert.deepEqual(sentences('Hello there, my friend. How are', false), [['Hello there, my friend.'], ' How are']);
  assert.deepEqual(sentences('It is 3.5 metres long and e.g. this', false), [[], 'It is 3.5 metres long and e.g. this']);
  assert.deepEqual(sentences('Здравей, как си днес? Добре', true), [['Здравей, как си днес?', 'Добре'], '']);
  assert.deepEqual(sentences('**Bold** and `code`, see [this](https://a.b/c).\n```js\nx.y()\n```\nDone now.', true)[0], ['Bold and code, see this.', 'Done now.']);
  assert.deepEqual(sentences('Look:\n```js\nx = 1. Y', false), [['Look:'], '```js\nx = 1. Y'], 'code that has not ended waits');
});

test('only the same words again and again are a loop', () => {
  assert.ok(loopsAt(`Hello. ${'It goes on and on without end. '.repeat(30)}`) > 0);
  const rows = Array.from({ length: 80 }, (_, i) => `| Row ${i} | the same words in each row of it | yes |`).join('\n');
  for (const fine of ['Short. '.repeat(10), rows, `${'-'.repeat(900)}`, 'Different words all the time make a text which has no loop in it at all, however long it is. '.repeat(2)]) assert.equal(loopsAt(fine), -1);
});
