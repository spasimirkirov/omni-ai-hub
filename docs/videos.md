# Videos

**On this computer**, free, with your [ComfyUI](comfyui.md): Wan 2.2 5B, from words or from a picture. Get it under **Providers ›
ComfyUI** (about 18 GB). If ComfyUI has the bigger Wan 2.2 14B (image to video, its two files), the Hub uses that one too, with
the lightx2v LoRAs for four steps when they are there. It starts from a picture: when you give none, one of your picture models
makes it first. Its videos are at most five seconds, usually 832x480. In the Playground choose a picture under **Video**, or a video to go on
from its last moment. In the chat just say what should happen: "make a film of it, the fox runs away". The videos are kept in a folder for each chat: **Open Generated
Videos**. A few seconds take minutes; a card with 12 GB or more is recommended.

Others, such as LTX, Wan with a first and a last picture or HunyuanVideo, come as ready workflows: **Providers › ComfyUI › Get workflows**, under **Text to Video**, **Image to Video** and **First + Last Frame**. The Hub downloads
all that one needs. [How it works](comfyui.md#get-workflows)

On the right in the Playground are the settings: the shape, the seconds, the seed, steps and what should not be in it. Only what the model takes is shown.

**At a provider**, such as OpenRouter: one can cost a few dollars, so the chat asks every time.

## For programs

```
POST /v1/videos               {"model": "...", "prompt": "..."}   gives an id
GET  /v1/videos/{id}          "status": queued, in_progress, completed or failed
GET  /v1/videos/{id}/content  the video
POST /v1/videos/{id}/cancel   stops one that is made on this computer
```

Models on this computer also take `size` ("1280x704"), `seconds` (1 to 10, usually 3), `image` (the first picture, as a `data:`
address) or `images` (when a workflow needs several, in their order), `seed`, `steps`, `cfg`, `negative_prompt` and `loras`. What a model takes says
[`GET /v1/hub/models/options`](connect.md#what-can-be-set-for-a-model). Their last ten videos stay in the memory until the Hub is closed, so fetch
a video when it is ready. ComfyUI also keeps its own copy in its output folder.
