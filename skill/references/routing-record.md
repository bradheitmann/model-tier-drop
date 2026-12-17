# Routing record

Every routed task ends with one `RoutingDecision` appended to `<ledger_dir>/decisions.jsonl` by `tier-drop decide` (or returned by the MCP tool `decide`, which stores nothing). It answers four questions: which tiers were tried, why each lower tier was disqualified or skipped, which candidate won, and on what evidence.

Print its JSON Schema with `tier-drop schemas routing_decision`.

## Fields

| Field | Type | Meaning |
|---|---|---|
| `schema_version` | string | Record format version. Every ledger record carries one. This page describes `tier-drop.routing_decision/3`; `/1` and `/2` records still read, their `cost_usd` floats converted to micro-USD, and are never rewritten. |
| `decision_id` | string | `rd-` followed by the first 16 hex characters of SHA-256 over the `task_id` and the sorted ids of the attempts considered. The same inputs always give the same id. |
| `task_id` | string | The task this decision routes. Matches a line in `tasks.jsonl`. |
| `family` | string | The task's activity. Disqualifications are matched on it. |
| `ladder` | array of `Tier` | The tier order used for this task, from `ladder(task)`. |
| `tiers` | array | One entry per ladder tier, in ladder order (below). |
| `winner` | object or null | The chosen candidate and its evidence (below). Null when no tier has a qualified attempt. |
| `ranking` | array | Every qualified attempt across all tiers, lowest ladder tier first (below). |
| `unmeasured` | array | Answered attempts that clear every floor they report but lack a floor metric (below). Omitted when empty. |
| `unpriced` | array | The `attempt_id` of every ranked or unmeasured entry whose `cost_micro_usd` is `null`, in listed order. Omitted when empty. |
| `review` | `"strict"` or `{ "sampled": { "class", "decision_ref" } }` | The task's review profile, copied from the task. |
| `policy_sha256` | string | SHA-256 of the canonical policy used, so the decision can be reproduced. |
| `decided_at` | RFC 3339 UTC timestamp | The latest `recorded_at` among the attempts considered, or the task's `created_at` when there are none. The engine reads no clock. |
| `record_sha256` | string | SHA-256 of the canonical JSON of this record without this field. |

### `tiers[]`

| Field | Meaning |
|---|---|
| `tier` | The `Tier` value. |
| `status` | One of `disqualified`, `skipped`, `tried`, `selected` (below). |
| `refs` | Ids that justify the status: disqualification ids for `disqualified`, attempt ids for `tried`, only the winning attempt id for `selected`, empty for `skipped`. |
| `detail` | For `skipped`, the reason and its detail; otherwise one sentence on the status. |

Status values:

- `disqualified`: an in-force disqualification exists for the family and tier. `refs` holds the disqualification ids. This tier never supplies the winner, even if it has a passing attempt.
- `skipped`: the tier was not tried. `detail` gives a structural reason (`shape_mismatch`, `no_provisioned_candidates`, `no_qos_qualified_candidates`) or `not_tried` for an open tier above the winner that has no attempts.
- `tried`: attempts exist, but the tier neither won nor is disqualified.
- `selected`: the winner came from this tier. `refs` holds the winning attempt id only; the tier's other qualified attempts are in `ranking`.

`tailored` appears in `tiers` in one of three ways. Bound to the family with `policy.tailored_first` true: first, as a real tier. Bound with `tailored_first` false: last on the ladder, as a real tier. Not bound: it is not on the ladder and appears as a trailing `skipped` entry with `no_provisioned_candidates`.

Tiers above the selected one normally show `skipped` with `not_tried`. That is expected: the rule forbids trying a higher tier once a lower tier qualifies.

### `winner`

| Field | Meaning |
|---|---|
| `candidate` | The `Candidate` that won: `single`, `panel`, `cascade` or `draft` (see `references/composition.md`). |
| `attempt_id` | The attempt whose output is the task's result. |
| `floor_result` | The `FloorResult` of that attempt: `attempt_id`, `passed` (always true for a winner), `failures` (empty for a winner). |
| `score.quality` | Mean of the attempt's metrics named in `policy.required_floors`; a winner reports every one of them. |
| `score.cost_micro_usd` | The attempt's cost per task in integer micro-USD; `null` when the attempt was unpriced (never 0). |
| `score.latency_ms` | The attempt's latency. |

### `ranking[]`

Each entry has `candidate`, `attempt_id`, `quality`, `cost_micro_usd`, `latency_ms`. Only attempts with `outcome: "answered"` whose `FloorResult` passed are ranked. Entries are grouped by tier, lowest ladder tier first. Inside each tier the band rule orders them:

1. Sort by `quality`, highest first.
2. Candidates whose quality is within `policy.quality_band` (absolute, default 0.02) of the best form the top band. Inside it, order by `cost_micro_usd`, cheapest first; an unpriced entry (`null`) is not cheaper than any priced entry and orders after them, by latency.
3. Candidates whose cost is within `policy.cost_band` (relative, default 0.10) of the cheapest in the band are ordered by `latency_ms`, fastest first.

