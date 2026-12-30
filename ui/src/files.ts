// Pictures and videos as the window shows them.

export function readFile(file: Blob): Promise<string> {
  return new Promise((resolve, reject) => {
    const reader = new FileReader();
    reader.onload = () => resolve(String(reader.result));
    reader.onerror = () => reject(new Error('The file could not be read'));
    reader.readAsDataURL(file);
  });
}

export const isPicture = (file: File) => /^image\/(png|jpeg|webp)$/.test(file.type);
export const isFilm = (path: string) => /\.(mp4|webm)$/.test(path);
export const dataUrl = (b64: string) => `data:image/${b64.startsWith('/9j/') ? 'jpeg' : b64.startsWith('UklGR') ? 'webp' : 'png'};base64,${b64}`;
export const urlOf = (path: string, b64: string) => (isFilm(path) ? `data:video/${path.endsWith('.webm') ? 'webm' : 'mp4'};base64,${b64}` : dataUrl(b64));

export async function sizeOf(url: string): Promise<{ width: number; height: number }> {
  const picture = new Image();
  picture.src = url;
  try { await picture.decode(); } catch { throw new Error('This picture could not be read'); }
  return { width: picture.naturalWidth, height: picture.naturalHeight };
}

/** The last picture of a video, so that the next one can go on from it. */
export async function lastFrame(url: string): Promise<string> {
  const film = document.createElement('video');
  const until = (event: string) => new Promise<void>((resolve, reject) => {
    const timer = setTimeout(() => reject(new Error('This video could not be read')), 15_000);
    film.addEventListener(event, () => { clearTimeout(timer); resolve(); }, { once: true });
    film.addEventListener('error', () => { clearTimeout(timer); reject(new Error('This video could not be read')); }, { once: true });
  });
  film.muted = true;
  film.preload = 'auto';
  const ready = until('loadeddata');
  film.src = url;
  await ready;
  const there = until('seeked');
  film.currentTime = Math.max(0, film.duration - 0.05);
  await there;
  const canvas = Object.assign(document.createElement('canvas'), { width: film.videoWidth, height: film.videoHeight });
  canvas.getContext('2d')!.drawImage(film, 0, 0);
  return canvas.toDataURL('image/png');
}
