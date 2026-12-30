# Pictures with ComfyUI

**Providers › ComfyUI.** The Hub makes pictures with your own [ComfyUI](https://www.comfy.org/), for every
program that asks for one.

1. The Hub looks for the copies on this computer: **Comfy Desktop** (new and old), the **portable** one, or one installed by hand (with a
   `venv`). Press **Use this one**, or type the folder of another.
2. The models it can use are turned on. What you add to ComfyUI later is turned on by itself while it runs. Under **Get a model** there are more: each says how big it is and whether it fits this
   computer. The files are checked and put in ComfyUI's own models folder; nothing that is there is replaced.
3. Choose the one in use under **Pictures**, or let programs ask for it by its name.

ComfyUI does not have to run: the Hub starts it without a window at the first picture and ends it after 15 quiet minutes. One
that you started yourself is used as it is and never closed. When less than half of the graphics card is free, the language
models of the Hub are unloaded first; they come back at the next question.

## What it can use

Stable Diffusion checkpoints (1.5, XL), FLUX.1, FLUX.2 Klein 4B, FLUX.3 Klein, Z-Image, Qwen Image, Qwen Image 2.1, Qwen Image
Edit and Anima. A model that lacks its text encoder or VAE is named on the page, with the file it needs. FLUX.3 Klein must be
downloaded by hand: its licence has to be accepted on Hugging Face.

## From the chat

In the Playground say what you want to see, such as "draw my dog as an anime hero". The chat model looks at what is ready, and
when something better is needed it proposes a model from the list. You see its size and licence, and nothing is downloaded
before you press **Yes**. You can also give it the address of a `.safetensors` checkpoint of Stable Diffusion 1.5 or XL on
Hugging Face; nobody at Omni AI Hub has checked such a model, and it says so. The chat model must be able to use tools; most of the newer ones are.

The pictures are kept in a folder for each chat: **Open Generated Images**. [Videos](videos.md) work the same way.

## Your own workflow

In ComfyUI choose **File › Export Workflow (API)**, then **Add a workflow** in the Hub. It becomes the model
`comfyui/workflow/<name>`. The Hub finds where the prompt, the size, the seed and the pictures go. To say it yourself write
`%prompt%`, `%negative%`, `%width%`, `%height%` or `%seed%` in the workflow.

## For programs

`POST /v1/images/generations` as with every provider. ComfyUI also takes `seed`, `steps`, `cfg` and `negative_prompt`.

`POST /v1/images/edits` changes a picture: as OpenAI's form (`image` or `image[]`), or as JSON:

```json
{"model": "comfyui/flux-2-klein-4b", "prompt": "make the coat red", "images": [{"image_url": "data:image/png;base64,..."}]}
```

A link to a picture is refused: send the picture itself. Masks are not supported. FLUX.2 Klein keeps the shape of the first
picture and does not follow `size`: send the picture in the shape you want.

Tried so far: against a server that answers as ComfyUI 0.43 does. The workflows follow ComfyUI's own templates.
