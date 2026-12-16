# Amendment 2026-12-15: registry/2 ships with atlas_ref and llm-serve deployment ids

Status: ordered by the owner on 2026-12-15 (relayed by the llm-serve PM; the order and its evidence are kept outside this repository). Binds slice S-21 / V-21. Builds on S-14 (registry/2, accepted on branch s14, unmerged) and the atlas customer amendment of 2026-11-01, whose planned bridge `atlas_ref: "model-atlas:<id>@<export_version>"` no code carries yet.

## Need

The four repositories that share model facts join on the model-atlas card id. This repository's only join from its model ids to card ids is prose in charter/STATE.md. Its example registry names deployments `local-mbp` and `local-mini`, while llm-serve, which owns what runs where, names the same endpoints `omlx-mbp`, `omlx-mini` and `ds4`.

## Rules

- `Model` gains an optional `atlas_ref`. Its form is `model-atlas:<card>@<export_version>`: `<card>` is a lowercase slug (`[a-z0-9][a-z0-9.-]*`), `<export_version>` is `YYYY.MM.DD-N`. Any other value is the issue `atlas_ref_malformed`, naming the model. `atlas_ref` is absent when no card is known; it is never guessed.
- A `tier-drop.registry/1` registry cannot carry `atlas_ref`, for the same reason it cannot carry `lineage`: the field arrived after /1 was published. The issue is `atlas_ref_requires_registry_v2`. registry/2 is not yet released, so it is extended here rather than versioned again.
- Model ids do not change. mister-clean's `tier_registry.model_id` joins on them.
- The example registry's deployments `local-mbp` and `local-mini` become `omlx-mbp` and `omlx-mini`. A deployment `ds4` is added only if the validator accepts a deployment no model uses; otherwise it is left out and recorded. Deployment ids stay ids, never hostnames.
- The example registry carries `atlas_ref` for the models with a card at the pinned export, each from a sourced mapping: `deepseek-4.1-flash` → `deepseek-v4.1-flash` and `qwen-3.8-27b` → `qwen3.8-27b` (PM-MODEL-ATLAS, flash-identity-1), and `glm-5.3-flash` → `glm-5.3-flash` (route `route.zai.glm-5-3-flash`: provider zai, the registry's deployment, with `provider_model_id` equal to the registry's model id). Every other model has no card at the pin and carries no `atlas_ref`.
- A test ties the example to the pin: every `atlas_ref` in the example names a card present in the vendored export and an `<export_version>` equal to the pinned version. A re-pin that leaves an example `atlas_ref` behind fails it.
- The example registry's ban on `http`, `://`, `www.`, `api_key`, `apikey`, `secret` and `@` holds for all text outside `atlas_ref` values.

## Consequence for the hosted MCP

Merging s14 brings the `lineage` and `adjacent` work to main before S-11 deploys it. The hosted Worker stays on the protocol of 2026-10-19 until S-11; until then the live Slice Zero comparison (`cargo test -p tier-drop-cli --test slice_zero -- --ignored`) is expected to fail on `lineage`, and CI, which does not run it, stays the gate. S-11 then deploys from main.
