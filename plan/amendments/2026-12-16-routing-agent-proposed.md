This plan departs from the owner's Dec 9 Routing Agent prompt in eight ways: it keeps this repository's five frozen tier ids (system_one, specialised, cheap_generalist, frontier, tailored) and maps the prompt's six execution tiers onto them (system-1 = system_one, specialized-slm = specialised and tailored, flash = cheap_generalist, and core, frontier and frontier-elite as classes inside frontier set by a new registry field, not as new tier ids); it fixes all tier names as closed enums in code, so only concrete model ids and each model's tier come from the runtime registry, not the tier ids themselves; under the default policy a family-bound tailored model (specialized-slm) is tried before system-1, and only on that route may `system_1_exclusion` be null; embedding, reranker, voice, image and music models are not routable, because this engine has no shapes for them and keeps embeddings as helpers; the rules run as deterministic engine code that a harness calls before and after outrider, not as an LLM reading the prompt; the emitted JSON object gains a `schema_version` field and is stored inside a versioned ledger envelope; three Stage 2 phrases are read through packet fields (`not_reproduced` escalates with no check of "despite targeted searching", "a clear, localized root cause" is `scout_health == clean_localization`, and "moderate refactoring or localized cleanup with clear boundaries" is `edit_nature == localized_refactor`); and where the prompt is silent the plan adds its own rules (frontier wins when a frontier tag and the flash conditions both hold, a scout packet with `modules_crossed == 0` that matches no rule goes to core, an assigned tier with no fitting model moves up to the next tier that has one and never down, so a frontier assignment with no frontier model gets no route even when a flash model exists, a task whose every tier is closed gets no route, a frontier deadlock is a frontier-class attempt in the ledger that the harness marks, pre-authorization for frontier-elite is one policy flag, a frontier-elite route keeps the stage that assigned frontier, and a scout packet of fewer than two turns is accepted because only the cap of three is checked), all awaiting owner sign-off.

Status: PROPOSED by PM-MODEL-TIER-DROP. No slice below is dispatched until the owner approves this plan revision by name (`routing-agent-2026-12-16`). Until then the contracts below bind nothing; on approval they move into `plan/contracts.md` and `plan/requirements.md`.

# Amendment 2026-12-16 (proposed): the Routing Agent of the owner's Dec 9 prompt, S-24 to S-30

This file replaces `plan/amendments/2026-12-15-routing-signals-proposed.md`, renamed here with `git mv`. That proposal (turn and tool signals, switch cost, a systemone judge, a dispatch record, optional libsy) departed from the Dec 9 prompt without saying so. PO-NEON's order of 2026-12-15 (Workstream D.1) ruled that it be reconciled with the prompt and with the three open tasks, and that it state its departures in line 1. Its fixes from QA that still apply are carried over: one closed enum per value set with every variant named, one stated version accepted by each reader, mutants tied to a named assertion, an exact pin tested by reading the manifest, integer money, the free requirement ids R-27 to R-29 left for S-22 and S-23, and a stated winner when two producers disagree.

## Files opened

The author read these files before writing this plan. Repository files were read in the plan-routing worktree (`~/.config/superpowers/worktrees/model-tier-drop-plan-routing`) at commit 5665afe unless another commit is named.

