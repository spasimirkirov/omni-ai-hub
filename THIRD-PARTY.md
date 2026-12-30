# Parts by others inside the program

The program contains these files unchanged, besides the libraries named in `package.json` and `src-tauri/Cargo.toml`:

| Part | For | Licence |
|---|---|---|
| [@ricky0123/vad-web](https://github.com/ricky0123/vad) | hearing when somebody speaks | ISC |
| [Silero VAD](https://github.com/snakers4/silero-vad), the model in it | the same | MIT, Copyright (c) 2020-present Silero Team |
| [ONNX Runtime Web](https://github.com/microsoft/onnxruntime) | runs that model | MIT, Copyright (c) Microsoft Corporation |

llama.cpp, stable-diffusion.cpp, uv and Node.js are not inside: they are downloaded from their own makers when you ask for them.
