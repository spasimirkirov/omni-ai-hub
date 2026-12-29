// Makes src-tauri/catalog.json from models.dev (MIT): only the providers Omni AI Hub knows and only
// the fields it uses. Prices are whole micro-dollars per million tokens, so sums stay exact.
//   node scripts/update-catalog.mjs [path to a saved api.json]
import fs from 'node:fs';
import path from 'node:path';
import { fileURLToPath } from 'node:url';

const PROVIDERS = {
  openai: 'openai', anthropic: 'anthropic', gemini: 'google', deepseek: 'deepseek', groq: 'groq', mistral: 'mistral',
  deepinfra: 'deepinfra', together: 'togetherai', fireworks: 'fireworks-ai', ollama: 'ollama-cloud', xai: 'xai', cohere: 'cohere',
  cerebras: 'cerebras',
};
const source = process.argv[2];
const all = source
  ? JSON.parse(fs.readFileSync(source, 'utf8'))
  : await (await fetch('https://models.dev/api.json')).json();
const price = (value) => (Number.isFinite(value) ? Math.round(value * 1e6) : undefined);

const out = {};
for (const [ours, theirs] of Object.entries(PROVIDERS)) {
  const models = all[theirs]?.models;
  if (!models) throw new Error(`models.dev has no provider ${theirs}`);
  out[ours] = Object.fromEntries(Object.values(models)
    .sort((a, b) => a.id.localeCompare(b.id, 'en'))
    .map((m) => [m.id, {
      in: price(m.cost?.input),
      out: price(m.cost?.output),
      cached: price(m.cost?.cache_read),
      vision: m.modalities?.input?.includes('image') && m.modalities?.output?.includes('text') ? true : undefined,
      reasoning: m.reasoning || undefined,
      text: m.modalities?.output?.includes('text') ? true : undefined,
      released: m.release_date,
      old: m.status === 'deprecated' ? true : undefined,
      context: m.limit?.context || undefined,
    }]));
}
// OpenRouter says its prices itself; only the sizes are taken from here.
out.openrouter = Object.fromEntries(Object.values(all.openrouter?.models ?? {}).filter((m) => m.limit?.context)
  .sort((a, b) => a.id.localeCompare(b.id, 'en')).map((m) => [m.id, { context: m.limit.context }]));
const file = path.join(path.dirname(fileURLToPath(import.meta.url)), '../src-tauri/catalog.json');
// One model a line: an update shows as a readable diff.
const body = Object.entries(out).map(([id, models]) =>
  `${JSON.stringify(id)}: {\n${Object.entries(models).map(([m, v]) => `  ${JSON.stringify(m)}: ${JSON.stringify(v)}`).join(',\n')}\n}`);
fs.writeFileSync(file, `{\n${body.join(',\n')}\n}\n`);
console.log(Object.entries(out).map(([id, m]) => `${id} ${Object.keys(m).length}`).join(', '));
