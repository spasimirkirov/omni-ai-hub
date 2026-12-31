// The only way the page reaches the setup: the app's own commands (src-tauri/src/hub.rs).
// A provider's key never comes back here, only its last four characters.
import { Channel, invoke } from '@tauri-apps/api/core';
import type {
  Alias, AppEntry, ModelFile, ModelFiles, Doing, Download, Status, ChatEntry, Shelf, CivitaiView, ComfyView, FoundLora, FoundModel, RatedView, LoraWanted, HuggingFaceView, LorasView, Takes, Market, MarketFlow, FlowPlan, FlowSource, OwnVoice, SpeechShelf, SpeechView, ToolDraft, ToolOffer, ToolSaid, ToolsView, Everything, Found, KeyChange, OfferedModel, Played, Preset, Program, Provider, ProviderDraft, Report, Row, Service, UsageFilter,
} from './types.ts';
import type { Speaking } from './voices.ts';

export const catalog = () => invoke<{ presets: Preset[]; default_port: number }>('catalog');
export const load = () => invoke<Everything>('load');
export const saveProvider = (draft: ProviderDraft, key: KeyChange) => invoke<Provider>('save_provider', { draft, key });
export const deleteProvider = (id: string) => invoke<void>('delete_provider', { id });
export const fetchModels = (draft: ProviderDraft, key: KeyChange) => invoke<OfferedModel[]>('fetch_models', { draft, key });
export const quickAdd = (preset: string, key: string) => invoke<Provider>('quick_add', { preset, key });
/** Ends when the browser came back, after `cancelSignIn`, or when nobody did anything for long. */
export const openrouterSignIn = () => invoke<Provider>('openrouter_sign_in');
export const cancelSignIn = () => invoke<void>('cancel_sign_in');
export const detectLocal = () => invoke<Found[]>('detect_local');
export const saveAlias = (oldName: string | null, alias: Alias) => invoke<void>('save_alias', { oldName, alias });
export const deleteAlias = (name: string) => invoke<void>('delete_alias', { name });
/** The model in use for an ability, then its backups. */
export const useModel = (ability: Service | 'compact', models: string[]) => invoke<void>('use_model', { ability, models });
export const switchModel = (ability: Service, model: string, on: boolean, offers: Service[]) => invoke<void>('switch_model', { ability, model, on, offers });
export const switchModels = (ability: Service, models: string[], on: boolean) => invoke<void>('switch_models', { ability, models, on });
export const comfyView = () => invoke<ComfyView>('comfy_view');
/** Starts the ComfyUI in this folder and turns on its models; '' uses the one that runs. */
export const comfyUse = (folder: string) => invoke<Provider>('comfy_use', { folder });
export const downloads = () => invoke<Download[]>('downloads');
export const downloadStop = (id: number) => invoke<void>('download_stop', { id });
export const downloadsClear = () => invoke<void>('downloads_clear');
export const downloadFolder = (id: number) => invoke<void>('download_folder', { id });
export const doings = () => invoke<Doing[]>('doings');
export const doingStop = (id: number) => invoke<void>('doing_stop', { id });
export const loadModel = (ability: Service, model: string) => invoke<void>('load_model', { ability, model });
export const status = () => invoke<Status>('status');
export const unload = (engine: string, id: string) => invoke<void>('unload', { engine, id });
export const comfySearch = () => invoke<number>('comfy_search');
export const comfyOpen = () => invoke<void>('comfy_open');
/** `refresh`: read it again from its sources; otherwise as it was read last. */
export const marketView = (refresh: boolean) => invoke<Market>('market_view', { refresh });
export const marketFind = (words: string) => invoke<MarketFlow[]>('market_find', { words });
export const workflowPlan = (source: FlowSource) => invoke<FlowPlan>('workflow_plan', { source });
/** Ends when everything is there. Gives the full name of the model. */
/** The model it became, or '' when it only works in the window of ComfyUI and was put there. */
export const workflowSetUp = (source: FlowSource) => invoke<string>('workflow_set_up', { source });
export const comfyRest = () => invoke<void>('comfy_rest');
/** Ends when the files are there: `comfyView` tells how far it is. Gives the name of the new model. */
export const comfyGet = (id: string) => invoke<string>('comfy_get', { id });
export const comfyCancel = (id: string) => invoke<void>('comfy_cancel', { id });
export const comfySaveWorkflow = (name: string, text: string) => invoke<void>('comfy_save_workflow', { name, text });
export const lorasView = () => invoke<LorasView>('loras_view');
export const modelOptions = (model: string) => invoke<Takes>('model_options', { model });
/** As base64; null when it has none. */
export const loraPicture = (id: string) => invoke<string | null>('lora_picture', { id });
export const loraPictureSet = (id: string, base64: string) => invoke<void>('lora_picture_set', { id, base64 });
export const loraSet = (id: string, chosen: { on: boolean; strength: number; words: string; base?: string }) => invoke<void>('lora_set', { id, chosen });
/** The user chooses files on this computer for one kind of model; nothing is given back when they close the window. */
export const lorasDelete = (ids: string[]) => invoke<void>('loras_delete', { ids });
export const loraAdd = (base: string) => invoke<{ id: string; for: string }[]>('lora_add', { base });
export const civitaiView = () => invoke<CivitaiView>('civitai_view');
export const civitaiSave = (address: string, key: string, remove = false) => invoke<string>('civitai_save', { address, key, remove });
export const civitaiSignIn = () => invoke<void>('civitai_sign_in');
export const hfView = () => invoke<HuggingFaceView>('hugging_face_view');
export const hfSave = (key: string) => invoke<string>('hugging_face_save', { key });
export const hfSignIn = () => invoke<void>('hugging_face_sign_in');
export const hfSignOut = () => invoke<void>('hugging_face_sign_out');
export const civitaiSignOut = () => invoke<void>('civitai_sign_out');
export const loraSearch = (wanted: LoraWanted) => invoke<{ found: FoundLora[]; next: string }>('lora_search', { wanted });
export const loraGet = (from: string, base: string, id: string) => invoke<string>('lora_get', { from, base, id });
export const lorasFolder = () => invoke<void>('loras_folder');
export const comfyLeftOver = () => invoke<ModelFile[]>('comfy_left_over');
export const comfyLeftOverDelete = (paths: string[]) => invoke<void>('comfy_left_over_delete', { paths });
export const comfyModelFiles = (id: string) => invoke<ModelFiles>('comfy_model_files', { id });
/** Only the files the user has seen and agreed to. */
export const comfyModelDelete = (id: string, paths: string[]) => invoke<void>('comfy_model_delete', { id, paths });
export const comfyDeleteWorkflow = (name: string) => invoke<void>('comfy_delete_workflow', { name });
/** Keeps what was made as a file, in a folder named by the start of the session. Gives its path. */
export const keepMade = (kind: 'images' | 'videos' | 'uploads', session: string, base64: string) => invoke<string>('keep_made', { kind, session, base64 });
export const speechView = (engine: string) => invoke<SpeechView>('speech_view', { engine });
export const speechShelf = (engine: string, language: string) => invoke<SpeechShelf>('speech_shelf', { engine, language });
export const speechGetVoices = (engine: string, language: string, voices: string[]) => invoke<void>('speech_get_voices', { engine, language, voices });
/** `voice` '': the whole language. */
export const speechDropVoice = (engine: string, language: string, voice: string) => invoke<void>('speech_drop_voice', { engine, language, voice });
/** Ends when it was tried there. */
export const speechRunOn = (engine: string, device: string) => invoke<void>('speech_run_on', { engine, device });
/** '' = found out from the recording. */
/** `auto`: without a voice in the request the Hub finds one for the language. */
export const voices = async (model: string): Promise<{ data: Speaking[]; auto: boolean }> => {
  const answer = await ask({ path: `/audio/voices?model=${encodeURIComponent(model)}` });
  const said = JSON.parse(answer.text) as { data?: Speaking[]; auto?: boolean };
  if (!said.data) throw new Error(problemIn(answer.text) || 'The voices could not be read.');
  return { data: said.data, auto: !!said.auto };
};
/** For everybody, in one language. '' = the Hub chooses. */
export const setVoice = (provider: string, language: string, voice: string) => invoke<void>('set_voice', { provider, language, voice });
/** Those of `ids` that are on, with their full names. */
export const modelsReady = (ids: string[]) => invoke<Record<string, string>>('models_ready', { ids });
export const modelsFind = (wanted: { service: string; words: string; newest: boolean; fits: boolean; next: string }) => invoke<{ found: FoundModel[]; next: string }>('models_find', { wanted });
export const modelsRated = (refresh: boolean) => invoke<RatedView>('models_rated', { refresh });
export const modelsLicences = (ids: string[]) => invoke<Record<string, string>>('models_licences', { ids });
export const modelGet = (id: string) => invoke<string>('model_get', { id });
export const ownVoices = () => invoke<OwnVoice[]>('own_voices');
export const learnVoice = async (name: string, file: File) => invoke<string>('learn_voice', { name, recording: await base64Of(file) });
export const forgetVoice = (id: string) => invoke<void>('forget_voice', { id });
export const speechLanguage = (language: string) => invoke<void>('speech_language', { language });
/** The programs that are open, and what they need now; null: they do not say. */
export const programsOpen = () => invoke<{ app: string; needs: string[] | null }[]>('programs_open');
/** Where a program wants the window to go; told once. */
export const going = () => invoke<string | null>('going');
export const toolsView = () => invoke<ToolsView>('tools_view');
/** What would be added; `toolsAdd` then adds it. */
export const toolsRead = (text: string) => invoke<ToolDraft[]>('tools_read', { text });
export const toolsAdd = (text: string) => invoke<string[]>('tools_add', { text });
export const toolsInstall = (offer: ToolOffer) => invoke<string>('tools_install', { offer });
/** A secret that is left out stays as it was. */
export const toolsSetUp = (id: string, values: Record<string, string>) => invoke<void>('tools_set_up', { id, values });
export const pickFolder = () => invoke<string | null>('pick_folder');
export const toolsBundle = (base64: string) => invoke<ToolOffer>('tools_bundle', { base64 });
export const base64Of = (file: Blob): Promise<string> => new Promise((resolve, reject) => {
  const reader = new FileReader();
  reader.onload = () => resolve(String(reader.result).split(',')[1] ?? '');
  reader.onerror = () => reject(new Error('The file could not be read'));
  reader.readAsDataURL(file);
});
export const toolsSearch = (words: string) => invoke<ToolOffer[]>('tools_search', { words });
export const toolsRemove = (id: string) => invoke<void>('tools_remove', { id });
/** Whether it starts together with the Hub. */
export const toolsAutoStart = (id: string, on: boolean) => invoke<void>('tools_auto_start', { id, on });
export const toolsSwitch = (id: string, on: boolean) => invoke<void>('tools_switch', { id, on });
export const toolsSet = (id: string, tool: string, on: boolean, allowed: boolean) => invoke<void>('tools_set', { id, tool, on, allowed });
export const toolsStart = (id: string) => invoke<void>('tools_start', { id });
export const toolsStop = (id: string) => invoke<void>('tools_stop', { id });
export const toolsSignIn = (id: string) => invoke<void>('tools_sign_in', { id });
export const toolCall = (call: number, id: string, tool: string, input: unknown, allow: 'ask' | 'once' | 'always') => invoke<ToolSaid>('tool_call', { call, id, tool, input, allow });
export const toolCallStop = (call: number) => invoke<void>('tool_call_stop', { call });
/** A picture kept by the Hub, as base64. */
/** Paths of the pictures and videos made in the Playground or given to it, the newest first. */
export const madeList = () => invoke<string[]>('made_list');
export const library = () => invoke<Shelf[]>('library');
export const readMade = (path: string) => invoke<string>('read_made', { path });
export const deleteMade = (path: string) => invoke<void>('delete_made', { path });
/** Opens it in the user's own program for such files, or shows it in its folder. */
export const fullScreen = (on: boolean) => invoke<void>('full_screen', { on });
export const showMade = (path: string, folder: boolean) => invoke<void>('show_made', { path, folder });
/** How many tokens the model can read, where somebody says. */
export const contextSize = (model: string) => invoke<number | null>('context_size', { model });
/** The sessions of the studio: `kept` is what saveSession was given, null for one that has only files. */
export const sessions = () => invoke<ChatEntry[]>('sessions');
export const readSession = <T,>(id: string) => invoke<{ paths: string[]; kept: T | null }>('read_session', { id });
export const saveSession = (id: string, kept: object) => invoke<void>('save_session', { id, kept });
export const deleteSession = (id: string) => invoke<void>('delete_session', { id });