The winner is the first entry of the lowest ladder tier that has a qualified attempt and is not disqualified. A cheaper higher-tier attempt never beats a qualified lower-tier one, and an attempt below a floor is never ranked at all.

### `unmeasured[]`

Each entry has `candidate`, `attempt_id`, `missing_metrics`, `cost_micro_usd`, `latency_ms`. An answered attempt that reports no value below a floor but lacks one or more floor metrics is unmeasured, a state of its own: it is not scored, so it has no `quality`, and a missing metric never counts as 0. Unmeasured entries rank after every entry of `ranking`, lowest ladder tier first, then cheapest, then fastest, and never supply the winner. `missing_metrics` names the floor metrics the attempt did not report. An attempt that reports a value below a floor is a failure, not unmeasured, and appears in neither list.

## Related records the decision points to

`Attempt` (in `attempts.jsonl`): `schema_version`, `attempt_id`, `task_id`, `family`, `tier`, `candidate`, `outcome`, `metrics`, `judge` (`kind`, `ref`), `cost_micro_usd` (integer micro-USD, `null` when unpriced), `cost_basis` (optional: `{ "kind": "tariff" }` or `{ "kind": "wall_time", "wall_time_ms": N }`), `latency_ms`, `tokens` (`input`, `output`), `input_sha256`, `output_sha256`, `rights`, `eval_item_id`, `recorded_at`, `record_sha256`.

`Disqualification` (in `disqualifications.jsonl`): `schema_version`, `disqualification_id`, `family`, `tier`, `reason` (`floors_not_met` from `attempt record`; any of `shape_mismatch`, `no_provisioned_candidates`, `no_qos_qualified_candidates`, `rights_forbid_remote`, `floors_not_met`, `operator` from `tier-drop disqualify`), `evidence` (attempt ids, or eval run ids for a `tier-drop disqualify` record), `detail`, `registry_as_of`, `decided_at`, `expires_at`, `held_out`, `record_sha256`.

`held_out` appears on `floors_not_met` records written as `tier-drop.disqualification/2`: `n`, `passes`, `point_estimate`, `lower_bound`, `upper_bound` (the Wilson score interval), `confidence`, and `judge_kinds` (`deterministic`, `model`, `human` counts of the counted attempts). Only attempts on held-out eval items are counted (`references/eval-harness.md`). `/1` records have no `held_out`; they still read and are never rewritten.

`record_sha256` may be omitted on input; `tier-drop` fills it before writing.

## Route record

`tier-drop route --ledger DIR` appends one `RouteRecord` to `<ledger_dir>/routes.jsonl` before dispatch. Print its JSON Schema with `tier-drop schemas route_record`, and the emitted object's with `tier-drop schemas route`. The record holds no task text.

