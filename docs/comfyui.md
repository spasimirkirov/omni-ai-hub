# Pictures with ComfyUI

**Providers › ComfyUI.** The Hub makes pictures with your own [ComfyUI](https://www.comfy.org/), for every
program that asks for one.

1. **Portable** or **Installed**, at the top: press the one you use. Comfy Desktop is found by itself. For a portable copy press
   **Search my disks** once, or show its folder; the Hub remembers it.
2. **Models** shows what is on the disk, also while ComfyUI rests. The first time all of them are turned on; what you add later is
   turned on by itself.
3. **Get models** has more: each says how big it is and whether it fits this computer. The files are checked and put in ComfyUI's
   own models folder; nothing that is there is replaced.
4. Choose the one in use under **Pictures**, or let programs ask for it by its name.

## Get workflows

**Providers › ComfyUI › Get workflows** is a catalogue of workflows from many places. Opening it reads only names and previews; nothing is
downloaded before you press **Download**.

| Source | What it has |
|---|---|
| [ComfyUI, official templates](https://github.com/Comfy-Org/workflow_templates) | hundreds, kept up to date by the makers of ComfyUI |
| [ComfyUI Hub](https://comfy.org/hub/) | shared by its community |
| GitHub | [Comfy-Org/workflows](https://github.com/Comfy-Org/workflows), [WanVideoWrapper](https://github.com/kijai/ComfyUI-WanVideoWrapper), [LTXVideo](https://github.com/Lightricks/ComfyUI-LTXVideo) |
| [Civitai](https://civitai.com) | the most downloaded ones. **Look in Civitai too** asks it for others with your words |

The list is kept on your computer. It is read again when it is older than a day, or when you press **Refresh catalog**. If a source does not
answer, what was read from it before stays. **Where from, and what is left out?** says how many each source has, how many you see, and why
the others are not there. From Civitai only those it marks as for everyone are listed.

**Finding one.** Choose what it does: Text to Video, Video Editing, Video Upscale, Frame Interpolation, Motion Transfer, Character
Replacement, Lip Sync, Video Extension, Audio to Video and more. The other filters are where it runs, the form of its model (GGUF, FP8,
INT8, low VRAM) and the source. They are folded: press **What**, **Where**, **Model** or **From** to open one. Any number can be pressed,
and a folded one says what is chosen in it.

| Mark | Meaning |
|---|---|
| Native GPU | its biggest part goes whole on your graphics card |
| GPU + RAM Offload | it works, but slower: a part waits in the memory of the computer |
| Unknown | nobody says how big it is. Open it, and the Hub asks for the size of every file |
| Incompatible | it needs a newer ComfyUI, or more memory than this computer has |
| Paid cloud | it runs on somebody's servers for money. Hidden until you press this filter |

These are estimates from the sizes of the files, not measurements.

**Look and set up** shows every file and add-on it needs, what is here already, the licences and the pages. Then one press, and the Hub gets
the files, checks each by its SHA-256 and puts it where ComfyUI looks for it. After that there are two ways:

- A workflow that takes only words and pictures becomes a model, `comfyui/workflow/<name>`, for the Playground and your programs. When it has a quick way
  (a "4 steps" or "Lightning" LoRA), the Hub turns it on.
- One that needs add-ons, a video, a sound or a mask, or that is paid, is put in the window of your ComfyUI, under **Workflows › Omni AI Hub**. The page
  says why.

**Add-ons (custom nodes)** are programs of other people, so the Hub does not install them. It shows what the
[registry of ComfyUI](https://registry.comfy.org) says about each, its licence and its page. Install them in ComfyUI with **Manager › Install missing
custom nodes**. A file whose place nobody tells is named too: you put it in its folder yourself.

Civitai gives the files of workflows only to people with an account: sign in or save a key under **Providers › LoRAs**.

**A workflow you found or made** is set up the same way: **Add a file** under **Image workflows** or **Video workflows**, or **Get what is missing** beside one you saved in ComfyUI. The Hub finds the files
whose addresses are written in it. A picture (`.png`) that ComfyUI saved holds its workflow and works too. If it needs nodes you do not have, the Hub names them and shows their
page; it does not install them, because they are programs of other people. Get them in ComfyUI, under **Manager**.

## Video packs

**Providers › ComfyUI › Video packs** joins a video model with LoRAs that go with it: camera moves, effects, movement and styles. What is inside is
looked up in Civitai when you open a pack. Take away what you do not want and press **Download**; what you have already is not downloaded again.

## Delete a model

**Delete** beside a model under **Models** removes its files from the disk for good, together with the LoRAs, the text encoder and the VAE only it uses. The whole list is shown
first, with sizes. What another model you have, or a saved workflow, uses stays; so does everything when you have a model the Hub does not know.
What earlier models left behind is shown on the same page: **Look and delete**.
A LoRA alone is deleted with the bin beside it, under **LoRAs**, or tick several, or a whole group with **Select all**, and press **Delete selected**. Models can be ticked and deleted together in the same way.

## LoRAs

**Providers › ComfyUI › LoRAs** lists the small files that teach a model a style, a character or a thing. The Hub reads from each file
which model it is for and shows it there; if it cannot tell, say so under **Change**. Turn one on and it is added to every picture made
with that kind of model, as strong as its slider says. Words a LoRA listens to are put before
the prompt. They are not added to workflows of your own: a workflow says itself what it uses.

**Your own LoRAs:** press **Add a LoRA** under the model it is for, and choose the `.safetensors` file on your computer. The same button is in the settings on the
right of the Playground. The Hub copies the file to your ComfyUI and leaves yours where it is. When the file itself says that it is for another model, it goes there. It is off until
you turn it on; write its trigger words under **Change**. **Open the folder** shows where they are, and files you put there yourself appear too.
A few LoRAs work only for new pictures, not for changing a picture you give: the settings say so beside them.

**Get LoRAs** finds new ones in Civitai and Hugging Face, for the kind of model you choose. The files are checked by their SHA-256 and
put in the folder of your ComfyUI. The row
of buttons shows only styles, characters, clothing and so on (Civitai only). The Hub remembers what you looked for and the page you were on, also after a restart. Press a card for its words, its tags and all that its maker allows. A new one is off until you turn it on. Looking around needs no key, but about half of the makers on
Civitai let only signed in people download: press **Sign in with Civitai** under **Providers › LoRAs**, or paste a free key there. The
sign-in lets the Hub look at models and download them, nothing else; tick **Stay connected** on the page of Civitai, or it lasts an hour. Both are kept in the safe place of your system and sent only to
Civitai; a key also to the address you wrote there. Shown are the ones the two sites mark as for everyone, without those that Civitai says are of real people, and none for undressing somebody. A press
on any picture shows it bigger, with the others of its maker.

Some makers on Hugging Face give a model only to people who signed in and agreed to their terms. Press **Sign in with Hugging Face** under
**Providers › LoRAs** (or paste a key that may only read), open the page of the model, agree there, and download it again. The same
sign-in is used when you give the chat the address of such a model. The Hub may only read public models with it, nothing private.

**For one picture:** in the Playground the settings on the right have your LoRAs. Turn one on and the next picture is made with it.
A switch, how strong it is, and its trigger words as little buttons are beside each. Only those that fit the model are shown, and what you choose is remembered. What is on under Providers stays as it is. Programs do the same with
[`loras` in their request](connect.md#10-pictures).

## When it runs

ComfyUI does not have to run: the Hub starts it without a window at the first picture and ends it after 15 quiet minutes. One
that you started yourself is used as it is and never closed. When less than half of the graphics card is free, the language
models of the Hub are unloaded first; they come back at the next question.

## What it can use

FLUX.1, FLUX.2 Klein 4B, FLUX.3 Klein, Z-Image, Qwen Image, Qwen Image 2.1, Qwen Image
Edit and Anima. A model that lacks its text encoder or VAE is named on the page, with the file it needs. FLUX.3 Klein must be
downloaded by hand: its licence has to be accepted on Hugging Face. The Hub does not offer Stable Diffusion any more; a checkpoint you put in
your ComfyUI yourself still works.

## From the Playground

**Pictures** makes a new picture, or changes one. On the left is everything you made or uploaded: press **New** for a new one, or choose a picture
and say what should change. The little **+** on others takes several at once. What was just made is chosen by itself.
When you make several at once, they are shown side by side: press the one you want to go on with.

**Settings**, on the right, holds the model, the shape and size, how many, your LoRAs, steps, CFG, the seed and what should not be in the picture. Only what the chosen model
takes is there, and it is remembered. Press the seed under a picture to use it again. The bar folds away with the button at its top. In a chat the same bar
sets what the chat makes; what is on **Auto** the chat chooses itself.

**Write my prompt better first** lets the chat model in use correct your words and put them in the English that picture models understand. Under the
picture you can read what it wrote. **Video** works the same way: it starts from the chosen picture, or goes on from the end of the chosen video.

## From the chat

In the Playground say what you want to see, such as "draw my dog as an anime hero". The chat model looks at what is ready, and
when something better is needed it proposes a model from the list. You see its size and licence, and nothing is downloaded
before you press **Yes**. The chat model must be able to use tools; most of the newer ones are.

Beside the message you see what it works on: the newest picture of the chat, another one you choose there, or **New picture**. The wand
beside it writes the whole prompt anew, in English, before you send it; press again and your own words are back.
You can also ask the chat to correct a prompt: it gives the whole one, in English.

The pictures are kept in a folder for each chat: **Open Generated Images**. [Videos](videos.md) work the same way.

## Your own workflow

**UI workflows** lists what you have saved in ComfyUI, with the files that are missing on this computer. **Open ComfyUI** opens it
in your browser. **Use in the Hub**, or **Get what is missing**, makes a model of a workflow for pictures or videos: `comfyui/workflow/<name>`, under **Image
workflows** or **Video workflows**. When you change it in ComfyUI later, delete it in the Hub and take it again.

A file works too: **Add a file** takes a workflow saved from ComfyUI in either form (**Save** or **Export (API)**), and a picture ComfyUI made.

The Hub finds where the prompt, the size, the seed and the pictures go. To say it yourself write `%prompt%`, `%negative%`,
`%width%`, `%height%` or `%seed%` in the workflow.

## For programs

`POST /v1/images/generations` as with every provider. ComfyUI also takes `seed`, `steps`, `cfg` and `negative_prompt`.

`POST /v1/images/edits` changes a picture: as OpenAI's form (`image` or `image[]`), or as JSON:

```json
{"model": "comfyui/flux-2-klein-4b", "prompt": "make the coat red", "images": [{"image_url": "data:image/png;base64,..."}]}
```

A link to a picture is refused: send the picture itself. Masks are not supported. FLUX.2 Klein keeps the shape of the first
picture and does not follow `size`: send the picture in the shape you want.

The workflows follow ComfyUI's own templates.
