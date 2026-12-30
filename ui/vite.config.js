import { readFileSync } from 'node:fs';
import tailwindcss from '@tailwindcss/vite';
import react from '@vitejs/plugin-react';
import { defineConfig } from 'vite';

/** What hearing speech needs (Silero, onnxruntime) comes with the program, not from a CDN. */
const VAD = {
  'vad.worklet.bundle.min.js': ['@ricky0123/vad-web', 'text/javascript'],
  'silero_vad_v5.onnx': ['@ricky0123/vad-web', 'application/octet-stream'],
  'ort-wasm-simd-threaded.mjs': ['onnxruntime-web', 'text/javascript'],
  'ort-wasm-simd-threaded.wasm': ['onnxruntime-web', 'application/wasm'],
};
const read = (name) => readFileSync(new URL(`../node_modules/${VAD[name][0]}/dist/${name}`, import.meta.url));
const vad = {
  name: 'vad-files',
  generateBundle() { for (const name of Object.keys(VAD)) this.emitFile({ type: 'asset', fileName: `vad/${name}`, source: read(name) }); },
  configureServer(server) {
    server.middlewares.use((request, response, next) => {
      const name = /^\/vad\/([^?]+)/.exec(request.url ?? '')?.[1];
      if (!name || !Object.hasOwn(VAD, name)) return next();
      response.setHeader('content-type', VAD[name][1]);
      response.end(read(name));
    });
  },
};

export default defineConfig({
  plugins: [react(), tailwindcss(), vad],
  clearScreen: false,
  server: { port: 5173, strictPort: true },
  build: { outDir: 'dist', emptyOutDir: true, target: 'es2022', sourcemap: false },
});
