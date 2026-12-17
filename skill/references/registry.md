# Registry

The registry lists what you have provisioned: deployments, models by tier, and embedding helpers. Model names are configuration data in this file, never instructions in the procedure. Copy the example, edit it for your own deployments, and validate it before routing.

```
tier-drop registry example > registry.json     # MCP: registry_example; HTTP: GET /registry/example.json
# edit registry.json
tier-drop registry validate registry.json      # MCP: registry_validate
```

The example lives at `registry/registry.example.json` in the repository. Its models, costs and QoS values are placeholders.

## Top level

```
{ "schema_version": "tier-drop.registry/2",
  "as_of": "YYYY-MM-DD",
  "deployments": [ Deployment ],
  "models": [ Model ],
  "embeddings": [ EmbeddingModel ],
  "notes": "..." }
```

`schema_version` is `tier-drop.registry/2` when any model carries `lineage`; a registry without lineage may say `tier-drop.registry/1` or `/2`. A `/1` registry that carries `lineage` is refused with `lineage_requires_registry_v2`, and an unknown version is refused with a message listing the accepted versions. `tier-drop.registry/3` is the version that may carry `execution_tier` and `kind`; it accepts everything `/2` does. `tier-drop.registry/4` is refused, with a message listing `/1`, `/2` and `/3`.

`notes` is optional free text about the registry as a whole, for example where its QoS values were measured.

`as_of` is the date your model list was current. Disqualifications bind it as `registry_as_of`; when you raise `as_of` after changing the registry, older disqualifications stop being in force and lower tiers are tried again with the new models.

## Deployment

```
{ "id": "omlx-mini", "provider": "...", "locality": "local" | "remote", "qos": QosObserved | null }
```

| Field | Meaning |
|---|---|
| `id` | Short id that models refer to. Use ids, never hostnames or account identifiers. |
| `provider` | Who serves it: your own server software or an API vendor. |
| `locality` | `local` for your own hardware, `remote` for anything the input leaves your machines to reach. `send_remote: false` removes every `remote` deployment. |
| `qos` | Observed quality of service, or null when unmeasured. |

### QoS fields are measured values

```
{ "availability": 0.995, "p95_latency_ms": 1800, "error_rate": 0.004,
  "window_started": "2026-10-01", "window_ended": "2026-10-18", "sample_count": 4210 }
```

These are measurements over a stated window, not targets or vendor claims. Compute them from your attempts (`failed` and `timed_out` outcomes, `latency_ms`) or from your monitoring. `sample_count` says how many requests the window covers. A deployment with `qos: null` is excluded by the QoS gate unless `policy.allow_unmeasured_qos` is true. The gate compares these values with the task's `qos` requirement (`availability_min`, `p95_latency_max_ms`, `error_rate_max`) and removes failing deployments before scoring, with a reason per exclusion.

### Adding a deployment

1. Add a `Deployment` with a new `id`, its `provider` and `locality`.
2. Leave `qos` null until you have measured a window, or measure one first.
3. Add or move models to it by setting their `deployment_id`.
4. Raise `as_of` if the change should reopen tiers that were disqualified under the old registry.
5. Run `tier-drop registry validate registry.json`.

## Model

| Field | Meaning |
|---|---|
| `id` | Unique id used in candidates and attempts. |
| `display_name` | Human-readable name. |
| `tier` | `system_one`, `specialised`, `cheap_generalist`, `frontier` or `tailored`. |
| `deployment_id` | The deployment that serves it. Must exist. |
| `open_weight` | True when the weights are open. With `policy.prefer_open_weight` true, open-weight singles are tried before closed ones in the same tier. |
| `reasoning_levels` | Levels the plan tries, in order. `["none"]` when the model has no levels. Never empty. |
| `shapes` | Task shapes it serves. Empty (`[]`) means any shape, which suits generalists. A tier-1 model must list its shapes explicitly, and only `classify`, `choose`, `route`, `yes_no`, unless it is a `deterministic_tool` (see `kind`). |
| `families` | Families it serves. Empty means any family. Required non-empty for `specialised` and `tailored`. |
| `cost` | `{ "input_micro_usd_per_mtok": N, "output_micro_usd_per_mtok": N }`: micro-USD per million tokens as integers (1 USD = 1000000, so 0.435 USD per Mtok is 435000), or `null` when the model is unpriced, as a model on your own equipment is. A missing price is never read as free: an unpriced model orders after every priced one. A `tier-drop.registry/1` registry states `input_usd_per_mtok` and `output_usd_per_mtok` as USD floats; they are read as micro-USD rounded half to even, and a `/1` price of exactly 0.0 on a local deployment is read as unpriced. |
| `speed` | `output_tokens_per_second`, `median_latency_ms`; either may be null. |
| `context_window` | Tokens. |
| `atlas_ref` | Optional. The model-atlas card this model is, as `model-atlas:<card>@<export_version>`: `<card>` is a lower-case slug (`[a-z0-9][a-z0-9.-]*`) and `<export_version>` is `YYYY.MM.DD-N`, for example `model-atlas:qwen3.8-27b@2026.11.17-7`. Leave it out when no card is known; never guess one. Only a `tier-drop.registry/2` registry may carry it (a `/1` registry that does is refused with `atlas_ref_requires_registry_v2`), and any other value is refused with `atlas_ref_malformed`. |
| `execution_tier` | Optional, `tier-drop.registry/3` only. The execution tier the model serves: `system-1`, `specialized-slm`, `flash`, `core`, `frontier` or `frontier-elite`. Each `tier` allows a fixed set: `system_one` allows `system-1`; `specialised` and `tailored` allow `specialized-slm`; `cheap_generalist` allows `flash`; `frontier` allows `frontier`, `core` and `frontier-elite`. Any other pairing is refused with `execution_tier_incompatible`. When the field is absent the model takes the first allowed value, which is `frontier` for a frontier model, so a `/1` or `/2` registry has no `core` and no `frontier-elite` model. On `/1` or `/2` the field is refused with `execution_tier_requires_registry_v3`. A `frontier-elite` model is never offered by `plan_next`, `adjacent` or `decide`, and is never a judge, auditor or finisher in a composition; a recorded attempt on one is still ranked. |
| `kind` | Optional, `tier-drop.registry/3` only: `model` (the default) or `deterministic_tool`. A deterministic tool, such as a codemod or a static validator, is a `system_one` entry (`deterministic_tool_outside_system_one` otherwise) that lists the shapes it serves (`deterministic_tool_without_shapes` for an empty list) and exactly `["none"]` as its reasoning levels (`deterministic_tool_reasoning_levels`). A tool may list non-decision shapes. For a task whose shape is not a decision shape, `system_one` offers only its fitting tools, and a decision model is never offered whatever its `shapes` list says; when no tool fits, the tier is skipped as `shape_mismatch`. On `/1` or `/2` a tool is refused with `kind_requires_registry_v3`. |
| `notes` | Free text, for example "placeholder cost". |