export const chats = () => invoke<ChatEntry[]>('chats');
export const readChat = <T,>(id: string) => invoke<T>('read_chat', { id });
export const saveChat = (id: string, chat: object) => invoke<void>('save_chat', { id, chat });
export const deleteChat = (id: string) => invoke<string[]>('delete_chat', { id });
export const openMade = (kind: 'images' | 'videos', session: string | null) => invoke<void>('open_made', { kind, session });
export const forgetUnknown = (model: string) => invoke<void>('forget_unknown', { model });
export const saveApp = (app: AppEntry) => invoke<AppEntry>('save_app', { app });
/** What the program has set for itself, for one ability. */
export const forgetSettings = (id: string, ability: Service) => invoke<void>('forget_settings', { id, ability });
export const deleteApp = (id: string) => invoke<void>('delete_app', { id });
export const appKey = (id: string) => invoke<string>('app_key', { id });
export const newKey = (id: string) => invoke<string>('new_key', { id });
export const answerWant = (id: number, allow: boolean, always = false) => invoke<void>('answer_want', { id, allow, always });
export const forgetWant = (id: number) => invoke<void>('forget_want', { id });
export const answerWish = (id: number, word: 'once' | 'always' | 'no') => invoke<void>('answer_wish', { id, word });
export const answerProgram = (id: number, allow: boolean) => invoke<void>('answer_program', { id, allow });
export const programs = () => invoke<Program[]>('programs');
export const openProgram = (id: string) => invoke<void>('open_program', { id });
export const setPort = (port: number) => invoke<void>('set_port', { port });
export const freePort = () => invoke<number>('free_port');
export const saveSettings = (change: { welcomed?: boolean; updatePrices?: boolean; lookForUpdates?: boolean; makeRoom?: boolean; oneChoice?: boolean; restMinutes?: number; speechThreads?: number }) => invoke<void>('save_settings', change);
export const updatePrices = () => invoke<void>('update_prices');
/** True when there is a newer version of the app. */
export const lookForUpdate = () => invoke<boolean>('look_for_update');
/** Ends only when it did not work: otherwise the app closes and the new one opens. */
export function installUpdate(onProgress: (done: number, total: number) => void): Promise<void> {
  const progress = new Channel<[number, number]>();
  progress.onmessage = ([done, total]) => onProgress(done, total);
  return invoke<void>('install_update', { progress });
}
export const setAutostart = (on: boolean) => invoke<void>('set_autostart', { on });
export const usageReport = (filter: UsageFilter) => invoke<Report>('usage_report', { filter });
export const usageRecent = (limit: number, of: { app?: string; provider?: string } = {}) => invoke<Row[]>('usage_recent', { limit, ...of });
export const usageClear = () => invoke<void>('usage_clear');
export const usageCsv = () => invoke<string>('usage_csv');
export const openLink = (url: string) => invoke<void>('open_link', { url });
export const quit = () => invoke<void>('quit');

