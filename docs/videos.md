# Videos

**On this computer**, free, with your [ComfyUI](comfyui.md): Wan 2.2 5B, from words or from a picture (18 GB), Wan 2.2 14B from a picture or from words (38 GB each), or the small Wan 2.1 1.3B from words (10 GB). Get them under **Providers ›
ComfyUI**, alone or as a [pack with LoRAs](comfyui.md#video-packs). If ComfyUI has the bigger Wan 2.2 14B (image to video, its two files), the Hub uses that one too, with
the lightx2v LoRAs for four steps when they are there. It starts from a picture: when you give none, one of your picture models
makes it first. Its videos are at most five seconds, usually 832x480. In the Playground choose a picture under **Video**, or a video to go on
from its last moment. In the chat just say what should happen: "make a film of it, the fox runs away". The videos are kept in a folder for each chat: **Open Generated
Videos**. A few seconds take minutes; a card with 12 GB or more is recommended.

Others, such as LTX, Wan with a first and a last picture or HunyuanVideo, come as ready workflows: **Providers › ComfyUI › Get workflows**, under **Text to Video**, **Image to Video** and **First + Last Frame**. The Hub downloads
all that one needs. [How it works](comfyui.md#get-workflows)

On the right in the Playground you choose what to make, and see at once its size, seconds and pictures a second, and how long the same took the last time:

- **Quick clip**: a small one of two seconds. On an RTX 5080 with 16 GB, Wan 2.2 14B with the LoRAs for four steps made one in 24 to 40 seconds.
- **Quick test**, **Phone**, **Wide** and **Best quality**, or **Custom** with a width, a height, seconds, pictures a second, steps and CFG of your own. Only what the model takes is shown.
- A warning comes when it is more than the model was made for: time grows much faster than the size and the seconds, and the picture often gets worse.

While it is made you see the step, the percent and about how much is left, also under **Active Tasks**.

**At a provider**, such as OpenRouter: one can cost a few dollars, so the chat asks every time.

## For programs

```
POST /v1/videos               {"model": "...", "prompt": "..."}   gives an id
GET  /v1/videos/{id}          "status": queued, in_progress, completed or failed
GET  /v1/videos/{id}/content  the video
POST /v1/videos/{id}/cancel   stops one that is made on this computer
```

Models on this computer also take `quick` ([a small clip, fast](connect.md#a-quick-clip-from-a-picture)), `size` ("1280x704"; left out, it has the shape of the first picture), `seconds` (1 to 10, usually 3), `fps` (8 to 30, usually what the model was taught at), `image` (the first picture, as a `data:`
address) or `images` (when a workflow needs several, in their order), `seed`, `steps`, `cfg`, `negative_prompt` and `loras`. What a model takes says
[`GET /v1/hub/models/options`](connect.md#what-can-be-set-for-a-model). Their last ten videos stay in the memory until the Hub is closed, so fetch
a video when it is ready. ComfyUI also keeps its own copy in its output folder.
