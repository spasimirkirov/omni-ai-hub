// How a program is connected: ready to copy. {key} stands for the app's key until it is copied.

export interface Snippet { id: string; name: string; hint: string; code: string; agent?: string }

export function snippets(base: string, key: string, model: string): Snippet[] {
  const url = `${base}/v1`;
  return [
    {
      id: 'any', name: 'Any app', hint: 'Look for “OpenAI-compatible”, “Custom provider” or “Base URL” in its settings.',
      code: `Base URL   ${url}\nAPI key    ${key}\nModel      ${model}`,
    },
    {
      id: 'claude', name: 'Claude Code', agent: 'messages', hint: 'PowerShell. Needs a model of Anthropic, OpenRouter, Ollama or LM Studio.',
      code: `$env:ANTHROPIC_BASE_URL = "${base}"\n$env:ANTHROPIC_AUTH_TOKEN = "${key}"\n$env:ANTHROPIC_MODEL = "${model}"\nclaude`,
    },
    {
      id: 'codex', name: 'Codex', agent: 'responses',
      hint: 'In ~/.codex/config.toml: the first two lines at the very top, the rest at the end. Then set OMNI_API_KEY to the key (Copy key). Needs a model of OpenAI, OpenRouter, Groq, xAI, Ollama or LM Studio.',
      code: `model = "${model}"\nmodel_provider = "omni"\n\n[model_providers.omni]\nname = "Omni AI Hub"\nbase_url = "${url}"\nenv_key = "OMNI_API_KEY"\nwire_api = "responses"`,
    },
    {
      id: 'python', name: 'Python', hint: 'pip install openai',
      code: `from openai import OpenAI\n\nclient = OpenAI(base_url="${url}", api_key="${key}")\nanswer = client.chat.completions.create(\n    model="${model}",\n    messages=[{"role": "user", "content": "Hello!"}],\n)\nprint(answer.choices[0].message.content)`,
    },
    {
      id: 'js', name: 'JavaScript', hint: 'npm install openai (Node.js, not a web page)',
      code: `import OpenAI from 'openai';\n\nconst client = new OpenAI({ baseURL: '${url}', apiKey: '${key}' });\nconst answer = await client.chat.completions.create({\n  model: '${model}',\n  messages: [{ role: 'user', content: 'Hello!' }],\n});\nconsole.log(answer.choices[0].message.content);`,
    },
    {
      id: 'curl', name: 'curl', hint: 'macOS, Linux or Git Bash',
      code: `curl ${url}/chat/completions \\\n  -H "Authorization: Bearer ${key}" \\\n  -H "Content-Type: application/json" \\\n  -d '{"model": "${model}", "messages": [{"role": "user", "content": "Hello!"}]}'`,
    },
  ];
}

/** Any request of the Playground as a command. */
export function asCurl(base: string, path: string, body: unknown): string {
  const json = JSON.stringify(body, null, 2).replaceAll("'", "'\\''");
  return `curl ${base}/v1${path} \\\n  -H "Authorization: Bearer $OMNI_API_KEY" \\\n  -H "Content-Type: application/json" \\\n  -d '${json}'`;
}
