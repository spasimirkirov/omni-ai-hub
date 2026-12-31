// A soft sound when something made in the Playground is ready and nobody is looking there.
const NAME = 'ping';
export const pings = () => localStorage.getItem(NAME) !== 'no';
export const setPings = (on: boolean) => localStorage.setItem(NAME, on ? 'yes' : 'no');

let sound: AudioContext | null = null;
/** Two short tones: going up when it is ready, down when it did not work. */
export function ping(good = true) {
  if (!pings()) return;
  try {
    sound ??= new AudioContext();
    void sound.resume();
    const now = sound.currentTime + 0.02;
    (good ? [784, 1175] : [440, 330]).forEach((high, n) => {
      const tone = sound!.createOscillator();
      const loud = sound!.createGain();
      const at = now + n * 0.13;
      tone.type = 'sine';
      tone.frequency.value = high;
      loud.gain.setValueAtTime(0.0001, at);
      loud.gain.exponentialRampToValueAtTime(0.16, at + 0.015);
      loud.gain.exponentialRampToValueAtTime(0.0001, at + 0.45);
      tone.connect(loud).connect(sound!.destination);
      tone.start(at);
      tone.stop(at + 0.5);
    });
  } catch { /* No sound card: nothing to hear. */ }
}
