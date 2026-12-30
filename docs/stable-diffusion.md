# Pictures without another program

**Providers › This computer › Pictures and videos, with Stable Diffusion.** Press **Get** beside a model. The first time the Hub also downloads
the engine, [stable-diffusion.cpp](https://github.com/leejet/stable-diffusion.cpp) (MIT), in the version that suits this computer:
about 1 GB for NVIDIA, 24 to 50 MB for the others. Everything is one fixed version and is checked after the download.

Or say in the chat of the Playground what you want to see: when a model is missing it proposes one and asks first.

| Model | For |
|---|---|
| Z-Image Turbo (small or full) | photos, people, text in the picture |
| FLUX.2 Klein 4B | fast; also changes pictures |
| SDXL, Animagine XL 4.0 | the classic with many styles; anime |
| Wan 2.2 5B | short [videos](videos.md) |

Your own Stable Diffusion checkpoints (1.5 and XL, `.safetensors`) work too: put them in the folder named on the page, in
`checkpoints`. The Hub reads which kind they are.

Or give the chat an address on Hugging Face: "get https://huggingface.co/owner/model/blob/main/file.safetensors". Only
`.safetensors` checkpoints of Stable Diffusion 1.5 and XL are taken. The Hub reads the start of the file first, shows size, owner
and licence, and asks. Nobody at Omni AI Hub has checked such a model.

- Programs ask for them as `stable-diffusion/<model>` at `/v1/images/generations` and `/v1/images/edits`, with `seed`, `steps`,
  `cfg` and `negative_prompt` too.
- The engine starts at the first picture and leaves the memory after 5 quiet minutes. When less than half of the graphics card is
  free, the language models of the Hub make room, and come back at the next question. Gaming mode ends it at once.
- Do you have ComfyUI? It can do more: [Pictures with ComfyUI](comfyui.md). The chat then downloads for ComfyUI.
