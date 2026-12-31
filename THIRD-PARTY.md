# Parts by others inside the program

The program contains these files unchanged, besides the libraries named in `package.json` and `src-tauri/Cargo.toml`:

| Part | For | Licence |
|---|---|---|
| [@ricky0123/vad-web](https://github.com/ricky0123/vad) | hearing when somebody speaks | ISC |
| [Silero VAD](https://github.com/snakers4/silero-vad), the model in it | the same | MIT, Copyright (c) 2020-present Silero Team |
| [ONNX Runtime Web](https://github.com/microsoft/onnxruntime) | runs that model | MIT, Copyright (c) Microsoft Corporation |

uv, Node.js and edge-tts are not inside: they are downloaded from their own makers when you ask for them. So is all that the voices and
the hearing of this computer need, and it runs as a program of its own:

| Part | Licence |
|---|---|
| [kokoro-onnx](https://github.com/thewh1teagle/kokoro-onnx), the model [Kokoro-82M](https://huggingface.co/hexgrad/Kokoro-82M) | MIT, Apache-2.0 |
| [Pocket TTS](https://github.com/kyutai-labs/pocket-tts), its model and [voices](https://huggingface.co/kyutai/tts-voices) by Kyutai | MIT; the model CC-BY-4.0, the voices CC-BY-4.0 or CC0 |
| [Piper](https://github.com/OHF-Voice/piper1-gpl), its [voices](https://huggingface.co/rhasspy/piper-voices) | GPL-3.0-or-later; every voice has its own |
| [onnx-asr](https://github.com/istupakov/onnx-asr), the model [Parakeet TDT 0.6B v3](https://huggingface.co/nvidia/parakeet-tdt-0.6b-v3) by NVIDIA | MIT, CC-BY-4.0 |
| [Whisper large-v3-turbo](https://huggingface.co/openai/whisper-large-v3-turbo) by OpenAI, on Windows [for whisper.cpp](https://huggingface.co/ggerganov/whisper.cpp), else [as ONNX](https://huggingface.co/onnx-community/whisper-large-v3-turbo) | MIT |
| [whisper.cpp](https://github.com/ggml-org/whisper.cpp), and its [build with Vulkan](https://github.com/spasimirkirov/whisper-vulkan) | MIT |
| [transcribe.cpp](https://github.com/handy-computer/transcribe.cpp), the model [Cohere Transcribe 2.0 Nano](https://huggingface.co/handy-computer/cohere-transcribe-2.0-nano-gguf) by Cohere | MIT, Apache-2.0 |
| [ONNX Runtime](https://github.com/microsoft/onnxruntime) | MIT |
| [espeak-ng](https://github.com/espeak-ng/espeak-ng), which reads the letters for Kokoro and Piper | GPL-3.0-or-later |
| NVIDIA's CUDA and cuDNN libraries, only with "NVIDIA (CUDA)" | NVIDIA's own terms |