export function errorText(error: unknown): string {
  if (typeof error === 'string') return error;
  return error instanceof Error && error.message ? error.message : 'Something went wrong';
}

export interface PlayRequest { path: string; json?: unknown; audio?: string; contentType?: string }
let plays = 0;

/** One request through the gateway. Returns a way to stop it; `done` ends when it is over. */
export function play(request: PlayRequest, onEvent: (event: Played) => void): { stop: () => void; done: Promise<void> } {
  const id = ++plays;
  const events = new Channel<Played>();
  // The command may be back before its last event is.
  const { promise: ended, resolve: end } = Promise.withResolvers<void>();
  events.onmessage = (event) => {
    onEvent(event);
    if (event.event === 'end') end();
  };
  const { contentType, ...rest } = request;
  return {
    stop: () => void invoke('play_stop', { id }),
    done: invoke<void>('play', { request: { id, content_type: contentType, ...rest }, events }).then(() => ended),
  };
}

export interface PlayAnswer { ok: boolean; status: number; text: string; base64: string; contentType: string; model: string; row: Row | null }

/** The whole answer at once. */
export async function ask(request: PlayRequest): Promise<PlayAnswer> {
  const answer: PlayAnswer = { ok: false, status: 0, text: '', base64: '', contentType: '', model: '', row: null };
  await play(request, (event) => {
    if (event.event === 'start') {
      Object.assign(answer, { ok: event.status < 300, status: event.status, contentType: event.content_type, model: event.model });
    } else if (event.event === 'text') answer.text += event.text;
    else if (event.event === 'data') answer.base64 = event.base64;
    else answer.row = event.row;
  }).done;
  if (!answer.ok) throw new Error(problemIn(answer.text) || `HTTP ${answer.status}`);
  return answer;
}

export function problemIn(text: string): string {
  try {
    const error = (JSON.parse(text) as { error?: { message?: string } | string } | null)?.error;
    return (typeof error === 'string' ? error : error?.message) ?? '';
  } catch {
    return '';
  }
}