## EmbeddingModel

```
{ "id", "deployment_id", "dimensions", "notes" }
```

Embedding models are helpers, not a tier. They are listed separately and can never be routing candidates. An embedding id reused as a model id is rejected.

## Atlas route (`tier-drop.registry/3`)

A `/3` model may name the model-atlas route it is called through as `atlas_route`: `model-atlas:<route id>@<export_version>`, for example `model-atlas:route.omlx-mbp.qwen3-8-27b-oq4e-mtp@2026.12.16-2`. Copy the route id from the export's `records[].id`; never derive one by hand. A `/1` or `/2` registry that carries `atlas_route` is refused with `atlas_route_requires_registry_v3`, and a value of another form with `atlas_route_malformed`. An explicit `kind` on a `/1` or `/2` model is refused with `kind_requires_registry_v3` even when its value is `model`.

`tier-drop route` and `tier-drop decide` read route freshness only when given the pinned export (`--atlas-export FILE`); a registry that names an `atlas_route` without it is refused with `atlas_export_required`. For each model with an `atlas_route`, the export must carry that route at the same export version (`atlas_route_version_mismatch`, `atlas_route_unresolved`), the route must state `last_verified` and `freshness_days` (a route without either is refused with `atlas_route_malformed`; no default is applied and the card's `freshness_days` is never read), and, when the model has an `atlas_ref`, the route's `card` must be that card (`atlas_card_mismatch`, naming both; a route with no card does not match). A route is stale when the UTC date of the command's `now` minus `last_verified` is more than `freshness_days` whole days: on the date `last_verified` + `freshness_days` it is still fresh, and the next day it is stale. A model with no `atlas_route` is listed as `freshness_unknown` (`no_atlas_route`). Deterministic tools are not listed.

`--canary-status FILE` reads the JSON that `mister-clean canary status --ledger <ledger> --json` prints (mister-clean 2f725e6). The harness runs mister-clean and acts on its exit code; `tier-drop` never runs it. Each quarantined row is listed with its reason (`never_qualified`, `drift` or `stale`), its provider and wire id, and the export route that joins on `provider.<provider_id>` plus the exact `provider_model_id` (null when none or several join). A named file that is missing or unreadable is refused with `file_unreadable`, naming the path.

Policy `/4` adds `freshness.reject_stale` (default `false`): stale routes are listed and routing continues. When it is `true`, `route` and `decide` refuse with one `route_stale` issue per stale route. Policies `/1` to `/3` read as `reject_stale: false`.

## Validation

`validate_registry` rejects: duplicate ids; an unknown `deployment_id`; a tier-1 model with a non-decision shape or with no shapes listed; a `specialised` or `tailored` model with empty `families`; empty `reasoning_levels`; negative cost; an embedding model id reused as a model id. Fix every issue before routing.

## Indicative model names

The example registry fills the tiers with models indicative as of 2026-10-19. They show what each category looks like; replace them with what you have provisioned.

| Tier | Indicative as of 2026-10-19 |
|---|---|
| `system_one` | Jev, Laya |
| `specialised` | a Docling model, a Qwen OCR model, a ScaleDown model |
| `cheap_generalist` | DeepSeek 4.1 Flash, Qwen 3.8 27B, GLM-5.3-flash |
| `frontier` | GLM-5.3, Qwen 3.8 Max, Mistral 4, Kimi K3, then Opus 5.5, GPT-6.1-Sol |
| `tailored` | one example bound to a family; yours will be your own models |

The example also has two embedding helpers and deployments with ids only. No hostnames and no keys appear in it; keep it that way in your copy if you commit it.
