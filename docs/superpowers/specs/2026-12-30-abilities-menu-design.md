# Menus by ability

Status: approved by the owner on 2026-12-30, with the model as an optional override.

## Why
Quick and easy to use. Providers are registered in one place; after that a person thinks in abilities ("who talks,
who sees, who speaks"), not in providers. Programs ask for an ability and need not know which model answers.

## What the user sees
Left menu: Home · Providers · **Chat · Vision · Images · Voice · Hearing · Decisions** · Connections · Playground ·
Usage · Settings. Under each ability, in small text, the model in use. Embeddings, Rerank and Video are behind "More".

- **Providers**: two groups, Local and Cloud. A local engine opens its own page (speed, requests, slots, hardware,
  logs: see the design of local models).
- **An ability**: one list of the models that can do it. Each row has one switch (on: programs may use it) and
  "Use". The one in use is on top. Each row says local or online.

Three steps from nothing to working: add a provider, its recommended models are on, and every ability that had no
model gets one. Nobody has to open the ability menus unless they want something else.

- **Try it**: a button in every ability opens the Playground on that ability, with the model in use chosen.
  The Playground stays one page with a tab for each ability. New in it: a tab for Vision (today a picture is added in
  Chat) and one for `/generate`, and the microphone for Hearing (today only a file).

## Rules
- Adding a provider fills only empty abilities. It never changes a choice.
- Using a model also turns it on. Turning off the one in use asks which one takes over.
- A backup is optional and off. It is never set by itself: an online backup could send a private talk or picture out.
- Vision and Decisions without a choice of their own use the Chat model, when it can do it.
- The choice holds for every program. One program can get another choice in Connections, under "More".
- The switch is kept per model and ability, as `ModelEntry.services` already does. Saved setups stay as they are.

## Addresses
- The standard `/v1/...` addresses stay. `chat`, `vision`, `image`, `tts`, `stt`, `decision` work as model names there,
  because existing programs only know those addresses.
- `/chat`, `/vision`, `/image`, `/tts`, `/stt`, `/decision` are short ways to the same.
- **`model` is optional everywhere**, also at `/v1/...`. Left out or empty: the model in use for that ability answers.
  Given: exactly that model answers, as today. A given name that is unknown or not allowed stays an error; another
  model never answers silently in its place.
- `GET /v1/providers`: the providers that are set up, what each can do and how many models it gives.
  `GET /v1/providers/{id}/models`: its models. Both, and `/v1/models`, take `?search=` (part of a name) and `?service=`
  (`chat`, `vision`, `image`, `tts`, `stt`, `decision` ...). A program sees only what it may use.
- `/generate`: one text in, one text out, by the Chat model.
- Same key, permissions, limits and Usage as every other address. A user's own name that is already `chat` and so on
  wins. `/connect` and `--serve` do not change.

## Approaches considered
1. Every engine in the main menu: one click to each, but a long menu of things most people do not have.
2. Menus by origin (Local, Cloud) with a shared Models page: shorter, but the choice "who sees" stays hidden.
3. **Providers once, then menus by ability** (the owner's idea).

## Left out for now
The Models page goes away; "Your own names" moves to Settings.

## Order
1. The choice per ability and the names behind it. 2. The menus. 3. The short addresses. 4. The Playground. 5. Basalt's page.