| Field | Type | Meaning |
|---|---|---|
| `schema_version` | string | `tier-drop.route_record/1`, or `/2` when decision evidence took part (`--decision-evidence` was given, or the policy sets `decision_evidence.required`). Both read; a `/1` record carrying `/2` fields, a `/2` record missing them, and any newer version are refused, naming the versions. |
| `route_id` | string | `rt-` followed by the first 16 hex characters of `inputs_sha256`. |
| `task_id` | string | The task routed. |
| `family` | string | The task's activity. |
| `route` | object | The emitted `tier-drop.route/1` object, exactly as printed. |
| `engine_tier` | `Tier` or null | The engine tier assigned (`system_one`, `specialised` or `tailored`); `null` for `outrider-scout`. |
| `candidates` | array of `Candidate` | The assigned tier's untried candidates in `tier-drop plan`'s order; empty for `outrider-scout` and for a tier that awaits a disqualification. |
| `stage0` | array | One `{ "tier", "status", "reason", "detail" }` per pre-LLM tier checked, in the order checked. `status` is `open`, `awaiting_disqualification` or `excluded`; `reason` is the skip reason of an `excluded` tier (`/2` adds `decision_evidence_not_qualified` and `decision_evidence_missing` for `system_one`) and `null` otherwise. |
| `triggers` | array of strings | The typed triggers; `route.triggers` is rendered from them. `/1` holds `system_1_open`, `system_1_awaits_disqualification`, `specialized_slm_open`, `specialized_slm_awaits_disqualification`, `pre_llm_tiers_excluded` and `no_stage_1_inputs`. |
| `decision_evidence` | array (`/2` only) | Each aggregate of the decision-evidence file whose `question_id` is the one `decision_evidence.question_for_family` maps the task family to: `model_id` (null when it speaks for no `system_one` decision model), `question_id`, `split`, `scoring`, `wilson_95`, `coverage`, the cited `brier`, `log_loss` and `ece` (never thresholded), `qualified`, and `why_not`. Empty when the evidence is required and absent. |
| `inputs` | object | `task_sha256`, `registry_sha256` and `policy_sha256` (each the SHA-256 of the canonical JSON of the parsed record without any `record_sha256` key), and the sorted, deduplicated `disqualification_ids` and `attempt_ids` (this task's attempts only) passed to the engine. `/2` adds `decision_evidence_sha256`: the SHA-256 of the evidence file's bytes, or null. |
| `inputs_sha256` | string | SHA-256 of the canonical JSON of `inputs`. |
| `decided_at` | RFC 3339 UTC timestamp | The command line tool's clock when the route was made. The engine reads no clock. |
| `record_sha256` | string | SHA-256 of the canonical JSON of this record without this field. |

Stage 0 reads `mister-clean.decision-evidence/1` (`tier-drop route --decision-evidence FILE.jsonl`; the harness runs mister-clean's validator first) and uses `record: "aggregate"` lines only. An aggregate speaks for a registry model only when `group.identity.route.provider_id` equals the model's `deployment_id` and the card in `group.identity.model` equals the card of its `atlas_ref`, versions ignored; a null card speaks for no model. It counts only with `split` `sealed_holdout`, `scoring` `trained_head` and no `simulated` population. A `system_one` decision model qualifies when it has a counting aggregate and every one has `wilson_95` lower bound at or above `decision_evidence.min_accuracy_lower` and `coverage` at or above `decision_evidence.min_coverage` (policy `/3`; guesses 0.8 and 0.9), compared as exact decimals. With evidence, an unqualified model leaves the candidates, and a `system_one` tier left without candidates is excluded with `decision_evidence_not_qualified`, naming each model's numbers and the floors. Without evidence nothing changes unless `decision_evidence.required` is true, which excludes the tier with `decision_evidence_missing`. Deterministic tools are never affected. Policies `/1` and `/2` read with an empty question map.

A `specialized-slm` route whose `stage0` shows `system_one` excluded before the assigned tier, with `system_1_exclusion` null or empty, is refused (`system_1_exclusion_missing`). `tier-drop ledger verify` covers `routes.jsonl` like every other ledger file.

## Freshness (`route_record/3`, `routing_decision/4`)

When `tier-drop route` or `tier-drop decide` is given `--atlas-export` or `--canary-status`, its record carries `freshness` and moves to `tier-drop.route_record/3` or `tier-drop.routing_decision/4`; without them it writes `/1` or `/2` and `/3` exactly as before. Readers accept every older version, and refuse a `freshness` block on an older version or a newer version without one.

| Field | Type | Meaning |
|---|---|---|
| `freshness.now` | RFC 3339 UTC timestamp | The instant staleness was judged at: the command's clock, or `--now` (which accepts only `YYYY-MM-DDTHH:MM:SS[.fraction]Z`). A route record's `decided_at` is the same instant. |
| `freshness.stale` | array | `{ model_id, route_id, last_verified, freshness_days, age_days }` for each model whose route is stale; `age_days` is the UTC date of `now` minus `last_verified`. |
| `freshness.unknown` | array | `{ model_id, route_id, reason }`: `no_atlas_route` (route_id null) or `route_fact_missing`. |
| `freshness.quarantined` | array | `{ route_key, provider_id, wire_id, question_id, route_id, model_ids, reason }` for every quarantined row of the canary status, never dropped; `route_id` is null when no export route joins, and `model_ids` lists the registry models whose `atlas_route` names it. |

Routing commands also refuse altered or misbound evidence: an attempt, disqualification or route record in the ledger whose `record_sha256` does not recompute is refused with `record_sha256_mismatch`, naming `file:line`, the record id and both digests; a disqualification of the task's family whose `registry_as_of` is later than the registry's `as_of` is refused with `disqualification_misbound`, naming both values.

## Derived ids and times

Task and attempt ids are yours to supply; `tier-drop` generates ULID-shaped ids (26 characters, Crockford base32) only when you omit them. The other ids are derived from content, so the same evidence always gives the same id:

| Record | Id | Time field |
|---|---|---|
| `RoutingDecision` | `decision_id` = `rd-` + first 16 hex of SHA-256 over `task_id` and the sorted attempt ids | `decided_at` = latest attempt `recorded_at`, or the task's `created_at` |
| `Disqualification` (`floors_not_met`) | `disqualification_id` = `dq-` + first 16 hex of SHA-256 over `family`, `tier` and the sorted evidence attempt ids | `decided_at` = latest `recorded_at` among the evidence attempts |
| `Disqualification` (from `tier-drop disqualify`) | `dq-` prefix | `decided_at` from the command line tool's clock; `registry_as_of` from the registry |
| `EvalRun` | `eval_run_id` with the `er-` prefix, derived from the run's content | `recorded_at` |

Because a `floors_not_met` record is derived from its evidence, the same evidence always yields the same `disqualification_id` and `decided_at`.

## Reading a decision

To answer "why did this task run on that model": open the decision, read `tiers` from the top, follow each `refs` id into `disqualifications.jsonl` or `attempts.jsonl`, then read `winner.floor_result` and the first entries of `ranking`. To check that nothing was altered, run `tier-drop ledger verify --ledger DIR`; it recomputes every `record_sha256` and names any `file:line` that does not match.

Never edit or append a decision by hand. Running `tier-drop decide` again with no new attempts yields an identical record. After new attempts, or after fixing the registry or policy, `decide` writes a new record. The ledger keeps every line; the last line for a `task_id` in `decisions.jsonl` is the current decision.
