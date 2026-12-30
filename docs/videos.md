# Videos

**On this computer**, free: Wan 2.2 5B, from words or from a picture. Get it under **Providers › This computer › Pictures and
videos, with Stable Diffusion** (about 13 GB), or for your ComfyUI under **Providers › ComfyUI** (about 18 GB). In the chat just say
what should happen: "make a film of it, the fox runs away". The videos are kept in a folder for each chat: **Open Generated
Videos**. A few seconds take minutes; a card with 12 GB or more is recommended.

**At a provider**, such as OpenRouter: one can cost a few dollars, so the chat asks every time.

## For programs

```
POST /v1/videos               {"model": "...", "prompt": "..."}   gives an id
GET  /v1/videos/{id}          "status": queued, in_progress, completed or failed
GET  /v1/videos/{id}/content  the video
POST /v1/videos/{id}/cancel   stops one that is made on this computer
```

Models on this computer also take `size` ("1280x704"), `seconds` (1 to 10, usually 3), `image` (the first picture, as a `data:`
address), `seed`, `steps`, `cfg` and `negative_prompt`. Their last ten videos stay in the memory until the Hub is closed, so fetch
a video when it is ready. ComfyUI also keeps its own copy in its output folder.
