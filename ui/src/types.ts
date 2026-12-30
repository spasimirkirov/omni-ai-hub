// The shapes the app's commands send and take (src-tauri/src/hub.rs, config.rs, usage.rs).

export type Service =
  | 'chat' | 'vision' | 'reasoning' | 'tts' | 'images' | 'stt' | 'embeddings' | 'rerank' | 'decision' | 'video';

/** Micro-dollars per million tokens. */
export interface Price { in: number; out: number; cached?: number | null }
export interface ModelEntry { id: string; services: Service[]; price?: Price; manual?: boolean }
export interface OfferedModel {
  id: string; free: boolean; services: Service[]; price: Price | null; recommended: boolean; released: string;
}
export interface Provider {
  id: string; name: string; base_url: string; preset: string; models: ModelEntry[]; legacy_all_chat: boolean;
  allow_key_over_http: boolean; local: boolean; has_key: boolean; key_hint: string; key_missing: boolean;
}
export interface ProviderDraft {
  id: string | null; name: string; preset: string; base_url: string; models: ModelEntry[]; allow_key_over_http: boolean;
}
export type KeyChange = { action: 'keep' } | { action: 'replace'; key: string } | { action: 'remove' };
export interface Preset {
  id: string; name: string; base_url: string; category: 'local' | 'cloud' | 'custom' | 'unofficial' | 'legacy'; services: Service[];
  agents: string[]; key_prefix: string; key_optional: boolean; address_hint: string; description: string; key_url: string;
  pricing_url: string; free_start: string; warning: string;
}
export interface Alias { name: string; spread: boolean; targets: { model: string; weight: number }[] }
/** For each ability the model in use, then its backups. */
export type Uses = Partial<Record<Service, string[]>>;
export interface Offers { provider: string; models: OfferedModel[]; problem: string | null }
export interface AppEntry {
  id: string; name: string; enabled: boolean; key_sha256?: string; services?: Service[]; models?: string[]; monthly_limit?: number;
  /** Other models in use than everybody's. */
  uses?: Uses;
  /** Set when the program connected by itself. */
  program?: string;
}
export interface Program { id: string; name: string; about: string; url: string; place: string; installed: boolean }
export interface Everything {
  version: string; services: Service[]; providers: Provider[]; aliases: Alias[]; uses: Uses; apps: AppEntry[]; port: number;
  theme: 'system' | 'light' | 'dark'; welcomed: boolean; running: boolean; gateway_problem: string | null; problems: string[];
  config_path: string; unknown: { model: string; app: string }[]; asking: { id: number; program: string; name: string }[];
  troubles: { model: string; message: string; code: string; seconds_ago: number }[]; autostart: boolean; stays: boolean;
  update_prices: boolean; look_for_updates: boolean; update: { version: string; page: string; installs: boolean } | null; prices_checked: number | null;
}
/** Does it fit in the memory now: beside the rest, after another model leaves, partly outside the card, if other programs close. */
export type Fit = 'fits' | 'swap' | 'slower' | 'busy' | 'too_big';
export interface LocalSettings {
  build: string; downloads: string; folders: string[]; keep_card: number; keep_ram: number; care: 'careful' | 'usual' | 'off';
  context: number; contexts: Record<string, number>; rest_minutes: number; paused: boolean; known: string[];
}
export interface LocalModel {
  id: string; size: number; services: Service[]; state: string; need: number; fit: Fit; held: [number, number] | null;
  context: number; context_most: number; ours: boolean;
}
export interface ReadyModel { id: string; name: string; about: string; licence: string; page: string; size: number; need: number; fit: Fit; sees: boolean }
/** The models the Hub runs itself (src-tauri/src/local.rs). */
export interface Local {
  installed: string | null; old: boolean; running: boolean;
  machine: { ram_total: number; ram_free: number; cards: { name: string; total: number; free: number | null }[]; shared: boolean };
  room: [number, number]; builds: { id: string; size: number; suits: boolean }[]; models: LocalModel[]; ready: ReadyModel[];
  jobs: { id: string; done: number; size: number; problem: string | null }[]; settings: LocalSettings; folder: string;
  disk_free: number | null; others: [string, string][];
}
/** A model at an address on Hugging Face (src-tauri/src/address.rs). Nobody checked it. */
export interface AtAddress { name: string; repo: string; page: string; kind: string; license: string; size: number; fit: Fit }
/** The Hub's own Stable Diffusion (src-tauri/src/paint.rs). `engine`: bytes that come with the first model. */
export interface PaintView {
  installed: string; builds: { id: string; size: number; suits: boolean }[]; engine: number; running: boolean; folder: string; models: string[];
  sets: ComfyView['sets']; jobs: Local['jobs'];
}
/** Something that can be installed, with what to know before that. */
export interface ToolOffer {
  id: string; name: string; about: string; by: string; link: string; license: string; note: string; steps: string[];
  fields: { name: string; label: string; secret: boolean; folder: boolean; optional: boolean }[];
  scopes: string[]; program: string; args: string[]; url: string; settings: Record<string, string>;
}
/** `call` is its name as a model is told; `changed`: it was allowed, but looks different now. */
export interface ToolView { name: string; title: string; about: string; call: string; input: unknown; on: boolean; allowed: boolean; changed: boolean; reads_only: boolean }
export interface ToolServer {
  id: string; name: string; on: boolean; ready: string; runs: string; remote: boolean; signed_in: boolean;
  status: { state: '' | 'downloading' | 'starting' | 'ready' | 'sign_in' | 'failed'; problem: string; got: number; size: number }; tools: ToolView[];
}
export interface ToolsView { servers: ToolServer[]; ready: ToolOffer[] }
export interface ToolDraft { name: string; runs: string; secrets: string[] }
/** `ask`: nothing was done yet, the user has to say yes. */
export interface ToolSaid { ask: boolean; changed: boolean; failed: boolean; text: string; pictures: string[] }
/** One chat in the list. Its id is its start, and the name of the folder with its pictures. */
export interface ChatEntry { id: string; name: string; changed: number }
/** The user's ComfyUI (src-tauri/src/comfy.rs). */
export interface ComfyView {
  copies: { kind: string; folder: string }[]; folder: string; running: boolean; ours: boolean; version: string; missing: [string, string][]; workflows: string[];
  sets: { id: string; model: string; name: string; good_for: string; video: boolean; changes: boolean; license: string; page: string; size: number; missing: number; fit: Fit }[];
  jobs: Local['jobs'];
}
export interface Found { preset: string; name: string; models: number }
export interface Row {
  at: number; app: string; provider: string; model: string; alias: string | null; kind: Service; status: number; error: string;
  attempts: number; first_ms: number | null; total_ms: number; input: number | null; output: number | null; cached: number | null;
  reasoning: number | null; units: number | null; unit: string | null; cost_nano: number | null; cost_from: string;
}
export interface Sum {
  name: string; requests: number; errors: number; input: number; output: number; cost_nano: number; unknown: number;
}
export interface Report { total: Sum; by_day: Sum[]; by_app: Sum[]; by_provider: Sum[]; by_model: Sum[]; by_kind: Sum[] }
export interface UsageFilter { days: number; app?: string; provider?: string }
export type Played =
  | { event: 'start'; status: number; content_type: string; model: string; attempts: number }
  | { event: 'text'; text: string }
  | { event: 'data'; base64: string }
  | { event: 'end'; row: Row | null };