Read in full:
- `~/Library/Mobile Documents/com~apple~CloudDocs/Muse/notes/model-tier-drop-routing-agent-prompt.md` (the owner's Dec 9 prompt; binding).
- `~/Library/Mobile Documents/com~apple~CloudDocs/Muse/notes/outrider-scout-mode-prompt.md` (the `ScoutTelemetryPacket` contract).
- `~/Library/Mobile Documents/iCloud~md~obsidian/Documents/Vibe Notes/Tasks/Implement the Routing Agent in model-tier-drop.md`
- `~/Library/Mobile Documents/iCloud~md~obsidian/Documents/Vibe Notes/Tasks/Implement Switchyard as part of model-tier-drop.md`
- `~/Library/Mobile Documents/iCloud~md~obsidian/Documents/Vibe Notes/Tasks/Consider Tokedex capabilities and possibly fork.md`
- `~/Library/Mobile Documents/com~apple~CloudDocs/Muse/notes/switchyard.md`
- `~/Library/Mobile Documents/com~apple~CloudDocs/Muse/notes/tokedex.md`
- `~/.local/share/agent-private/po-neon/routing-20261215/order-20261215-model-tier-drop.md` (all of it; section 2, Workstream D.1, governs this file).
- `~/.local/share/agent-private/model-tier-drop/evidence/qa-2026-12-15/plan-routing-qa-verdict.md` (QA verdict on the replaced proposal at 33fdec3).
- `AGENTS.md`, `plan/contracts.md`, `crates/core/src/tier.rs`, `crates/core/src/plan.rs`, `crates/core/src/decision.rs`, `registry/registry.example.json` (at 5665afe this is still `tier-drop.registry/1`), `registry/policy.default.json`, and the replaced proposal file.
- `crates/core/src/adjacent.rs` at main efb30ec, read with `git show main:crates/core/src/adjacent.rs`; this branch predates the s14 merge and has no such file.
- The S-22 and V-22 sections of `plan/contracts.md` at main efb30ec, read with `git show`.

Read in part (searched or the first lines only): `registry/registry.example.json` at main efb30ec (first 40 lines: `tier-drop.registry/2`, llm-serve deployment ids), `plan/requirements.md` (R-ids, R-12, R-14, R-16, R-21, R-23), `crates/core/src/task.rs` (`TaskShape`), `crates/core/src/registry.rs` (`Model` fields, `EmbeddingModel`), `crates/core/src/attempt.rs` (`Outcome`), `crates/cli/src/ledger.rs` (`Kind`), `charter/STATE.md` (header and open owner decisions), `LICENSE` and `Cargo.toml` (licence, `rust-version`), `rust-toolchain.toml`, `plan/amendments/2026-12-15-registry-v2-atlas-ref.md` (first lines, for format).

Read in repair cycle 1: `~/.local/share/agent-private/model-tier-drop/evidence/qa-2026-12-15/plan-routing-v2-qa-verdict.md` (QA verdict on a7d519a), and on 2026-12-16 the crates.io API records for `switchyard-libsy` (the crate, its version 0.4.0, and that version's dependency list).

Not opened, and named here so no claim rests on them: the Dec 7 routing-pattern spec, the Ramp distillation (VR-N246), the owner's routing review that the replaced proposal cited, the three papers (VR-N231 to VR-N233), the outrider repository, the Tokedex repository, and the Switchyard repository and its source (only crates.io's metadata was read). S-29 and S-30 require their authors to open the relevant ones.

## Departures, element by element

| Element | Departure from the Dec 9 prompt | No departure |
|---|---|---|
| Tier vocabulary | Five frozen engine ids kept; the prompt's six names map onto them (table below). core, frontier and frontier-elite are classes inside `frontier`, set per model by a registry/3 field `execution_tier`. Alternative for the owner: append two new ids, `core` and `frontier_elite`, after telling PM-MISTER-CLEAN (open question 1). | The emitted JSON uses the prompt's strings exactly (`system-1`, `specialized-slm`, `flash`, `core`, `frontier`, `frontier-elite`, `outrider-scout`). |
| "Resolve from runtime fleet config, never hardcoded" | The prompt says to resolve concrete model and tool ids from the fleet configuration and never hardcode model versions; the Routing Agent task's done-when goes further and says tier ids resolve from fleet config. Tier names here are closed enums in code (the prompt's six, the engine's five), because mister-clean's eval-row and the other repositories join on the five ids and a closed enum is checked where the data enters. | Concrete model ids, which tier each model belongs to, and each frontier model's execution tier come from the registry, never from code. |
| Stage 0 | With `tailored_first` (default `true`), a tailored model bound to the family is tried before system-1; only that route may carry a null `system_1_exclusion` with `specialized-slm`. Embedding and media models cannot be assigned. One gap filled: a task whose every tier is closed gets no route. | The order system-1 then specialized-slm, `system_1_exclusion` recorded whenever system-1 was tested and excluded, both proofs non-null before any LLM tier, and "route and stop" at an open pre-LLM tier. The evidence is this engine's ladder and its disqualifications (S-22). |
| Stage 1 | Two gaps filled: frontier wins when a frontier tag and the flash conditions both hold (the prompt gives no order); an assigned tier with no fitting model moves up to the next execution tier that has one and never down, so a frontier assignment with no frontier model gets no route even when a flash model exists (also in Stage 2). | Extremes only; everything else goes to outrider. The flash extreme is the prompt's parenthetical exactly (one named file, fan-out 0, exact file and change specified, read as the explicit tag `exact_change_specified`); the probe does not gate it. The probe's only rule is the prompt's: near-zero core success sends a task to frontier, with "near-zero" a named guess threshold. |
| Stage 2 | Three readings of prompt phrases through packet fields: `not_reproduced` escalates with no check of "despite targeted searching"; "a clear, localized root cause" is `scout_health == clean_localization`; "moderate refactoring or localized cleanup with clear boundaries" is `edit_nature == localized_refactor`. Gaps filled: `modules_crossed == 0` with every other field flash-like matches no rule, and the plan assigns core; a frontier deadlock is a frontier-class attempt the harness marks, pre-authorization is one policy flag, and the elite route keeps the stage that assigned frontier; a packet of fewer than two turns is accepted (only the cap of three is checked). | Every numeric bound, enum value and the frontier-before-core order of the prompt's keep, core and frontier rules; frontier-elite only after a frontier deadlock, with `requires_approval` unless pre-authorized. |
| Output | Adds `schema_version` to the emitted object; stores it in a ledger envelope with ids, digests and the caller's time. | The six fields, their names and their values, with quotes normalized. |
| Form | The rules are engine code called by a harness, not an LLM following the prompt. | One structured JSON object per call. |
| Switchyard (Dec 10 task) | None from the Dec 9 prompt, which does not name it. Against the task: none; Stage 0 and outrider stay custom, as it says. | libsy embedded and pinned, compared with the single-model baseline, with a record of what it replaced. |
| Tokedex (Dec 9 task) | None. | A decision record that follows the two PMs' joint verdict. |

## The tier mapping

| Prompt tier | Engine tier (frozen id) | How a model gets it |
|---|---|---|
| `system-1` | `system_one` | Every `system_one` entry: decision models, and (S-24) deterministic tools such as codemods and static validators, entered as `kind: deterministic_tool`. |
| `specialized-slm` | `specialised`, `tailored` | Every model of either tier. Embedding models stay helpers (`registry.embeddings`) and are never assigned. |
| `flash` | `cheap_generalist` | Every model of the tier. |
| `core` | `frontier` | A frontier model with `execution_tier: "core"`. |
| `frontier` | `frontier` | A frontier model with `execution_tier: "frontier"`, the default for every frontier model. |
| `frontier-elite` | `frontier` | A frontier model with `execution_tier: "frontier-elite"`. Never offered by `plan_next`, `adjacent` or a composition; only proposed after a frontier deadlock (S-28). |
| `outrider-scout` | none | Not a tier: the route that sends the task to outrider in scout mode. outrider picks its own flash model from its own configuration, as the scout prompt says. |

## Ownership boundaries

| Concern | Owner |
|---|---|
| The route: stages, rules, the emitted object and its ledger record | model-tier-drop (this repository) |
| The scout pass and the `ScoutTelemetryPacket` | outrider (the outrider PM); the packet schema is agreed between the two PMs before S-27 is dispatched |
| Running the prefill probe, computing static repository metrics, running outrider, running libsy, making every model call | the harness |
| Model facts (prices, context, card ids) | model-atlas, through the pinned export (R-25) |
| Eval evidence and the result row format | mister-clean |
| Deployments and placement | llm-serve |
| The Tokedex verdict | the model-tier-drop PM and the model-atlas PM jointly |

## Engine purity

`crates/core` plans; it never runs outrider, a probe, libsy or a model, and reads no file, clock or network. The harness produces the static metrics, the probe output, the scout packet, the deadlock mark and the libsy verdict, and the CLI hands each to the engine as a typed argument read from a file the harness wrote. Every slice below checks that `grep -rnE "std::(fs|net|time)|std::\{[^}]*\b(fs|net|time)\b|SystemTime" crates/core/src` (the purity grep, which also catches a grouped import such as `use std::{fs, net}`) is empty and that `cargo build -p tier-drop-core --target wasm32-unknown-unknown` exits 0. The Switchyard crate (`switchyard-libsy`) is never a dependency of `crates/core` or `crates/cli`.

## Shared rules

- **Tier ids.** `system_one`, `specialised`, `cheap_generalist`, `frontier` and `tailored` are never renamed or reordered.
- **Closed sets.** Every value set below is an enum with `deny_unknown_fields` on its records and an exhaustive `match` with no `_` arm. Unknown values are refused where they enter, with the field path.
- **Records.** Every persisted or exchanged record carries `schema_version` (`tier-drop.<name>/<n>`); ledger records also carry `record_sha256` over canonical JSON (`crates/core/src/canonical.rs`). Ledger files are append-only. A reader accepts every older version it names and refuses a newer one, naming the version offered and the newest it accepts. A writer writes only its newest version.
- **Money.** Money is integer micro-USD (`u64`, suffix `_micro_usd`); unpriced is `null`, never `0`. This depends on S-23 (money without floats, being built; its contract is not yet in `plan/contracts.md` at 5665afe or main efb30ec).
- **Probabilities** from a probe are integer basis points (`u16`, 0 to 10000); a larger value is refused.
- **Guesses.** Every threshold without a measurement is a constant whose name ends in `_GUESS`, and its policy field documents the default.
- **Sequencing.** S-22 writes `crates/core/src/`, and every implement slice below writes inside it, so none runs beside S-22 or S-23. The slices run in order S-24 to S-29, each after the previous one is accepted. S-30 writes no code and may run at any time. Requirement ids R-60 to R-66 and test ids T-60 to T-66 are provisional; S-22 and S-23 may take R-27, R-28 and R-29. "The next policy version" means the next unused `tier-drop.policy/<n>` after S-22's `/2` and whatever S-23 publishes; older versions read with the documented defaults.
- **Example registry.** `registry/registry.example.json` stays at `/2` while S-11 is parked, because the deployed Worker refuses unknown fields and the Slice Zero test reads the example. Registry/3 data lives in test fixtures until S-11 is unparked.

---

## S-24 Execution tiers in the registry (registry/3) — kind: implement — epic E2

Requirements (provisional): R-60. Depends on: S-21, S-22 and S-23 merged.
Write prefixes: `crates/core/src/execution_tier.rs` (new), `crates/core/src/registry.rs`, `crates/core/src/plan.rs` (`structural_skip`, `fitting_models` and `helper` only), `crates/core/src/lib.rs` (module registration only), `crates/core/tests/`, `skill/references/registry.md` (the two new fields).

Types:
- `ExecutionTier`, serialized with the prompt's strings: `system-1`, `specialized-slm`, `flash`, `core`, `frontier`, `frontier-elite`.
- `ModelKind`: `model`, `deterministic_tool`.
- `Model` gains `execution_tier: Option<ExecutionTier>` and `kind: ModelKind` (default `model`), both accepted only in `tier-drop.registry/3`.

Rules:
- One exhaustive table, `ExecutionTier::allowed_for(Tier)`: `system_one` allows `system-1`; `specialised` and `tailored` allow `specialized-slm`; `cheap_generalist` allows `flash`; `frontier` allows `core`, `frontier` and `frontier-elite`. When the field is absent the model's execution tier is the first allowed value (`frontier` for frontier models). A `/1` or `/2` registry therefore has no core and no frontier-elite model.
- Validator issues: `execution_tier_requires_registry_v3` and `kind_requires_registry_v3` (the field on `/1` or `/2`; the message lists the accepted versions); `execution_tier_incompatible` (a value the table does not allow for the model's tier); `deterministic_tool_outside_system_one`; `deterministic_tool_without_shapes` (an empty `shapes` list means "any shape" and is refused for a tool); `deterministic_tool_reasoning_levels` (a tool lists exactly `["none"]`). `tier-drop.registry/4` is refused, listing `/1`, `/2` and `/3`.
- System-1 covers deterministic tools, through one filter in `structural_skip`: for a non-decision task, the fitting models of `system_one` are its fitting `deterministic_tool` entries only, so a decision model is never offered for a non-decision task, whatever its `shapes` list says (an empty list means any shape); when no tool fits, the tier is `shape_mismatch` with today's detail string. With no tool in the registry the behaviour is unchanged.
- frontier-elite is never offered by default: `fitting_models` and the composition `helper` both leave out models whose execution tier is `frontier-elite`, so `plan_next`, `adjacent` and `decide` never offer one. A recorded attempt on such a model is still ranked by `decide` as today.

Steps: 1. Tests first: `registry_v3_accepts_execution_tier_and_kind`; `execution_tier_on_v2_is_refused_naming_v3` and the same for `kind`; `execution_tier_incompatible_is_refused_for_every_disallowed_pair` (all 5 × 6 pairs against a table written out in the test, not read from the code); one test per tool issue; `v2_registry_has_no_core_or_elite_model`; `frontier_elite_is_never_offered_by_plan_next_or_adjacent` (in the fixture the elite model is open-weight and has the lowest cost key, input plus output USD per million tokens, of every frontier-tier model, so it would sort first in the single-candidate order; `plan_next` at frontier and `adjacent`'s `one_tier_up` from `cheap_generalist` never list it); `frontier_elite_is_never_a_composition_helper` (the same fixture; `helper` selects by that cost key alone, as it does today, so the elite model is the one it would return without the exclusion; the test asserts that no panel judge, cascade auditor or draft finisher of a `cheap_generalist` plan is the elite model, and that each is the cheapest non-elite frontier-tier model); `deterministic_tool_serves_a_code_task_in_system_one` (the test adds a copy of `jev` with an empty `shapes` list; a `code` task starts at `system_one` with only the fixture's tool as candidate, and the copy is not offered); `decision_model_never_serves_a_non_decision_task_without_a_tool` (the same `jev` copy, no deterministic tool, a `code` task: `system_one` is `shape_mismatch` with today's detail string and the copy is not offered); `registry_v4_is_refused_listing_accepted_versions`. The fixture `crates/core/tests/fixtures/registry-v3.json` is the example registry at `/3` with `glm-5.3`, `mistral-4`, `kimi-k3` and `qwen-3.8-max` as `core`, `opus-5.5` and `gpt-6.1-sol` as `frontier`, one `frontier-elite` entry and one `deterministic_tool` entry (names indicative, configuration not code). 2. Implement. 3. Document both fields once in `skill/references/registry.md`.

Checks: `cargo fmt --all --check` exit 0; `cargo clippy --workspace --all-targets -- -D warnings` exit 0; `cargo test --workspace` exit 0; `cargo build -p tier-drop-core --target wasm32-unknown-unknown` exit 0; the purity grep empty; no line inside `mod tests` of `plan.rs`, `adjacent.rs` or `decision.rs` changes, and every existing `plan_*`, `adjacent_*` and `decide_*` test passes; `git diff <base> -- registry/registry.example.json crates/worker` empty; no comment line added in first-party code; `charter check --strict` exit 0; `gitleaks protect --staged --redact` exit 0.
Leaves out: new tier ids (only if the owner picks the alternative in open question 1); moving the example registry to `/3`; the Worker; shapes for voice, image or music tasks.
Rollback: revert the branch. Evidence: the outputs.

## V-24 Verify execution tiers in the registry — kind: verify — verifies S-24

QA (a different family from the author) reruns every S-24 check on the frozen tip. Fail-without mutants, each turning the named test red:
- (a) drop the elite exclusion from `helper` only (`frontier_elite_is_never_a_composition_helper`: the cheapest frontier-tier model by cost key is the elite one, so it becomes the judge);
- (b) drop it from `fitting_models` only (`frontier_elite_is_never_offered_by_plan_next_or_adjacent`);
- (c) accept `execution_tier` on a `/2` registry (`execution_tier_on_v2_is_refused_naming_v3`);
- (d) let `allowed_for(Tier::Frontier)` also allow `flash` (`execution_tier_incompatible_is_refused_for_every_disallowed_pair`);
- (e) drop the tool-only filter, so for a non-decision task with a fitting tool every fitting `system_one` entry is offered, including the empty-`shapes` copy of `jev` (`deterministic_tool_serves_a_code_task_in_system_one`);
- (e2) skip `shape_mismatch` for a non-decision task whenever any `system_one` entry fits (`decision_model_never_serves_a_non_decision_task_without_a_tool`);
- (f) accept a tool with empty `shapes` (its issue test).

---

## S-25 Stage 0, the tier-drop gate, and the route object — kind: implement — epics E1 E2

Element 1 of the PO order, and the output format. Requirements (provisional): R-61 (route object, `tier_drop_proof` enforcement), R-62 (Stage 0); amends R-16 (a seventh ledger file) and R-21 (schema names `route` and `route_record`). Depends on: V-24 accepted and S-24 merged; S-22 merged (its held-out disqualification is the evidence Stage 0 cites).
Write prefixes: `crates/core/src/route.rs` (new), `crates/core/src/plan.rs` (extracting the per-tier status from `plan_next`'s loop, behaviour unchanged), `crates/core/src/lib.rs` (module registration and schema names only), `crates/core/tests/`, `crates/cli/src/main.rs` (one subcommand), `crates/cli/src/ledger.rs` (one kind), `crates/cli/tests/`, `skill/SKILL.md` (one section), `skill/references/routing-record.md` (one section).

The emitted object is the prompt's, with quotes normalized and one added field:

```json
{
  "schema_version": "tier-drop.route/1",
  "stage": "tier_drop_gate | pre_dispatch_extreme | dispatch_to_outrider | post_outrider_route",
  "assigned_tier": "system-1 | specialized-slm | flash | core | frontier | frontier-elite | outrider-scout",
  "requires_approval": false,
  "tier_drop_proof": {
    "system_1_exclusion": "string | null",
    "specialized_slm_exclusion": "string | null"
  },
  "handoff_context": "Verified file paths, line spans, and repro command from outrider (null if not applicable).",
  "triggers": ["exact rules or telemetry signals that drove this decision"]
}
```

Types:
- `Stage`: `tier_drop_gate`, `pre_dispatch_extreme`, `dispatch_to_outrider`, `post_outrider_route`.
- `AssignedTier`: the six `ExecutionTier` values and `outrider-scout`, serialized flat. `is_llm` is `true` for `flash`, `core`, `frontier`, `frontier-elite` and `outrider-scout` (the scout runs on flash) and `false` for `system-1` and `specialized-slm`.
- `Route`: the seven fields above, in that order; `tier_drop_proof` is a struct of two `Option<String>`.
- `TierStatus` (per tier, from the extracted helper): `open { candidates }`, `awaiting_disqualification` (every single and composition has an attempt and no disqualification is in force), `excluded { reason: SkipReason, detail }`.
- `Trigger` (typed; the emitted strings are rendered from it): `system_1_open`, `system_1_awaits_disqualification`, `specialized_slm_open`, `specialized_slm_awaits_disqualification`, `pre_llm_tiers_excluded`, `no_stage_1_inputs`. Later slices add values; each `route_record` version lists exactly the values it can hold.

Rules for the object (`validate_route`, also run by the engine before it returns a route):
- An LLM `assigned_tier` needs both proofs non-null and non-empty: issue `tier_drop_proof_missing`, naming each missing field.
- `system-1` needs both proofs null, and `specialized-slm` needs `specialized_slm_exclusion` null: issue `tier_drop_proof_unexpected`.
- On a `specialized-slm` route, `system_1_exclusion` must be non-null and non-empty whenever system-1 was tested and excluded before the assigned tier. It may be null only when the assigned tier is a tailored tier checked before `system_one` (the default `tailored_first` order). The emitted object alone cannot show which case applies, so this check runs on the ledger record, against its `stage0` list (`validate_route_record`, issue `system_1_exclusion_missing`), and the engine runs it before it returns a route.
- Stage and tier agree: `tier_drop_gate` with `system-1` or `specialized-slm`; `dispatch_to_outrider` with `outrider-scout`; `pre_dispatch_extreme` with `flash`, `frontier` or `frontier-elite`; `post_outrider_route` with `flash`, `core`, `frontier` or `frontier-elite`. Otherwise `stage_tier_mismatch`.
- `requires_approval: true` only with `frontier-elite` (`requires_approval_outside_frontier_elite`); `handoff_context` non-null only with `post_outrider_route` (`handoff_context_outside_post_outrider`).
- A stored route with any other `schema_version` is refused, naming the version offered and `/1`.

Rules for Stage 0 (`route(&Task, &Registry, &[Disqualification], &[Attempt], &Policy) -> RouteOutcome`):
- The pre-LLM tiers are the task's ladder tiers that map to `system-1` or `specialized-slm`, in ladder order: with the default policy, a bound tailored tier first, then `system_one`, then `specialised`; with `tailored_first: false`, `system_one`, `specialised`, then a bound tailored tier. A tailored tier that no model binds is excluded with its structural reason, as `plan_next` reports it.
- Each tier's status comes from the helper extracted from `plan_next` (`structural_skip`, `in_force_ids`, untried singles, then untried compositions), so the route and `plan_next` cannot disagree about a tier.
- The first tier that is `open` or `awaiting_disqualification` is assigned and the route stops: stage `tier_drop_gate`, `assigned_tier` `system-1` or `specialized-slm`, trigger `*_open` or `*_awaits_disqualification`. A tier that awaits a disqualification holds the task; no LLM tier is offered until the disqualification exists.
- Proofs are rendered from the typed exclusions as `<tier>: <reason>: <detail>` (for example `system_one: shape_mismatch: task shape `generate` is not a decision shape (classify, choose, route, yes_no)`). `system_1_exclusion` is rendered whenever `system_one` was checked and excluded before the route stopped, including when the route stops at a specialized-slm tier. `specialized_slm_exclusion` is rendered only when every specialised and tailored tier is excluded, the entries joined with `; `.
- When every pre-LLM tier is excluded, the task takes the prompt's default path: stage `dispatch_to_outrider`, `outrider-scout`, triggers `pre_llm_tiers_excluded` and `no_stage_1_inputs` (Stage 1 arrives in S-26).
- With `tailored_first: false` and a bound, open tailored tier, the route assigns specialized-slm while `plan_next` would offer `cheap_generalist` first. The route follows the prompt; `plan_next` is unchanged.
- When no tier at all is open (`plan_next` would return `exhausted`), there is no route: `RouteOutcome::Refused` with issue `ladder_exhausted` and the skipped list.

Ledger record `tier-drop.route_record/1`, in `routes.jsonl`: `schema_version`, `route_id` (`rt-` and the first 16 hex of `inputs_sha256`), `task_id`, `family`, `route` (the emitted object), `engine_tier` (the mapped engine tier, `null` for `outrider-scout`), `candidates` (the assigned tier's open candidates in `plan_next`'s order; empty for `outrider-scout`), `stage0` (one `{ tier, status, reason, detail }` per pre-LLM tier, in the order checked), `triggers` (typed), `inputs` (`task_sha256`, `registry_sha256`, `policy_sha256`, sorted `disqualification_ids`, sorted `attempt_ids`), `inputs_sha256`, `decided_at` (the caller's clock) and `record_sha256`. It holds no task text.

Surfaces: CLI `tier-drop route --task t.json --registry r.json [--ledger DIR] [--policy p.json]` prints only the emitted object and, with `--ledger`, appends the record with `O_APPEND`; a record whose `route_id` is already in the file is refused with exit 1, naming its line. `tier-drop route validate --route r.json` runs `validate_route` (exit 1 with the issues). `ledger verify` covers `routes.jsonl`.

Steps: 1. Tests first: `route_object_keys_and_order_match_the_prompt` (the printed key list equals `schema_version` followed by the prompt's six keys in the prompt's order, and `tier_drop_proof`'s two keys); `route_vocabulary_strings_match_the_prompt` (every `Stage` and `AssignedTier` value serializes to the prompt's string, and the printed JSON is ASCII only, so no curly quote survives); `route_llm_tier_without_both_proofs_is_refused` (each of the five LLM values with `system_1_exclusion` null, with `specialized_slm_exclusion` null, with both null and with an empty string; each case names the missing field, and `route validate` exits 1 on one of them); `route_pre_llm_tier_with_unexpected_proof_is_refused`; `route_stage_tier_mismatch_is_refused` (every disallowed pair); `route_requires_approval_outside_frontier_elite_is_refused`; `route_handoff_context_outside_post_outrider_is_refused`; `stage0_decision_task_routes_system_1` (the classify task gives `system-1`, candidates `jev`, `laya`, then compositions, both proofs null); `stage0_awaiting_disqualification_holds_system_1` (every system_one single and composition failed, no disqualification: still `system-1`, no candidates, trigger `system_1_awaits_disqualification`); `stage0_generate_task_passes_with_both_proofs` (the generate task gives `outrider-scout` with `system_one: shape_mismatch` in one proof and both `specialised: no_provisioned_candidates` and `tailored: no_provisioned_candidates` in the other); `stage0_disqualified_system_1_is_named_in_the_proof` (the classify task with `system_one` disqualified: the route is `outrider-scout` and `system_1_exclusion` contains `system_one: disqualified:` and the disqualification id); `stage0_invoice_task_takes_tailored_first` (`specialized-slm`, `system_1_exclusion` null); `stage0_specialised_after_system_1_carries_its_exclusion` (the invoice task with `tailored_first: false`: `specialized-slm` through `docling`, and `system_1_exclusion` contains `system_one: shape_mismatch:`); `stage0_tailored_last_still_blocks_llm_tiers` (`tailored_first: false`, `specialised` disqualified for the invoice family: `specialized-slm` through the tailored model, although `plan_next` offers `cheap_generalist`, and `system_1_exclusion` contains `system_one: shape_mismatch:`); `route_record_specialized_slm_without_system_1_exclusion_is_refused` (a record whose `stage0` shows `system_one` excluded before the assigned specialised tier, with `system_1_exclusion` null, gives `system_1_exclusion_missing`; the same null with a tailored tier checked first passes); `stage0_ladder_exhausted_gives_no_route`; `route_never_emits_an_llm_tier_without_proofs` (every example task under every subset of tier disqualifications); `route_inputs_digest_changes_with_each_input` (task, registry, policy, a disqualification id and an attempt id, one at a time); `emitted_triggers_are_rendered_from_typed_triggers` (the record's typed triggers, rendered, equal `route.triggers`); CLI tests on the built binary over a temporary ledger: tamper detection in `routes.jsonl` naming the line, and the duplicate refusal. Every existing `plan_*` test passes unmodified. 2. Extract the status helper, then implement `route.rs`. 3. CLI subcommands; the skill section "Before dispatch: the route", and the record's fields in `routing-record.md`.

Checks: as S-24, plus `git diff <base> -- crates/core/src/decision.rs crates/core/src/adjacent.rs` empty; `tier-drop schemas | jq "keys | length"` equals the count before the slice plus two; the README walkthrough still passes.
Leaves out: Stage 1 (S-26); Stage 2 (S-27); frontier-elite (S-28); the Worker tool (parked); harness wiring (until outrider ships scout mode, a harness given `outrider-scout` has no scout to run; wiring arrives with a harness adapter slice that names its consumer); compositions for routed LLM tiers; linking an attempt to its `route_id` (that needs a new attempt version).
Rollback: revert the branch. A ledger written by this slice keeps `routes.jsonl`; older binaries do not list it, because their ledger kinds are a fixed list.

## V-25 Verify Stage 0 and the route object — kind: verify — verifies S-25

QA (a different family from the author) reruns every S-25 check on the frozen tip, recomputes `inputs_sha256` and `record_sha256` for one record by hand, and runs `tier-drop route` for the classify, generate and invoice tasks. Fail-without mutants:
- (a) make `is_llm` false for `outrider-scout` (the `outrider-scout` rows of `route_llm_tier_without_both_proofs_is_refused`);
- (b) check only `system_1_exclusion` (the `specialized_slm_exclusion`-null rows of the same test);
- (c) accept an empty string as a proof (its empty-string rows);
- (d) treat `awaiting_disqualification` as excluded inside the extracted helper (`stage0_awaiting_disqualification_holds_system_1`, and the existing `plan_exhausted_tier_waits_for_disqualification_instead_of_moving_up`);
- (e) leave tailored out of the pre-LLM tiers when it is last (`stage0_tailored_last_still_blocks_llm_tiers`);
- (f) serialize `specialized-slm` as `specialized_slm` (`route_vocabulary_strings_match_the_prompt`);
- (g) let `ledger verify` skip `routes.jsonl` (the tamper test);
- (h) clear `system_1_exclusion` on every `specialized-slm` route (`stage0_specialised_after_system_1_carries_its_exclusion` and `stage0_tailored_last_still_blocks_llm_tiers`);
- (i) drop the `system_1_exclusion_missing` check from `validate_route_record` (`route_record_specialized_slm_without_system_1_exclusion_is_refused`).

---

## S-26 Stage 1, the pre-dispatch extreme filter — kind: implement — epic E2

Element 2. Requirements (provisional): R-63. Depends on: V-25 accepted and S-25 merged.
Write prefixes: `crates/core/src/route.rs`, `crates/core/src/policy.rs`, `registry/policy.default.json`, `crates/core/src/lib.rs` (schema name only), `crates/core/tests/`, `crates/cli/src/main.rs` (the `route` flags only), `crates/cli/tests/`.

Types:
- `TaskTag`: `exact_change_specified`, `greenfield_architecture`, `formal_specification`, `formal_verification`, `security_critical_core`.
- `StaticMetrics`: `named_file_count: u32`, `dependency_fan_out: u32`, `tags: Vec<TaskTag>` (the prompt's three metrics: named file count, dependency fan-out, explicit task tags).
- `PrefillProbe`: `probe_id: String` (the probe model's registry or harness id, recorded, never interpreted) and `core_success_bp: u16` (the predicted probability that a core worker succeeds). The prompt gives the probe one rule, about core success, so the probe carries no other value.
- `tier-drop.route_inputs/1`: `static_metrics: Option<StaticMetrics>`, `probe: Option<PrefillProbe>`. Both are supplied by the harness; the engine computes neither.
- `Trigger` gains: `tag_greenfield_architecture`, `tag_formal_specification`, `tag_formal_verification`, `tag_security_critical_core`, `probe_core_near_zero`, `single_named_file`, `zero_fan_out`, `exact_change_specified`, `not_extreme`, `assigned_tier_empty_moved_up`, rendered with the observed value where there is one (`probe_core_near_zero: core_success_bp=300`).

Rules (only after Stage 0 has excluded every pre-LLM tier):
- Direct to frontier if any of these holds: a tag `greenfield_architecture`, `formal_specification`, `formal_verification` or `security_critical_core`; or `core_success_bp <= policy.route.probe_core_near_zero_bp` (default 500, `PROBE_CORE_NEAR_ZERO_BP_GUESS`). Stage `pre_dispatch_extreme`, `frontier`. This is checked first, so it wins when the flash conditions also hold.
- Direct to flash if all of these hold: static metrics are present; `named_file_count == 1`; `dependency_fan_out == 0`; the tag `exact_change_specified`. These are the prompt's parenthetical, read as the whole of "high-confidence trivial single-file edit with zero ambiguity"; the probe does not gate this rule, and a probe without static metrics cannot send a task to flash. Stage `pre_dispatch_extreme`, `flash`.
- Every other task goes to outrider: stage `dispatch_to_outrider`, `outrider-scout`, trigger `not_extreme` when any input was given, `no_stage_1_inputs` when none was. No rule reads the task's prompt text.
- For a `flash`, `core` or `frontier` route, `candidates` are the untried singles of the fitting models of that execution tier, in the single-candidate order of `plan.rs`.
- When the assigned tier has no fitting untried single, the route moves up the execution tiers `flash`, `core`, `frontier` to the first one with one, adds `assigned_tier_empty_moved_up: <tier>` for each tier skipped, and emits the tier it moved to. It never moves to `frontier-elite` and never down. This is a structural skip like `plan_next`'s, not an escalation after a failure, so it does not use `adjacent` and does not answer the open question about skipped tiers. When no tier at or above the assigned one has a candidate, there is no route (issue `no_llm_candidate`), even when a lower LLM tier has one: a frontier assignment with no fitting frontier model is refused, not sent to flash. Line 1 states this rule.
- The threshold lives in a `route` block of the next policy version; an older policy reads with the default.

Record versions: `tier-drop.route_inputs/1` (schema name `route_inputs`); `tier-drop.route_record/2`, which adds `inputs.route_inputs` (in full: small, typed, no task text) and the new triggers. Readers of `routes.jsonl` accept `/1` and `/2`. CLI: `tier-drop route … --inputs in.json`.

Steps: 1. Tests first: each frontier tag alone gives `frontier`; `core_success_bp` of exactly 500 gives `frontier` and 501 does not; `flash_named_file_boundary` (with fan-out 0 and the tag, `named_file_count` 1 gives `flash` and 2 gives `outrider-scout`); `flash_fan_out_boundary` (with one named file and the tag, `dependency_fan_out` 0 gives `flash` and 1 gives `outrider-scout`); a missing `exact_change_specified` tag gives `outrider-scout`; `probe_never_gates_flash` (an otherwise-flash task with a probe of `core_success_bp` 9999 or 501 still gives `flash`); `probe_without_metrics_never_gives_flash` (a probe of `core_success_bp` 9999 and no static metrics gives `outrider-scout`); `frontier_tag_beats_flash_conditions`; a decision-shaped task with flash-extreme metrics still gets `system-1` (Stage 0 first); `move_up_skips_empty_core_to_frontier` and `move_up_never_reaches_frontier_elite` (registry/3 fixture); `frontier_assignment_with_no_frontier_model_gets_no_route` (a frontier tag, no fitting frontier-class model, fitting flash models: issue `no_llm_candidate`, no route); `core_success_bp` 10001 is refused at parse; an older policy reads with the default; `route_record_v1_lines_still_read`. 2. Implement. 3. The `--inputs` flag and an integration test.

Checks: as S-25, plus `git diff <base> -- crates/core/src/plan.rs crates/core/src/decision.rs crates/core/src/adjacent.rs` empty.
Leaves out: running or training a probe (the harness runs it; a trained probe needs mister-clean evidence); computing static metrics (the harness reads the repository); calibrating the threshold.
Rollback: revert the branch. Evidence: the outputs, and one route per Stage 1 outcome.

## V-26 Verify Stage 1 — kind: verify — verifies S-26

QA (a different family from the author) reruns every S-26 check on the frozen tip. Fail-without mutants:
- (a) check the flash rule before the frontier rule (`frontier_tag_beats_flash_conditions`);
- (b) allow `dependency_fan_out <= 1` (`flash_fan_out_boundary`: fan-out 1 gives `flash`);
- (c) restore a probe veto on the flash rule, sending an otherwise-flash task to outrider when `core_success_bp` is below 9000 (`probe_never_gates_flash`, its 501 case), or treat absent static metrics as satisfying the flash rule (`probe_without_metrics_never_gives_flash`);
- (d) use `<` instead of `<=` for the near-zero threshold (the 500 boundary test);
- (e) evaluate Stage 1 before Stage 0 (the decision-shaped test);
- (f) let the move up reach `frontier-elite` (`move_up_never_reaches_frontier_elite`);
- (g) accept 10001 basis points (the parse test);
- (h) fall back down to flash when frontier is empty (`frontier_assignment_with_no_frontier_model_gets_no_route`).

---

## S-27 Stage 2, post-outrider assignment — kind: implement — epic E2

Element 3. Requirements (provisional): R-64. Depends on: V-26 accepted and S-26 merged; and, before dispatch, the `ScoutTelemetryPacket` schema agreed by this repository's PM and the outrider PM and recorded, with its sha256, in an amendment here and in outrider's plan. The fields below are exactly the nine of the scout prompt; no field is added here. If the agreement changes them, this contract changes first.
Write prefixes: `crates/core/src/scout.rs` (new), `crates/core/src/route.rs`, `crates/core/src/lib.rs` (schema name only), `crates/core/tests/`, `crates/cli/src/main.rs` (the `route` flags only), `crates/cli/tests/`.

Types (the scout prompt's packet, quotes normalized):
- `ScoutTelemetryPacket`: `mode: ScoutMode` (one value, `scout`), `turns_used: u8`, `files_implicated: Vec<String>`, `modules_crossed: u32`, `repro_status: ReproStatus`, `repro_command: Option<String>`, `edit_nature: EditNature`, `scout_health: ScoutHealth`, `handoff_summary: String`.
- `ReproStatus`: `reproduced`, `not_reproduced`, `no_test_exists`.
- `EditNature`: `additive`, `trivial_local_fix`, `localized_refactor`, `interface_change`, `state_or_concurrency`, `multi_site_refactor`.
- `ScoutHealth`: `clean_localization`, `ambiguous_root_cause`, `search_loop_or_dead_end`.
- The packet as outrider emits it carries no version, so the engine stores it inside `tier-drop.route_inputs/2` (`scout`), which is stamped, with `scout_sha256` over its canonical JSON in the record.
- `Trigger` gains, rendered with observed values: `files_at_most_2`, `one_module`, `reproduced`, `edit_additive_or_trivial`, `clean_localization`, `files_3_to_6`, `two_modules`, `no_test_exists`, `localized_refactor`, `files_over_6`, `modules_3_or_more`, `edit_interface_change`, `edit_state_or_concurrency`, `edit_multi_site_refactor`, `ambiguous_root_cause`, `search_loop_or_dead_end`, `not_reproduced`, `no_rule_matched`, `scout_packet_ignored_pre_llm_tier_open`.

Rules, taken from the prompt with the three readings line 1 states, and checked in this order (`n` = `files_implicated.length`, `m` = `modules_crossed`):
1. Escalate to `frontier` if any holds: `n > 6` or `m >= 3`; `edit_nature` is `interface_change`, `state_or_concurrency` or `multi_site_refactor`; `scout_health` is `ambiguous_root_cause` or `search_loop_or_dead_end`; `repro_status` is `not_reproduced` (reading, stated in line 1: the prompt's "despite targeted searching" has no packet field, so it is not checked).
2. Keep on `flash` if all hold: `n <= 2` and `m == 1`; `repro_status` is `reproduced`; `edit_nature` is `additive` or `trivial_local_fix`; `scout_health` is `clean_localization` (reading, stated in line 1: "a clear, localized root cause" is this same condition, because no other field carries it).
3. Route to `core` if any holds: `3 <= n <= 6` or `m == 2`; `repro_status` is `no_test_exists`; `edit_nature` is `localized_refactor` (reading, stated in line 1: the prompt's "moderate refactoring or localized cleanup with clear boundaries").
4. No rule matched: `core`, trigger `no_rule_matched`. Given rules 1 to 3, this is reachable only with `m == 0` and every other field flash-like. It is the plan's own rule (open question 5).
- Every trigger that holds in the deciding rule is recorded. Stage `post_outrider_route`. `handoff_context` is `handoff_summary`, copied verbatim; the engine never parses it. The move-up rule of S-26 applies to an empty assigned tier.
- Packet checks: `turns_used > 3` is refused (`scout_turn_cap_exceeded`, the scout prompt's hard cap); an unknown field or value is refused at parse with its path. No other check is added: a packet with `turns_used` 0 or 1 is accepted, because the scout prompt's 2 to 3 turns is an objective and its hard limit is the cap of three (line 1 states this).
- Stage 0 runs first on every call. If it now assigns a pre-LLM tier (a disqualification was withdrawn, say), that route wins, the packet is recorded, and the trigger `scout_packet_ignored_pre_llm_tier_open` is added. When a packet is present, Stage 1 is not evaluated.

Record versions: `tier-drop.route_inputs/2` (adds `scout`); `tier-drop.route_record/3` (adds `scout_sha256` and the new triggers). Readers accept the older versions of each. Schema name `scout_telemetry_packet`. CLI: the packet arrives inside `--inputs`.

Steps: 1. Tests first: `stage2_matches_an_independent_transcription_of_the_prompt` (a grid over `n` in {0, 1, 2, 3, 6, 7}, `m` in {0, 1, 2, 3}, and every value of the three enums, compared with an oracle function in the test written from the prompt's three bullet lists plus every Stage 2 rule line 1 states: the three readings and the `m == 0` rule); the boundary tests at `n` 2/3 and 6/7 and `m` 1/2/3; each frontier trigger alone on an otherwise flash packet gives `frontier`; each core trigger alone gives `core`; `frontier_beats_core` (`n` 4 with `interface_change`); `modules_zero_gives_core_no_rule_matched`; `turns_used_4_is_refused`; `turns_used_1_is_accepted`; `mode_other_than_scout_is_refused`; `unknown_packet_field_is_refused`; `handoff_context_is_the_summary_verbatim`; `packet_ignored_when_system_1_open`; `prompt_example_packet_parses` (the scout prompt's example with quotes normalized and the implied closing brace added). 2. Implement `scout.rs` and the rules. 3. CLI integration test.

Checks: as S-26.
Leaves out: running outrider and its scout mode (outrider repository); any change to outrider; re-routing while a worker runs; reading `handoff_summary`.
Rollback: revert the branch. Evidence: the outputs, and one route per Stage 2 outcome.

## V-27 Verify Stage 2 — kind: verify — verifies S-27

QA (a different family from the author) reruns every S-27 check on the frozen tip and writes its own oracle, without reading the author's, over the same grid: the prompt's three bullet lists plus every Stage 2 rule line 1 states (the three readings and the `m == 0` rule). QA fails a cell only where the implementation disagrees with that oracle, that is, where it applies a rule neither the prompt nor line 1 states, or breaks one they do. `modules_zero_gives_core_no_rule_matched` stays the test of the `m == 0` cell. Fail-without mutants:
- (a) `n >= 6` instead of `n > 6` for frontier (the 6/7 boundary test);
- (b) keep flash with `n <= 3` (the 2/3 boundary test);
- (c) drop `not_reproduced` from the frontier triggers (its single-trigger test);
- (d) check core before frontier (`frontier_beats_core`);
- (e) accept `turns_used` 4 (`turns_used_4_is_refused`);
- (f) keep `localized_refactor` on flash (its single-trigger test);
- (g) fill `handoff_context` from `repro_command` (`handoff_context_is_the_summary_verbatim`).

---

## S-28 frontier-elite after a frontier deadlock — kind: implement — epic E2

Element 3, its last clause. Requirements (provisional): R-65. Depends on: V-27 accepted and S-27 merged.
Write prefixes: `crates/core/src/route.rs`, `crates/core/src/policy.rs`, `registry/policy.default.json`, `crates/core/tests/`, `crates/cli/tests/`.

Types: `FrontierDeadlock { attempt_id }`, the harness's mark on a recorded attempt; `tier-drop.route_inputs/3` adds `frontier_deadlock: Option<FrontierDeadlock>`. `DeadlockInvalid`: `unknown_attempt`, `other_task`, `not_frontier_class`, `attempt_succeeded`. Policy field `route.frontier_elite_preauthorized: bool`, default `false`, in the next policy version. `Trigger` gains `frontier_deadlock` (rendered with the attempt id), `frontier_elite_preauthorized`, `frontier_deadlock_no_elite_candidate`.

Rules:
- The mark is valid only when the attempt is among the supplied attempts, belongs to this task, is a single on a model whose execution tier is `frontier`, and did not succeed (its outcome is not `answered`, or it is `answered` and fails the floors). Otherwise there is no route: issue `deadlock_attempt_invalid` with the `DeadlockInvalid` value.
- With a valid mark and at least one fitting, untried `frontier-elite` single (the same shape, family and QoS checks as `fitting_models`, without its elite exclusion), the route assigns `frontier-elite`, with `requires_approval` `true` unless `frontier_elite_preauthorized` is set. The prompt has no stage for this, so the route keeps the stage that assigned frontier: `post_outrider_route` when a scout packet is in the inputs, otherwise `pre_dispatch_extreme`.
- With a valid mark and no elite candidate, the route stays on `frontier` with trigger `frontier_deadlock_no_elite_candidate`.
- Without a mark no route ever assigns `frontier-elite`.
- `tier-drop.route_record/4` adds `preauthorized: bool`; its validator refuses `frontier-elite` with `requires_approval: false` unless `preauthorized` is `true` (`requires_approval_missing`).

Steps: 1. Tests first: `no_elite_without_a_deadlock` (the S-26 and S-27 grids with an elite model in the registry never assign it); `deadlock_on_frontier_attempt_proposes_elite_with_approval`; `preauthorized_elite_needs_no_approval`; one test per `DeadlockInvalid` value; `deadlock_without_elite_candidate_stays_frontier`; `elite_route_keeps_the_stage_that_assigned_frontier` (with and without a packet). 2. Implement.

Checks: as S-26.
Leaves out: detecting a deadlock (the harness); the approval itself (the owner or the harness's approval flow); an elite spend limit.
Rollback: revert the branch.

## V-28 Verify frontier-elite after a deadlock — kind: verify — verifies S-28

QA (a different family from the author) reruns every S-28 check on the frozen tip. Fail-without mutants:
- (a) propose elite without a mark (`no_elite_without_a_deadlock`);
- (b) accept a mark on a `core`-class attempt (the `not_frontier_class` test);
- (c) accept a mark on a successful attempt (the `attempt_succeeded` test);
- (d) set `requires_approval` false without pre-authorization (`deadlock_on_frontier_attempt_proposes_elite_with_approval`).

---

## S-29 Switchyard: embed libsy (crate `switchyard-libsy` 0.4.0) and compare with the single-model baseline — kind: implement — epic E2

Element 4. Requirements (provisional): R-66. Depends on: V-28 accepted and S-28 merged (the comparison needs the full router, and `route_inputs/4` follows S-28's `/3`); S-23 merged (costs in micro-USD).
Write prefixes (if approved): `crates/switchyard-adapter/` (new), `Cargo.toml` (workspace members only), `Cargo.lock`, `crates/core/src/baseline.rs` (new), `crates/core/src/route.rs`, `crates/core/src/lib.rs` (module registration and schema names only), `crates/core/tests/`, `crates/cli/src/main.rs` (one subcommand and the `route` flags), `crates/cli/tests/`.

Status: dispatchable only after the five checks below are recorded with evidence in an amendment and the owner approves that amendment.

Before dispatch, verify and record:
1. **Licence.** crates.io lists `switchyard-libsy` 0.4.0 as `license = "Apache-2.0"` (read 2026-12-16), compatible with this repository's Apache-2.0. Still to check: the `LICENSE` file inside the packaged crate says the same.
2. **Pin and compiler floor.** libsy is published on crates.io as the package `switchyard-libsy` (the name the Switchyard note gives); its newest of three published versions is 0.4.0, published 2026-11-23, with crates.io checksum `addc771780416dd76392318a993393b28059111343ef2f1f58b3c7cf233098e1`, `rust-version` 1.96.1 and edition 2024 (all read from the crates.io API on 2026-12-16). The dependency is `switchyard-libsy = "=0.4.0"`, never a range (Switchyard is pre-1.0), and the checksum `Cargo.lock` records must equal the one above. This workspace builds with toolchain 1.98.1 (`rust-toolchain.toml`), which meets the 1.96.1 floor, but declares `rust-version = "1.91"` (`Cargo.toml`); the adapter crate declares its own `rust-version = "1.96.1"`. Still to check before dispatch: the crate builds on 1.98.1 in this workspace.
3. **Call surface.** crates.io lists no features for 0.4.0 and no direct `pyo3` dependency; its direct dependencies include `tokio`, `switchyard-protocol` 0.4 and `opentelemetry`. Still to check: `cargo tree -p tier-drop-switchyard -e normal,build` lists no `pyo3` anywhere in the tree, and no `build.rs` in the tree downloads anything or builds Python. Each function called is read with its transitive calls; any that opens a socket or file is named.
4. **Integration choice.** Embedded libsy, or one of the gateways the note lists (Agent Router on Envoy, LiteLLM experimental, NeMo Relay with a Python source build, OpenRouter's hosted `nvidia/switchyard`), with the reason. The proposal is embedded libsy: no service, no Docker, no Python. `switchyard-server` is a demo and is out.
5. **What it replaces and what stays custom** (the record the Switchyard task asks for, written before the comparison and updated after it):
   - Stays custom: Stage 0 and the outrider scout (the task says so), the Stage 2 rules (the owner wrote them on Dec 9), the route object and the ledger.
   - Candidate replacements, each decided by the comparison: libsy's prefill routing as the producer of S-26's `PrefillProbe` (only if item 3 clears it and a usable checkpoint exists); libsy's Execution (`stage_router`) or Task (`llm_classifier`) algorithm as a second producer of the flash, core or frontier choice after the scout; `Algorithm::run_stream` as the harness's model-call loop.
   - Out unless the owner asks: re-routing while a worker runs, which the Dec 9 prompt does not describe beyond the frontier deadlock.

What the slice builds:
- A new workspace crate at `crates/switchyard-adapter/`, package `tier-drop-switchyard`, with `switchyard-libsy = "=0.4.0"` and `rust-version = "1.96.1"`; neither `crates/core` nor `crates/cli` depends on it. Its binary `tier-drop-switchyard` is called by the harness and writes `tier-drop.switchyard_verdict/1`: `libsy_version` (the `switchyard-libsy` version), `algorithm` (`SwitchyardAlgorithm`: `auto`, `task`, `execution`, `composite`), `chosen_model_id` (a registry model id), `chosen_execution_tier` (`flash`, `core` or `frontier`, mapped through the registry). One adapter module does the mapping, so a later libsy version touches one file. The harness makes every model call.
- `tier-drop.route_inputs/4` adds `switchyard: Option<SwitchyardVerdict>`; `tier-drop.route_record/5` records it with trigger `switchyard_agrees` or `switchyard_differs` (rendered with its tier). When the two differ, the route's own rule decides and libsy's verdict is only recorded. Only the owner can change that order, after the comparison.
- The comparison. Three configurations, each run by the harness into its own ledger directory over the same held-out tasks (S-22's split): (A) the single-model baseline, one model named by the owner for every task; (B) this router; (C) this router, with the harness dispatching to libsy's recorded choice instead of the route's Stage 2 tier, for this comparison only (the engine is unchanged). A pure function `compare_baselines` reads the attempts of the three ledgers and writes `tier-drop.baseline_comparison/1`: per configuration, tasks attempted, tasks completed with every floor passed, the Wilson 95% interval of that rate (S-22's computation), cost per completed task in micro-USD (total cost divided by completed tasks; `null` when none completed), and p95 latency. CLI `tier-drop baseline compare --ledger A --ledger B --ledger C`.
- The loop's bound: at most `BASELINE_TASKS_GUESS = 30` tasks per configuration, and a spend cap in micro-USD that the owner sets before the run. The run stops at the cap, and the comparison then says it is partial and draws no conclusion.
- Afterwards the record of item 5 is completed in a new amendment with the comparison's numbers.

Steps: 1. Tests first: `libsy_requirement_is_exactly_0_4_0` (reads `crates/switchyard-adapter/Cargo.toml` with `include_str!` and fails unless the key `switchyard-libsy` has the requirement exactly `=0.4.0`); `libsy_lock_checksum_matches_crates_io` (reads `Cargo.lock` the same way and fails unless the `switchyard-libsy` 0.4.0 entry has the checksum in item 2); `core_does_not_depend_on_libsy` and `cli_does_not_depend_on_libsy` (read those manifests the same way and fail if either names `switchyard-libsy`); `switchyard_verdict_never_changes_assigned_tier` (the S-27 grid with a differing verdict); `cost_is_per_completed_task` (two completed tasks out of four, total cost 100 micro-USD: 50, not 25); `no_completed_task_gives_null_cost`; `partial_run_draws_no_conclusion`. 2. Add the crate and the adapter. 3. Run `cargo tree` for items 3 and 4 and the core's wasm build.

Checks: as S-26, plus `cargo tree -p tier-drop-core` and `cargo tree -p tier-drop-cli` list no `switchyard-libsy`; `cargo tree -p tier-drop-switchyard -e normal,build` lists no `pyo3`.
Leaves out: libsy as a service; its server, benchmark harness (Python and Docker) and prefill router unless item 3 clears it; any Python; replacing the Stage 2 rules without the owner's decision after the comparison.
Rollback: revert the branch.

## V-29 Verify the libsy embedding and the comparison — kind: verify — verifies S-29

QA (a different family from the author) reruns the five checks and every S-29 check on the frozen tip, and recomputes one configuration's cost per completed task by hand from its ledger. Fail-without mutants:
- (a) move the dependency into `crates/core/Cargo.toml` (`core_does_not_depend_on_libsy`);
- (b) loosen the pin to `0.4` (`libsy_requirement_is_exactly_0_4_0`);
- (c) add `pyo3` as a dependency of `crates/switchyard-adapter` (the `cargo tree -p tier-drop-switchyard` check lists it; `switchyard-libsy` 0.4.0 has no feature that could be turned on instead);
- (c2) change the checksum recorded for `switchyard-libsy` in `Cargo.lock` by one character (`libsy_lock_checksum_matches_crates_io`);
- (d) let the libsy verdict replace the route's tier (`switchyard_verdict_never_changes_assigned_tier`);
- (e) divide total cost by attempts instead of completed tasks (`cost_is_per_completed_task`).

---

## S-30 The joint Tokedex keep/drop verdict — kind: decide — epics E2 E5

Element 5. A decision record, not code. Requirements: none. Depends on: the joint verdict of the model-tier-drop PM and the model-atlas PM; this slice records it and cannot finish before it exists.

What must exist:
1. A position paper by the model-tier-drop PM, kept outside this repository in the private evidence root, opening with a "Files opened" section. It compares Tokedex's routing decision, fallback and agent interface with the Dec 7 routing-pattern spec (which this plan's author has not opened), and covers the fork notes in the task: upstream takes no outside pull requests, and Docker Compose is the recommended gateway path while the owner avoids Docker, so `npm start` and the in-process Rust SDK are checked.
2. A position paper by the model-atlas PM, with its own "Files opened" section, comparing Tokedex's provider-knowledge dataset with models.dev and Catwalk.
3. The joint verdict, exactly one of `adopt_as_is`, `fork_and_adapt` or `borrow_ideas_only`, with reasons and the fork decision, recorded as the one-line outcome in the task "Consider Tokedex capabilities and possibly fork" (each PM adds its own line to `claimed_by`; per the PO order, nothing else in the vault is edited).
4. In this repository, `plan/amendments/<date>-tokedex-verdict.md`: the verdict, both papers named with their sha256, and any follow-on slice named as a later proposal. No slice in this file changes because of it.

Write prefixes: `plan/amendments/<date>-tokedex-verdict.md` (new). It touches no code and may run beside any slice above.
Proofs: (1) each paper's sha256 equals the value in the amendment; (2) the amendment's verdict line is exactly one of the three values and equals the task's outcome line; (3) each paper contains a "Files opened" heading.

## V-30 Verify the Tokedex verdict record — kind: verify — verifies S-30

QA (a different family from the author) reopens both papers, the task and the amendment. Fail-without mutants:
- (a) change one byte of a paper (proof 1);
- (b) write the verdict as `adopt` (proof 2);
- (c) remove the "Files opened" heading from one paper (proof 3).

---

## Open questions for the owner

1. Tier vocabulary: should core and frontier-elite be classes inside `frontier`, set by the registry/3 field `execution_tier` (proposed), or two new tier ids, `core` and `frontier_elite`, appended to the enum (ordinals 6 and 7, placed on the ladder between `cheap_generalist` and `frontier` and off the default ladder respectively), after telling PM-MISTER-CLEAN?
2. Do you accept tier names as closed enums in code, with only model ids and tier membership coming from the runtime registry, against the task's "tier IDs resolve from runtime fleet config, never hardcoded"?
3. Tailored models count as specialized-slm, and the default `tailored_first: true` tries them before system-1. Should the default become `false`, so Stage 0 follows the prompt's order exactly?
4. Should deterministic tools (codemods, static validators, rule engines) be registry entries in `system_one`, as S-24 proposes?
5. A scout packet with `modules_crossed == 0` and every other field flash-like matches none of the prompt's rules. Should it go to core (proposed), to frontier, or be refused?
6. When the assigned tier has no fitting model, should the route move up to the next execution tier that has one (proposed), or refuse?
7. Is a frontier deadlock rightly a frontier-class attempt that the harness marks, and is pre-authorization for frontier-elite one policy flag, or should it be set per task?
8. Is the `TaskTag` list right, and is the near-zero core threshold of 500 basis points acceptable as a named guess? (The probe does not gate the flash extreme; say if it should, and at what value.)
9. When every tier is closed for a task, is "no route, exit 1" right?
10. For S-29: which model is the single-model baseline, what is the spend cap, may libsy ever replace the Stage 2 rules after the comparison, and should re-routing while a worker runs be planned at all?
11. The replaced proposal's turn and tool signals, switch cost, systemone judge and dispatch record are not in the Dec 9 prompt and are dropped here. Should any of them return as a later amendment?
12. Unchanged by this plan, and still yours: does a passed-over tier count as one escalation step for `adjacent` (`plan/amendments/2026-10-31-adjacent-escalation.md`)? No slice here calls `adjacent`.
