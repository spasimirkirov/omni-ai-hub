import assert from 'node:assert/strict';
import { test } from 'node:test';
import { byLanguage, firstVoice, languagesOf, speaking } from './voices.ts';

const voices = [{ id: 'af', name: 'Adri', language: 'af-ZA' }, { id: 'ava', name: 'Ava', language: 'en-US' }, { id: 'libby', name: 'Libby', language: 'en-GB' }, { id: 'kalina', name: 'Kalina', language: 'bg-BG' }];

test('voices of the user\'s language come first', () => {
  assert.deepEqual(byLanguage(voices, 'bg').map(([l, v]) => [l, v.length]), [['Bulgarian (Bulgaria)', 1], ['Afrikaans (South Africa)', 1], ['American English', 1], ['British English', 1]]);
  assert.deepEqual(byLanguage([{ id: 'alloy', name: 'alloy' }], 'bg'), [['', [{ id: 'alloy', name: 'alloy' }]]]);
});

test('the first voice is one the user understands', () => {
  assert.equal(firstVoice(voices, 'bg-BG'), 'kalina');
  assert.equal(firstVoice(voices, 'en-AU'), 'ava');
  assert.equal(firstVoice(voices, 'xx'), 'ava');
  assert.equal(firstVoice([{ id: 'alloy', name: 'alloy' }], 'bg'), 'alloy');
  assert.equal(firstVoice([], 'bg'), '');
});

test('one voice can speak many languages', () => {
  const many = [...voices, { id: 'F1', name: 'Woman 1', languages: ['bg', 'en'] }, { id: 'x', name: 'X', language: 'bg-BG', note: 'licence unclear' }];
  assert.deepEqual(languagesOf(many, 'bg-BG'), ['bg', 'af', 'en']);
  assert.deepEqual(speaking(many, 'bg').map((v) => v.id), ['kalina', 'F1', 'x']);
});
