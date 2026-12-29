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
