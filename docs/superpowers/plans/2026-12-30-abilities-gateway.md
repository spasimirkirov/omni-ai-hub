# Abilities in the gateway: plan of the first part

**Goal:** a request without a model is answered by the model chosen for its ability; programs can list providers and models by name.
**Spec:** `docs/superpowers/specs/2026-12-30-abilities-menu-design.md`. The menus, the short addresses, the Playground,
Basalt's page and the choice for one program are later parts.

- [x] **Setup file** (`config.rs`): `Config.uses: BTreeMap<String, Vec<String>>`, ability -> model in use, then backups.
      `ability_named(name)`, `can(model, ability)`, `use_for(ability, models)` (turns them on), `fill_uses(provider)`
      (empty abilities only, never video, no backup), `prune_uses()`. A file without `uses` is filled once, local first.
- [x] **Routing** (`routing.rs`): no model, or an ability's name -> the choice. Pictures -> vision. Vision and decision
      without a choice -> chat's. A user's own name wins. A named unknown model stays an error. Not under `--serve`.
- [x] **Lists** (`server.rs`): ability names in `/v1/models`; `?search=` and `?service=` there;
      `GET /v1/providers` (id, name, local, services, how many models) and `GET /v1/providers/{id}/models`, both with the
      same two. Only what the program may use; never an address or a key.
- [x] **Window** (`hub.rs`): saving a provider prunes and fills, deleting prunes; `uses` in `load`; command `use_model`.

**Review focus:** a program limited to some models; a chosen model that was turned off or deleted; a picture when the
chat model cannot see; an old setup file; search with capitals or several words.
