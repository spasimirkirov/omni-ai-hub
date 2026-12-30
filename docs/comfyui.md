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

The easiest way to new things: **Providers › ComfyUI › Get workflows** shows the workflows that come with ComfyUI, each with a picture and what it does. The tabs are
**Text to Image**, **Image Edit**, **Upscale**, **ControlNet**, **Inpaint + Outpaint**, **Text to Video**, **Image to Video** and **First + Last Frame**. Press **Set up**. You see every file it needs, which ones you have already and how much is
left to download. One press more, and the Hub gets them, checks each by its SHA-256, puts it where ComfyUI looks for it and makes a model of the workflow. Then it is
in the Playground under **Model**, and programs can use it.

- Before anything is downloaded the Hub makes sure that it can run the workflow. Paid ones, those that need nodes of other people and those that work on a sound, a video or a mask painted by hand are not in the list.
- **Only what fits** hides what is too big for your graphics card to hold whole. Turn it off to see all: those work too, but slower.
- When a workflow has a quick way (a “4 steps” or “Lightning” LoRA), the Hub turns it on.
- The files come from Hugging Face. When the makers want an account, the window says so: [sign in](#loras) once.
- The list is that of your ComfyUI: update ComfyUI and there are more.

**A workflow you found or made** is set up the same way: **Add a file** under **Image workflows** or **Video workflows**, or **Get what is missing** beside one you saved in ComfyUI. The Hub finds the files
whose addresses are written in it. A picture (`.png`) that ComfyUI saved holds its workflow and works too. If it needs nodes you do not have, the Hub names them and shows their
page; it does not install them, because they are programs of other people. Get them in ComfyUI, under **Manager**.

## Video packs

**Providers › ComfyUI › Video packs** joins a video model with LoRAs that go with it: camera moves, effects, movement, styles, and for adults those from words. What is inside is
looked up in Civitai when you open a pack. Take away what you do not want and press **Download**; what you have already is not downloaded again.

## Delete a model

**Delete** beside a model under **Models** removes its files from the disk for good, together with the LoRAs only it can use. The whole list is shown first, with sizes. When another
model you have can use the same LoRAs, they stay. Text encoders and VAEs stay too.

## LoRAs

**Providers › ComfyUI › LoRAs** lists the small files that teach a model a style, a character or a thing. The Hub reads from each file
which model it is for and shows it there; if it cannot tell, say so under **Change**. Turn one on and it is added to every picture made
with that kind of model, as strong as its slider says. **Open the folder** is where new ones go. Words a LoRA listens to are put before
the prompt. They are not added to workflows of your own: a workflow says itself what it uses.

LoRAs for adults (18+) are hidden and not used until you sign in to Civitai (or save a key) and say that you are 18 and want them.
Sign out, and they are off again. The Hub knows them by their name and
notes, so it can miss one: mark it under **Change**. In the chat the model may choose one, but asks you each time. They are used for new pictures only, never for changing a picture you give, and
many models refuse them. Do not make such pictures of real people or of anybody under 18.

**Get LoRAs** finds new ones in Civitai and Hugging Face, for the kind of model you choose. The files are checked by their SHA-256 and
put in the folder of your ComfyUI. **SFW** and **NSFW** choose what you see: SFW is on, NSFW is off every time you open the page. The row
beside them shows only styles, characters, clothing and so on (Civitai only). The Hub remembers what you looked for and the page you were on, also after a restart. Press a card for its words, its tags and all that its maker allows. A new one is off until you turn it on. Looking around needs no key, but about half of the makers on
Civitai let only signed in people download: press **Sign in with Civitai** under **Providers › LoRAs**, or paste a free key there. The
sign-in lets the Hub look at models and download them, nothing else; tick **Stay connected** on the page of Civitai, or it lasts an hour. Both are kept in the safe place of your system and sent only to
Civitai; a key also to the address you wrote there. LoRAs of real people, for undressing somebody, or that join
young people with pictures for adults are never shown. The pictures of those for adults are blurred until you press the eye on them (the gear turns
this off until the Hub is started again); a press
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

Stable Diffusion checkpoints (1.5, XL), FLUX.1, FLUX.2 Klein 4B, FLUX.3 Klein, Z-Image, Qwen Image, Qwen Image 2.1, Qwen Image
Edit and Anima. A model that lacks its text encoder or VAE is named on the page, with the file it needs. FLUX.3 Klein must be
downloaded by hand: its licence has to be accepted on Hugging Face.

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
before you press **Yes**. You can also give it the address of a `.safetensors` checkpoint of Stable Diffusion 1.5 or XL on
Hugging Face; nobody at Omni AI Hub has checked such a model, and it says so. The chat model must be able to use tools; most of the newer ones are.

Beside the message you see what it works on: the newest picture of the chat, another one you choose there, or **New picture**. The wand
beside it writes your message better before you send it; press again and your own words are back.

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
