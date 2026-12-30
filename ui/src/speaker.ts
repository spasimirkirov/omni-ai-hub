import { sentences } from './chat.ts';

/** How many sentences are made while one is playing. */
const AHEAD = 2;

/** Says sentences one after another. The next ones are made while one plays, so there is no gap between them. */
export class Speaker {
  #waiting: string[] = [];
  #made: Promise<string | null>[] = [];
  #stop = new AbortController();
  #working: Promise<void> | null = null;
  #told = false;
  #make: (text: string) => Promise<string>;
  #play: (sound: string, signal: AbortSignal) => Promise<void>;
  #onError: (error: unknown) => void;

  constructor(make: (text: string) => Promise<string>, play: (sound: string, signal: AbortSignal) => Promise<void>, onError: (error: unknown) => void = () => {}) {
    this.#make = make;
    this.#play = play;
    this.#onError = onError;
  }

  say(text: string): void {
    this.#waiting.push(text);
    if (this.#working) return this.#fill();
    const { signal } = this.#stop;
    const working = this.#work(signal).finally(() => { if (this.#working === working) this.#working = null; });
    this.#working = working;
  }

  /** Until everything is said. */
  async quiet(): Promise<void> {
    while (this.#working) await this.#working;
  }

  stop(): void {
    this.#stop.abort();
    this.#stop = new AbortController();
    this.#waiting = [];
    this.#made = [];
    this.#working = null;
    this.#told = false;
  }

  #fill(): void {
    while (this.#made.length < AHEAD && this.#waiting.length) this.#made.push(this.#safely(this.#make(this.#waiting.shift()!), this.#stop.signal));
  }

  async #safely(work: Promise<string>, signal: AbortSignal): Promise<string | null> {
    try { return await work; } catch (error) {
      if (!this.#told && !signal.aborted) { this.#told = true; this.#onError(error); }
      return null;
    }
  }

  async #work(signal: AbortSignal): Promise<void> {
    for (this.#fill(); this.#made.length && !signal.aborted; this.#fill()) {
      const next = this.#made.shift()!;
      this.#fill();
      const sound = await next;
      if (signal.aborted) return;
      if (sound !== null) await this.#play(sound, signal).catch((error) => { if (!this.#told) { this.#told = true; this.#onError(error); } });
    }
  }
}

/** Cuts growing answers into sentences. `at` says which answer the text is of. */
export class Reader {
  private at = -1;
  private seen = 0;
  private rest = '';
  private readonly say: (sentence: string) => void;
  constructor(say: (sentence: string) => void) { this.say = say; }
  take(at: number, text: string) {
    if (at !== this.at) {
      this.end();
      this.at = at;
      this.seen = 0;
    }
    const [whole, rest] = sentences(this.rest + text.slice(this.seen), false);
    this.seen = text.length;
    this.rest = rest;
    whole.forEach(this.say);
  }
  /** Nothing more is written: what is left is said too. */
  end() {
    sentences(this.rest, true)[0].forEach(this.say);
    this.rest = '';
  }
  reset() { this.at = -1; this.seen = 0; this.rest = ''; }
}
