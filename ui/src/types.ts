// The shapes the app's commands send and take (src-tauri/src/hub.rs, config.rs, usage.rs).

export type Service =
  | 'chat' | 'vision' | 'reasoning' | 'tts' | 'images' | 'stt' | 'embeddings' | 'rerank' | 'decision' | 'video';

/** Micro-dollars per million tokens. */
export interface Price { in: number; out: number; cached?: number | null }
/** What the provider says it does with what is sent; '' = it says nothing. */
export type Privacy = '' | 'tee' | 'private' | 'anonymized';
/** `services`: what programs may ask it for. `off`: what else it can do, switched off under "Models in use". */
export interface ModelEntry { id: string; services: Service[]; off?: Service[]; price?: Price; manual?: boolean; privacy?: Privacy }
export interface OfferedModel {
  id: string; free: boolean; services: Service[]; price: Price | null; recommended: boolean; released: string; privacy?: Privacy;
}
export interface Provider {
  id: string; name: string; base_url: string; preset: string; models: ModelEntry[]; legacy_all_chat: boolean;
  allow_key_over_http: boolean; local: boolean; managed: boolean; has_key: boolean; key_hint: string; key_missing: boolean;
}
export interface ProviderDraft {
  id: string | null; name: string; preset: string; base_url: string; models: ModelEntry[]; allow_key_over_http: boolean;
}
export type KeyChange = { action: 'keep' } | { action: 'replace'; key: string } | { action: 'remove' };
export interface Preset {
  id: string; name: string; base_url: string; category: 'local' | 'cloud' | 'custom' | 'unofficial' | 'own' | 'legacy'; services: Service[];
  agents: string[]; key_prefix: string; key_optional: boolean; address_hint: string; description: string; key_url: string;
  pricing_url: string; free_start: string; warning: string;
}
export interface Alias { name: string; spread: boolean; targets: { model: string; weight: number }[] }
/** For each ability the model in use, then its backups. 'compact' shortens long chats; any chat model can. */
export type Uses = Partial<Record<Service | 'compact', string[]>>;
export interface AppEntry {
  id: string; name: string; enabled: boolean; key_sha256?: string; services?: Service[]; models?: string[]; monthly_limit?: number;
  /** Other models in use than everybody's. */
  uses?: Uses;
  /** What it has set for itself, for each ability. */
  settings?: Partial<Record<Service, Record<string, unknown>>>;
  /** It has models downloaded without a question each time. */
  may_get?: boolean;
  /** Set when the program connected by itself. */
  program?: string;
  /** The shared tools it may use: by server, those that need no question. */
  tools?: Record<string, Record<string, string>>;
}
export interface Program { id: string; name: string; about: string; url: string; place: string; installed: boolean }
/** Something a program asked the Hub to install or turn on. */
export interface Want {
  id: number; app_name: string; kind: 'tool' | 'provider' | 'model'; size: number; what: string; name: string; about: string; warning: string; installed: boolean;
  status: 'waiting' | 'working' | 'needs_user' | 'done' | 'failed' | 'denied'; problem: string;
}
export interface Everything {
  version: string; services: Service[]; providers: Provider[]; aliases: Alias[]; uses: Uses; apps: AppEntry[]; port: number;
  /** By provider and language. */
  voices: Record<string, Record<string, string>>;
  welcomed: boolean; running: boolean; gateway_problem: string | null; problems: string[];
  config_path: string; unknown: { model: string; app: string }[]; asking: { id: number; program: string; name: string }[];
  wishes: { id: number; app: string; server: string; tool: string; input: string; changed: boolean }[];
  wants: Want[];
  troubles: { model: string; message: string; code: string; seconds_ago: number }[]; autostart: boolean; stays: boolean;
  update_prices: boolean; look_for_updates: boolean; make_room: boolean; one_choice: boolean; rest_minutes: number; speech_threads: number; update: { version: string; page: string; installs: boolean } | null; prices_checked: number | null;
}
/** Does it fit in the memory now: beside the rest, after another model leaves, partly outside the card, if other programs close. */
export type Fit = 'fits' | 'swap' | 'slower' | 'busy' | 'too_big';
/** A download that goes on, or that ended with a problem. */
export interface Job { id: string; done: number; size: number; problem: string | null }
/** A voice made from a recording. `by`: the program that made it, '' = the user. */
/** `size` 0: it comes with the model. `licence` '': the one of the model. */
export interface ShelfVoice { id: string; name: string; language: string; gender: string; licence: string; from: string; size: number; here: boolean }
export interface SpeechShelf { languages: { code: string; size: number; here: boolean; voices: number }[]; voices: ShelfVoice[] }
export interface OwnVoice { id: string; name: string; by: string }
/** Where voices and hearing of this computer run (src-tauri/src/speech.rs). */
export interface SpeechView { runs_on: string; language: string | null; devices: { id: string; name: string; note: string }[]; progress: { note: string; done: number; size: number } }
export interface ToolField { name: string; label: string; secret: boolean; folder: boolean; many: boolean; switch: boolean; optional: boolean }
/** Something that can be installed, with what to know before that. */
export interface ToolOffer {
  id: string; name: string; about: string; by: string; link: string; license: string; note: string; steps: string[];
  fields: ToolField[];
  scopes: string[]; program: string; args: string[]; url: string; settings: Record<string, string>;
  /** Not shown as ready to install: the model asks for it when it needs it. */
  on_request: boolean;
}
/** `call` is its name as a model is told; `changed`: it was allowed, but looks different now. */
export interface ToolView { name: string; title: string; about: string; call: string; input: unknown; on: boolean; allowed: boolean; changed: boolean; reads_only: boolean }
export interface ToolServer {
  id: string; name: string; on: boolean; auto_start: boolean; ready: string; runs: string; remote: boolean; signed_in: boolean;
  fields: ToolField[]; values: Record<string, string>; secrets: string[]; note: string; steps: string[];
  status: { state: '' | 'downloading' | 'starting' | 'ready' | 'set_up' | 'sign_in' | 'failed'; problem: string; got: number; size: number }; tools: ToolView[];
}
export interface ToolsView { servers: ToolServer[]; ready: ToolOffer[] }
export interface ToolDraft { name: string; runs: string; secrets: string[] }
/** `ask`: nothing was done yet, the user has to say yes. */
export interface ToolSaid { ask: boolean; changed: boolean; failed: boolean; text: string; pictures: string[]; sources: Source[] }
/** Where the answer of a tool comes from, read by the Hub and not told by a model. */
export interface Source { title: string; url: string; from: string; published: string }
/** One chat in the list. Its id is its start, and the name of the folder with its pictures. */
export interface ChatEntry { id: string; name: string; changed: number }
/** A file made in the Playground; `given`: the user put it there. 0 x 0: its size is not known. */
export interface Work { path: string; at: number; given: boolean; width: number; height: number }
/** A chat or a session of the studio with its files, the newest first. */
export interface Shelf extends ChatEntry { chat: boolean; works: Work[] }
/** A workflow that comes with ComfyUI. */
export type Runs = 'native' | 'offload' | 'unknown' | 'incompatible' | 'cloud';
/** One of the catalogue of workflows (src-tauri/src/comfy_market.rs). `paid` null: nobody says. `missing` null: known when it is opened. */
export interface MarketFlow {
  id: string; source: string; name: string; model: string; about: string; by: string; tags: string[]; kinds: string[]; forms: string[]; picture: string; film: string; page: string;
  license: string; size: number; paid: boolean | null; packs: string[]; files: string[]; version: string; used: number;
  runs: Runs; why: string; lacks: string[]; missing: number | null; have: boolean;
}
export interface MarketSource { id: string; name: string; page: string; found: number; more: boolean; left_out: Record<string, number>; problem: string }
/** `at`: seconds since 1970, 0 = never read. */
export interface Market { at: number; sources: MarketSource[]; entries: MarketFlow[] }
export type FlowSource = { from: 'ready'; id: string } | { from: 'saved'; name: string } | { from: 'file'; name: string; text: string } | { from: 'market'; id: string; inside?: string };
/** What a workflow needs, before anything is downloaded. `problem`: why nothing can be done. `in_comfy`: why it is no model, and only goes to the window of ComfyUI. */
export interface FlowPlan {
  name: string; video: boolean; pictures: number; files: { folder: string; name: string; size: number; here: boolean; page: string }[]; missing: number; fit: Fit;
  unknown: string[]; nodes: { node: string; pack: string; page: string; repo: string; license: string; warning: string }[]; problem: string;
  in_comfy: string; paid: boolean; choices: string[]; inside: string; page: string; license: string;
}
export interface SavedFlow { name: string; kind: 'image' | 'video' | 'audio' | '3d' | 'other'; steps: number; changed: number; lacks: string[] }
/** The user's ComfyUI (src-tauri/src/comfy.rs). */
/** What goes when a model is deleted. `shared`: other models its LoRAs work with, so they stay. */
export interface ModelFile { name: string; path: string; size: number; kind: 'model' | 'LoRA' | 'text encoder' | 'VAE' }
export interface ModelFiles { files: ModelFile[]; shared: string[]; workflows: string[] }
export interface ComfyView {
  copies: { kind: string; folder: string }[]; folder: string; running: boolean; ours: boolean; version: string; models: OfferedModel[]; missing: [string, string][];
  /** Those the Hub runs, and those saved in the window of the chosen copy. */
  workflows: { name: string; kind: string }[]; saved: SavedFlow[];
  sets: { id: string; model: string; name: string; good_for: string; video: boolean; changes: boolean; license: string; page: string; size: number; missing: number; fit: Fit }[];
  jobs: Job[];
}
export interface Lora { id: string; for: string; on: boolean; strength: number; words: string; /** What it does; "" = nobody says. */ about: string; triggers: string[]; picture: boolean; /** In bytes; 0 = not known. */ size: number; /** Never put on a picture that is given. */ new_only: boolean; helper: boolean }
export interface Range { min: number; max: number; usual: number }
/** What can be set for a picture or a video with one model; what is missing cannot. */
export interface Takes {
  model: string; service: 'images' | 'video'; sizes: Record<string, Record<string, string>>; n: number; seed: boolean; steps?: Range; cfg?: Range; negative_prompt: boolean; seconds?: Range;
  fps?: Range; /** The most pictures of one video. */ most_frames?: number; /** What the model was made for. */ best?: { size: string; seconds: number };
  /** What the model is good for. */ about?: string; loras?: string; makes_new: boolean; from_picture: boolean; pictures: number;
}
export interface CivitaiView { address: string; own_address: string; key_hint: string; who: string | null; ended: boolean }
export interface HuggingFaceView { key_hint: string; who: string | null; ended: boolean }
export interface FoundLora {
  from: 'civitai' | 'huggingface'; name: string; by: string; page: string; downloads: number; license: string; gated: boolean; about: string; tags: string[]; terms: string[]; pictures: string[]; words: string;
  /** For the download, its name, bytes (0 = not known), its id once it is here. */
  files: [string, string, number, string][];
}
/** A language model on Hugging Face, for Ollama and LM Studio. */
export interface FoundModel {
  id: string; name: string; by: string; page: string; downloads: number; license: string; context: number; parameters: number; services: Service[];
  sizes: { tag: string; size: number; fit: 'fits' | 'slower' | 'too_big' | '' }[]; best: string;
}
/** With scores (rated.rs): `knows` = NatInt, `free` = UGI, `answers` out of 10; null = not measured. */
export interface RatedModel {
  id: string; name: string; by: string; page: string; uncensored: boolean; parameters: number; services: Service[]; knows: number | null; free: number | null; answers: number | null;
  original: string; original_knows: number | null; date: string; sizes: FoundModel['sizes']; best: string;
}
export interface RatedView { at: number; models: RatedModel[]; source: string; source_page: string; scores_page: string; problem: string }
export interface LoraWanted { from: FoundLora['from']; base: string; words: string; tag: string; newest: boolean; next: string }
export interface LorasView { loras: Lora[]; bases: [string, string][]; folder: string; /** Each with its kind and what it is good for. */ models: [string, string, string][] }
export interface Found { preset: string; name: string; models: number }
export interface Row {
  at: number; app: string; provider: string; model: string; alias: string | null; kind: Service; status: number; error: string;
  attempts: number; first_ms: number | null; total_ms: number; input: number | null; output: number | null; cached: number | null;
  reasoning: number | null; units: number | null; unit: string | null; cost_nano: number | null; cost_from: string;
}
export interface Sum {
  name: string; requests: number; errors: number; input: number; output: number; cost_nano: number; unknown: number;
}
export interface Report { total: Sum; by_day: Sum[]; by_app: Sum[]; by_provider: Sum[]; by_model: Sum[]; by_kind: Sum[]; over_time: UsagePart[] }
/** `at`: a day, or an hour "00" to "23" when only today was asked for. */
export interface UsagePart extends Sum { at: string }
export interface UsageFilter { days: number; app?: string; provider?: string; split?: 'model' | 'app' | 'provider' }
export type Played =
  | { event: 'start'; status: number; content_type: string; model: string; attempts: number }
  | { event: 'text'; text: string }
  | { event: 'data'; base64: string }
  | { event: 'end'; row: Row | null };

/** A model that is in memory now. `held`: bytes, 0 when the program does not tell. */
export interface Loaded { engine: string; id: string; name: string; program: string; about: string; held: number; ram: number }
export interface Status { card: { name: string; total: number; used: number } | null; loaded: Loaded[]; programs: { name: string; held: number }[]; rest: number }
/** One step of the Hub. `app`: the program that asked, '' for the Hub's own work. */
/** src-tauri/src/downloads.rs. `size` 0 = not known. */
export interface Download {
  id: number; at: number; ended: number | null; name: string; key: string; kind: 'model' | 'voice' | 'hearing' | 'tool' | 'update'; from: string; folder: string;
  done: number; size: number; state: 'now' | 'done' | 'failed' | 'stopped'; problem: string; note: string; waiting: boolean; can_stop: boolean;
}
/** How far a picture or a video is. */
export interface Progress { stage: 'loading' | 'making' | 'finishing'; percent: number; step: number; steps: number; part: number; parts: number; left_ms: number | null }
export interface Doing { progress?: Progress | null; id: number; at: number; text: string; app: string; state: 'now' | 'done' | 'failed' | 'stopped'; took_ms: number; kind: '' | Service; model: string; waits: boolean }
