# Amendment 2026-12-15 (proposed): pre-dispatch routing signals, S-24 to S-28

Status: PROPOSED by PM-MODEL-TIER-DROP for the owner's approval. No slice below is dispatched until the owner approves this plan revision by name.

Source: the owner's order of 2026-12-15, item 5, and its routing review, section (a) (both kept outside this repository). The contracts below move into `plan/contracts.md` and `plan/requirements.md` only after that approval; until then they bind nothing.

## Need

Today the engine has no input that describes the session a dispatch belongs to. `plan_next` takes the task, registry, disqualifications, attempts and policy and nothing else (`crates/core/src/plan.rs:321-327`). It walks the ladder from the bottom and stays on the lowest tier that is neither structurally skipped nor disqualified. It offers that tier's untried singles, then its compositions. When every one of them has an attempt, it still returns that tier, with no candidates, while it waits for a disqualification (`crates/core/src/plan.rs:359-406`). A tier is left only after a recorded disqualification (`plan/requirements.md:40`, R-12). So a coding session with three failed turns and no disqualification stays on its tier, and the engine cannot see a context compaction at all. The engine also cannot see what a switch costs. Its only notion of identity is a model id and a reasoning level (`crates/core/src/candidate.rs:12-17`), with the route held as the model's `deployment_id` (`crates/core/src/registry.rs:107`). Prices are float USD per million tokens, with no cached-input price (`crates/core/src/registry.rs:69-74`). The one routing record, `tier-drop.routing_decision/1`, is written after attempts exist and records what won (`crates/core/src/decision.rs:87-124`, `176-182`). It does not record why a dispatch went to one candidate before any attempt was made, and it does not record a digest of the inputs that choice used.

## Ownership boundaries

| Concern | Owner |
|---|---|
| Routing decisions: which tier and candidate a dispatch goes to, the signal rules, the dispatch record | model-tier-drop (this repository) |
| Model facts: lineage, context window, list prices, cached-input prices, route ids, card ids | model-atlas, read through the pinned export (`crates/cli/src/atlas.rs`, R-25) |
| Eval evidence: outcomes, case studies, judge calibration, the result row format | mister-clean |
| What runs where: deployments, admission, warm-cache and session placement, measured prefill speed | llm-serve |

This repository never measures a model, never decides placement and never stores eval rows. It receives facts from the other three as typed input and records which facts it used.

## Shared rules that bind the design

- **Card join.** A model is joined to model-atlas only through `atlas_ref`, of the form `model-atlas:<card>@<export_version>` (amendment 2026-12-15, registry/2). A model string from a provider or a serving tool is never a join key. A missing card stays absent.
- **Tier ids.** `system_one`, `specialised`, `cheap_generalist`, `frontier` and `tailored` are never renamed. New records use these ids.
- **Money.** Every new money field is an integer count of micro-USD (`u64`, suffix `_micro_usd`). An unpriced value is `null`, never `0`. A local route is unpriced unless a price is supplied; it may carry a wall-time basis instead. These slices depend on S-23 (money without floats), which defines the conversion of existing prices.
- **Records.** Every new persisted record carries `schema_version` (`tier-drop.<name>/<n>`) and `record_sha256` over its canonical JSON (`crates/core/src/canonical.rs`). Ledger files are append-only; a record is never rewritten. A reader refuses a newer version and names both versions. A reader that accepts exactly one version, such as the pure `signal_plan` answer below, refuses every other version and names the version it was offered and the version it accepts.
- **Identity.** A dispatch target is named by five parts: model (registry `model_id`), build or quant (`build`, `null` when unknown and never guessed), route (the registry `deployment_id`, with the model-atlas route id when the pinned export has one), harness (an id the caller supplies) and reasoning level (one of the model's registry levels). The registry does not model harnesses (amendment 2026-10-31); the harness part is carried in input and records only, never used to filter candidates.
- **Purity.** `crates/core` reads its arguments and returns a value. It runs no model and reads no file, clock or network. Every signal, price, cache state and judge answer arrives as a typed argument. Harnesses execute; the engine plans and records.

## Sequencing

The four slices run in order S-24, S-25, S-26, S-27, each after the previous one is accepted. All of them write `crates/core/src/policy.rs` and `registry/policy.default.json`, which S-22 and S-23 also write, so none of them runs beside S-22 or S-23 (write prefixes are exclusive). Requirement ids R-60 to R-64 and test ids T-60 to T-64 are provisional; they sit in an unused block, so that S-22 and S-23 can take the free ids R-27, R-28 and R-29 (R-30 onward is taken). Where a slice says "the next policy version", it means the next unused `tier-drop.policy/<n>` after whatever S-22 and S-23 publish; each version still accepts the older ones, with the new blocks taking their documented defaults.

---

## S-24 First pre-dispatch signal: free turn and tool signals — kind: implement — epic E2

Requirements (provisional): R-60 (signal input and verdict), R-61 (forced step up). Depends on: S-21, S-22 and S-23 merged. S-21 brings the `adjacent` module and its effective ladder to main.
Write prefixes: `crates/core/src/signals.rs` (new), `crates/core/src/lib.rs` (module registration and the schema name only), `crates/core/src/plan.rs` and `crates/core/src/adjacent.rs` (visibility changes only, so the single-candidate order and the up step can be reused), `crates/core/src/policy.rs`, `registry/policy.default.json`, `crates/core/tests/`, `crates/cli/src/main.rs` (one subcommand), `crates/cli/tests/`.

Types (closed enums, `deny_unknown_fields`, exhaustive `match` with no `_` arm):
- `Identity`: `model_id`, `build: Option<String>`, `route: { deployment_id, atlas_route: Option<String> }`, `harness: String`, `reasoning_level`. It is validated against the registry with the issues `identity_unknown_model`, `identity_unknown_level` and `identity_route_mismatch` (the deployment differs from the model's).
- `SignalKind`: `repeated_failure`, `critical_error`, `compaction`, `tests_passing`, `write_intent`, `turn_depth`.
- `Signal` (tagged by `kind`): `repeated_failure { consecutive: u32 }` (consecutive failed turns on the current identity); `critical_error { class: CriticalErrorClass }`; `compaction { count: u32 }`; `tests_passing { passed: u32, failed: u32 }`; `write_intent { scope: WriteScope }`; `turn_depth { turns: u32 }`.
- `CriticalErrorClass`: `tool_error`, `malformed_output`, `model_refusal`, `harness_abort`. The set is an open owner question; the type stays closed whatever it holds.
- `WriteScope`: `none`, `workspace`, `outside_workspace`.
- `SignalEffect`: `force_stronger`, `lean_stronger`, `lean_hold`, `none`.
- `SignalVerdict`: `force_stronger`, `hold`, `ambiguous`.
- `ForceStep`: `none` (no step was asked for), `stepped`, `already_top`, `no_lawful_step` (`one_tier_up` returned no move; possible only under reading B below).
- `Resolution`, the full closed set across S-24 to S-26: `forced_by_signal`, `held_by_signals` (no force and no lean-stronger, including the case of no signal at all), `ambiguous_held`, `held_for_warm_cache`, `judge_force`, `judge_hold`, `judge_fallback_held`. S-24 emits the first three; S-25 adds `held_for_warm_cache`; S-26 adds the three judge values. Each `signal_plan` version lists exactly the values it can emit. A plan carries both `resolution` (why) and `step` (what happened to the tier).

Rules:
- Effects, as one exhaustive table in code: `repeated_failure` with `consecutive >= policy.signals.repeated_failure_min` forces; `compaction` with `count >= 1` forces; `critical_error` leans stronger; `write_intent` with scope `workspace` or `outside_workspace` leans stronger; `turn_depth` with `turns >= policy.signals.turn_depth_lean` leans stronger; `tests_passing` with `passed > 0` and `failed == 0` leans hold; every other value has no effect.
- Verdict: any force gives `force_stronger`. Otherwise any lean-stronger gives `ambiguous`, whether or not a lean-hold is also present. Otherwise `hold`.
- `force_stronger` (resolution `forced_by_signal`) moves the dispatch one escalation step up from the base tier, exactly as `adjacent`'s `one_tier_up` (R-23) defines that step. It calls `one_tier_up` and adds no step rule of its own. The base tier is the current identity's tier, or `plan_next`'s tier when there is no current identity.
- Whether a skipped tier counts as one escalation step is still the owner's decision (open question 1; the same decision point as `plan/amendments/2026-10-31-adjacent-escalation.md`, "Owner decision point"). This plan does not settle it. The force follows whatever `one_tier_up` does after that decision:
  - Reading A (a tier with no fitting model, or disqualified for the family, counts as part of one step): the target is the next tier up with a fitting model, and the tiers between are listed in `passed_over` as `adjacent` lists them. `step: stepped`.
  - Reading B (only the neighbouring tier counts): when the neighbouring tier is empty or disqualified, `one_tier_up` returns nothing; the target is the base tier and `step: no_lawful_step`. `passed_over` is empty.
  - Under either reading, at the top of the effective ladder the target is the base tier and `step: already_top`.
- `hold` keeps the current identity's tier, or `plan_next`'s tier when there is none, with `step: none`. A plain hold has resolution `held_by_signals`. In this slice `ambiguous` also resolves to `hold`, with resolution `ambiguous_held`.
- A forced step applies to this dispatch only. It writes no `Disqualification`, changes no other task of the family, and leaves `plan_next` unchanged. Signals never move a dispatch down; a cheaper tier comes only from `plan_next` for a new task or from an `adjacent` down move chosen by the router.
- Thresholds live in a new `signals` block of the next policy version. Defaults: `repeated_failure_min = 2` and `turn_depth_lean = 30`. In code they are the constants `REPEATED_FAILURE_MIN_GUESS` and `TURN_DEPTH_LEAN_GUESS`: both are guesses with no measurement behind them, and the names say so. An older policy gets these defaults.

Surfaces: core `signal_plan(&Task, &Registry, &[Disqualification], &[Attempt], &Policy, &TurnSignals) -> SignalPlan`. The CLI command `tier-drop signal-plan --task t.json --registry r.json --signals s.json [--ledger DIR] [--policy p.json]` reads the signals from a file the harness wrote; the engine never reads them. The schema names `turn_signals` and `signal_plan` are added to `schemas()`.

Record versions introduced: `tier-drop.turn_signals/1` (input: `current: Option<Identity>` and `signals: [Signal]`); `tier-drop.signal_plan/1` (a pure answer like `AdjacentMoves`, not a ledger record: verdict, the effect of each signal, the base tier, the target tier, `step`, `passed_over`, `resolution`, and the candidates of the target tier in the existing single-candidate order); the policy's next version with its `signals` block.

Steps: 1. Tests first: one test per effect row; a mix of a force and a lean-hold gives `force_stronger`; a lone lean-stronger gives `ambiguous`, resolved `ambiguous_held`; no signal gives `held_by_signals` with `step: none`; a forced step from `cheap_generalist` lands on `frontier` in the example registry, `step: stepped`, never two steps up; for a decision-shaped task forced from `system_one`, where no `specialised` model fits, one test per reading, kept the way S-10 keeps its two (`plan/contracts.md` S-10 step 2: the reading in force is asserted, the other sits behind the same test-only switch): under reading A the target is `cheap_generalist` and `specialised` is in `passed_over`; under reading B the target is `system_one` with `step: no_lawful_step`; `already_top` at frontier; an older policy reads with the guess defaults; each of the three identity issues has a test; an unknown signal kind is refused at parse with the field path. 2. Implement `signals.rs`, reusing `adjacent` and the single-candidate order. 3. CLI subcommand and an integration test on the built binary over a temporary ledger.

Checks: `cargo fmt --all --check` exit 0; `cargo clippy --workspace --all-targets -- -D warnings` exit 0; `cargo test --workspace` exit 0; `cargo build -p tier-drop-core --target wasm32-unknown-unknown` exit 0; `grep -rnE "std::fs|std::net|std::time|SystemTime" crates/core/src/signals.rs` empty; `git diff <base> -- crates/core/src/decision.rs` empty; `git diff <base> -- crates/core/src/plan.rs crates/core/src/adjacent.rs` shows only visibility changes, and every existing `plan_*` and `adjacent_*` test passes unmodified; no comment line added in first-party code; `charter check --strict` exit 0; `gitleaks protect --staged --redact` exit 0.
Leaves out: switch cost (S-25); the judge (S-26); persisting the plan (S-27); any Worker tool (the hosted MCP stays parked); harness wiring that produces `turn_signals` (it comes in when a harness adapter slice names a consumer); down moves; calibrating the two thresholds against outcomes (that needs mister-clean eval rows).
Rollback: revert the branch. Evidence: the outputs, and the `signal-plan` output for a `generate` task with `repeated_failure { consecutive: 2 }` from a `cheap_generalist` identity.

## V-24 Verify the first pre-dispatch signal — kind: verify — verifies S-24

QA (a different family from the author) reruns every S-24 check on the frozen tip and confirms by hand that, for every model in the example registry as current identity with `compaction { count: 1 }`, the target equals `adjacent`'s `one_tier_up` target for that model, or the base tier when there is none. Fail-without mutants, each of which must turn a named test red:
- (a) let a lone lean-hold override a force (the mixed force/lean-hold test fails);
- (b) replace the call to `one_tier_up` with a step computed from `ladder`, so an empty `specialised` tier becomes the target (the reading-A test fails); with the test-only switch set to reading B, the same mutant takes a step where none is lawful (the reading-B test fails);
- (c) step two tiers on `repeated_failure` (the one-step test fails);
- (d) resolve `ambiguous` to `force_stronger` (the ambiguous-held test fails);
- (e) add a `_` arm to the effect match that returns `none` and delete the `compaction` row (the compaction test fails);
- (f) emit `ambiguous_held` for a hold with no signal at all (the no-signal test fails).
QA also confirms the core crate gained no `std::fs`, `std::net`, `std::time` or `SystemTime` use.

---

## S-25 Switch cost: cold-cache re-read and session affinity — kind: implement — epic E2

Requirements (provisional): R-62. Depends on: V-24 accepted and S-24 merged; S-23 merged (micro-USD prices).
Write prefixes: `crates/core/src/signals.rs`, `crates/core/src/switch.rs` (new), `crates/core/src/lib.rs` (module registration and the schema name only), `crates/core/src/policy.rs`, `registry/policy.default.json`, `crates/core/tests/`, `crates/cli/src/main.rs` (the `signal-plan` flags only), `crates/cli/src/atlas.rs` (reading the cached-input price, if the pinned export has one), `crates/cli/tests/`.

Types (closed enums):
- `CacheState`: `warm`, `cold`, `unknown`.
- `Affinity`: `same_identity`, `same_model_other_level`, `none`. A candidate's identity takes its model, route and reasoning level from the registry, and the harness from the current identity (one harness runs the session). Its build is carried over from the current identity when model and route match, and is otherwise `null`, because the registry records no builds. So a candidate is `same_identity` when its model, route and reasoning level equal the current identity's. It is `same_model_other_level` when model and route match but the level differs. Every other candidate is `none`. A route cannot differ for one model id, because `identity_route_mismatch` (S-24) refuses a current identity whose route is not the model's deployment.
- `SwitchInput`: `current: Option<Identity>`, `cache: CacheState`, `transcript_tokens: u64`, and per candidate model `prices: { input_micro_usd_per_mtok: Option<u64>, cached_input_micro_usd_per_mtok: Option<u64> }` and `prefill_tokens_per_second: Option<u32>`.
- `CostBasis`: `priced`, `priced_without_cache_discount`, `wall_time`, `unknown`.

Rules:
- Prices come from model-atlas through the CLI's pinned-export reader. The prefill speed and the cache state come from llm-serve through the harness. The engine receives all of them as `SwitchInput` and never looks them up.
- The re-read cost of moving to a candidate is `transcript_tokens × input price / 1_000_000`, rounded up to whole micro-USD. Only the `same_identity` candidate with a `warm` cache uses the cached-input price instead; a `same_model_other_level` or `none` candidate always pays the input price. When that warm candidate's cached-input price is `null` and its input price is known, the input price is used, with basis `priced_without_cache_discount`, so a missing discount neither makes the warm model unknown nor sends it to the end of the order. An unknown input price makes the cost `null` with basis `unknown`, never `0`. A local route with no price and a known, non-zero prefill speed gets basis `wall_time` and a re-read time in milliseconds (`transcript_tokens × 1000 / prefill_tokens_per_second`, rounded up). A prefill speed of `0` counts as unknown: the basis is `unknown`, and nothing is divided.
- Inside the target tier, the order is: the owner's preferences first, unchanged (open-weight, then local; R-12), then the re-read cost plus list cost ascending, with an unknown cost after every known cost in the same preference group, then registry position. Switch cost never moves a candidate across tiers and never overrides `force_stronger`; a forced step pays the switch.
- Switch cost resolves an `ambiguous` verdict to `hold` (resolution `held_for_warm_cache`) only when all of these hold: the current identity has a `warm` cache; it is still a fitting candidate in its tier; and the re-read cost of the step-up candidate exceeds `policy.signals.switch_hold_micro_usd`, or, when that candidate is unpriced, its re-read time exceeds `policy.signals.switch_hold_wall_ms`. The step-up candidate is the first fitting candidate, in the existing single-candidate order (owner preferences, then list cost, then registry position, without switch cost), of the tier that `one_tier_up` gives from the current identity. When `one_tier_up` gives no tier (`already_top`, or `no_lawful_step` under reading B), no step up exists and the verdict resolves `ambiguous_held`. In every other case the verdict stays `ambiguous`. That remaining case is exactly the input S-26 sends to the judge.
- Thresholds: `switch_hold_micro_usd = 20000` and `switch_hold_wall_ms = 15000`. In code they are `SWITCH_HOLD_MICRO_USD_GUESS` and `SWITCH_HOLD_WALL_MS_GUESS`, both guesses.

Record versions introduced: `tier-drop.switch_input/1` (input); the schema name `switch_input`; `tier-drop.signal_plan/2`. It adds, per candidate, `affinity`, `reread_micro_usd: Option<u64>`, `reread_wall_ms: Option<u64>` and `cost_basis`, and adds `held_for_warm_cache` to the resolutions. Because readers deny unknown fields, from this slice on the engine writes `/2` only and accepts no other version. Any other version given as input is refused with an issue naming the version offered and `/2`. S-26 then reads `/2` and writes `/3`. The policy's `signals` block gains the two thresholds under the next policy version.

Steps: 1. Tests first: `warm_cache_discount_is_for_the_exact_identity_only`: with a `warm` cache, the `same_identity` candidate is charged the cached-input price, and, in the same test, the same model at another reasoning level (`same_model_other_level`) is asserted to be charged `input_micro_usd_per_mtok`; a warm `same_identity` candidate with a `null` cached price and a known input price is charged the input price with basis `priced_without_cache_discount`; a candidate with an unknown input price has a `null` cost and sorts after the known costs of its preference group; a local unpriced route with a known prefill speed gets `wall_time`; a prefill speed of `0` gives basis `unknown` and no re-read time; the step-up candidate is taken in single-candidate order: when the tier above holds an open-weight model with a re-read cost over the threshold and a cheaper closed-weight model under it, the open-weight model is first and the hold fires, and with `prefer_open_weight` off the cheaper model is first and the verdict stays `ambiguous`; `ambiguous` at the top of the ladder resolves `ambiguous_held`; a `/1` plan given as input is refused naming `/1` and `/2`; a force at a high switch cost still steps up; `ambiguous` with a warm cache and an expensive step up resolves `held_for_warm_cache`; `ambiguous` with a `cold` cache stays `ambiguous`; an `unknown` cache never resolves; costs are integers (a JSON float in a price is refused at parse); the open-weight preference still ranks above cost. 2. Implement `switch.rs` and the plan changes. 3. CLI flag `--switch sw.json`, and an integration test.

Checks: as S-24, plus `git diff <base> -- crates/core/src/plan.rs crates/core/src/decision.rs crates/core/src/adjacent.rs` empty.
Leaves out: measuring prefill speed or cache state (llm-serve); admission or overload checks (llm-serve's admission ledger); predicting transcript growth; token-mix weighting of list cost beyond what S-23 defines; the judge (S-26); persisting the plan (S-27).
Rollback: revert the branch. Evidence: the outputs, and two `signal-plan` runs over the same `ambiguous` signals, one with a `warm` and one with a `cold` cache.

## V-25 Verify switch cost — kind: verify — verifies S-25

QA (a different family from the author) reruns every S-25 check on the frozen tip. Fail-without mutants:
- (a) treat an unknown price as 0 (the null-cost test fails);
- (b) let switch cost reorder across preference groups, so a cheap closed-weight model beats an open-weight one (the preference test fails);
- (c) let `held_for_warm_cache` fire on a `cold` cache (the cold-stays-ambiguous test fails);
- (d) let switch cost cancel a force (the force-pays-the-switch test fails);
- (e) use the cached price for a `same_model_other_level` candidate (the `input_micro_usd_per_mtok` assertion in `warm_cache_discount_is_for_the_exact_identity_only` fails);
- (f) treat a `null` cached price on the warm identity as unknown (the `priced_without_cache_discount` test fails);
- (g) divide by a prefill speed of `0` (the zero-speed test fails or panics);
- (h) take the cheapest candidate of the tier above instead of the first in single-candidate order (the step-up-order test fails).

---

## S-26 Decision-model judge behind the `/v1/systemone` shape — kind: implement — epic E2

Requirements (provisional): R-63. Depends on: V-25 accepted and S-25 merged.
Write prefixes: `crates/core/src/judge.rs` (new), `crates/core/src/signals.rs`, `crates/core/src/lib.rs` (module registration and schema names only), `crates/core/src/policy.rs`, `registry/policy.default.json`, `crates/core/tests/`, `crates/cli/src/main.rs` (two subcommands), `crates/cli/tests/`.

Shape: the request is `{ model, state, questions: { <id>: { type, instructions, criteria } } }`. The response is `{ model, answers: { <id>: { type, … } }, usage: { input_tokens, output_tokens } }`. These are the request and response fields of the `/v1/systemone` interface named in the owner's routing review as the one interface for any decision-model judge. The types mirror those fields and nothing more. No endpoint, host or key appears in this repository.

Types (closed enums):
- `QuestionType`: `noul`, `choice`, `score`.
- `Answer` (tagged by `type`): `noul { noul: f64 in [0,1] }`; `choice { choice, probabilities, confidence }`; `score { score, legend, probabilities, confidence }`.
- `JudgeSummary`: a short task summary string supplied by the harness, at most `policy.judge.summary_max_chars` characters (default 1000, the constant `JUDGE_SUMMARY_MAX_CHARS_GUESS`, a guess). A longer summary gives the outcome `not_asked_summary_too_long`, and no request is built.
- `JudgeOutcome`: `not_needed`, `not_asked_no_judge_configured`, `not_asked_qos_excluded`, `not_asked_rights_forbid_remote`, `not_asked_summary_too_long`, `answered`, `timed_out`, `transport_failed`, `invalid_response { stage: InvalidStage }`.
- `InvalidStage`: `model_version_mismatch`, `unknown_answer_id`, `missing_answer`, `type_mismatch`, `out_of_bounds`, `choice_not_an_option`, `legend_mismatch`.
- `JudgeRule` (tagged): `noul_at_least { question, threshold, verdict }` and `choice_is { question, option, verdict }`, where `verdict` is `force_stronger` or `hold`.

Rules:
- The judge is asked only when the S-25 output is still `ambiguous`. In every other case the outcome is `not_needed` and no request is built.
- The judge is a `system_one` model in the registry, named by `policy.judge.model_id`, with `policy.judge.pinned_model_version` set to the versioned `model` string the provider returns. Model names stay configuration.
- The judge's deployment must pass the QoS gate for the task like any candidate. The two refusals are checked separately. When the task's rights forbid `send_remote` and the judge is remote, the outcome is `not_asked_rights_forbid_remote`. When the gate excludes the judge for any other reason (QoS below the task's requirement, or unmeasured QoS that the policy does not allow), the outcome is `not_asked_qos_excluded`. In both cases no request is built.
- `judge_request(&SignalPlan, &JudgeSummary, &Policy) -> SystemOneRequest` is pure. Its `state` holds the harness's summary string and these typed values: the task's family and shape, signal kinds and counts, the base and target tiers, and the switch-cost basis. The routing review says the judge answers its questions about a short summary of the task. The harness writes that summary; the engine never reads the task body, transcript or files to build it. The summary is task content, so it goes only to a judge the rights and QoS checks above allow.
- The questions and the answer-to-verdict table are fixed data in the `judge` block of the next policy version. Rules are evaluated in order, and when no rule matches the result is `hold`. A `force_stronger` from the table (resolution `judge_force`) steps exactly as a signal force does in S-24, through `one_tier_up`, with the same `step` values. The default `noul_at_least` threshold is the constant `JUDGE_NOUL_FORCE_GUESS = 0.7`, a guess. The review records that one local decision model's probabilities were found uncalibrated, so no threshold here is treated as a measurement.
- The harness makes the call, never the engine and never the CLI: it POSTs the request, enforces its own deadline (default `policy.judge.deadline_ms = 3000`, the review's figure) and makes zero automatic retries. It then hands the engine a `JudgeExchange`: the response or a failure kind, `deadline_ms` and `elapsed_ms`.
- `apply_judge(&SignalPlan, &JudgeExchange, &Policy) -> SignalPlan` validates the response: answer ids, types, bounds, choice membership, legend consistency, and the returned `model` against the pin. It maps the answers through the table. An exchange whose `elapsed_ms` exceeds `deadline_ms` is treated as `timed_out` even if a response is present.
- Any outcome other than `answered` and `not_needed` resolves to `hold` for this dispatch only (resolution `judge_fallback_held`). The plan also carries `recordable_as_affinity: false`. That flag is advice to the harness: do not send this identity as `current` on the next turn because of this choice alone. No slice here enforces it. The engine sees no history between dispatches, and reading earlier dispatch records back is left out of S-27.
- `apply_judge` reads a `signal_plan/2` (the S-25 output) and writes `signal_plan/3`. Any other version is refused, naming the version offered and `/2`.

Record versions introduced: `tier-drop.systemone_request/1` and `tier-drop.systemone_response/1` (the mirrored shapes, stamped when stored); `tier-drop.judge_exchange/1` (input); the schema name `judge_exchange`; `tier-drop.signal_plan/3`, which adds the `judge` block (outcome, rule matched, returned model, `response_sha256`, `summary_sha256`) and the resolutions `judge_force`, `judge_hold` and `judge_fallback_held`; the policy's `judge` block under the next policy version.

Steps: 1. Tests first: no request is built unless the plan is still `ambiguous`; a remote judge with `send_remote: false` gives `not_asked_rights_forbid_remote`; `judge_qos_excluded_builds_no_request`: a judge whose deployment fails the QoS requirement while the rights allow `send_remote` gives `not_asked_qos_excluded`, no request and `judge_fallback_held`; the request `state` keys are exactly the summary plus the typed fields listed above (asserted by key list), with no other task field; a summary one character over the limit gives `not_asked_summary_too_long` and no request; `apply_judge` refuses a `/1` and a `/3` plan, naming the version offered and `/2`; each `InvalidStage` has a test with a crafted response; a returned model differing from the pin is refused; `elapsed_ms > deadline_ms` gives `timed_out`; every failure resolves `judge_fallback_held` with `recordable_as_affinity: false`; rule order decides between two matching rules; no matching rule gives `hold`. 2. Implement `judge.rs`. 3. CLI `tier-drop judge request --plan p.json --summary s.txt [--policy …]`, which prints the request, and `tier-drop judge apply --plan p.json --exchange x.json`, which prints the plan. Neither opens a socket. An integration test on the built binary.

Checks: as S-24, plus `grep -rnE "reqwest|hyper|ureq|TcpStream|std::net" crates/cli/src crates/core/src` empty (the CLI gains no network client); `git diff <base> -- crates/core/src/plan.rs crates/core/src/decision.rs crates/core/src/adjacent.rs` empty.
Leaves out: the network call and its key (harness side; a harness adapter slice brings it in); choosing a judge provider; calibration of judge probabilities (mister-clean evidence); asking the judge for anything but this one ambiguous case; caching judge answers; a judge running on a non-Mac accelerator.
Rollback: revert the branch. Evidence: the outputs, one request printed for an ambiguous plan, and the plan after a crafted `timed_out` exchange.

## V-26 Verify the decision-model judge — kind: verify — verifies S-26

QA (a different family from the author) reruns every S-26 check on the frozen tip and reads `judge_request` to confirm that the summary string is the only free text that reaches `state`. Fail-without mutants:
- (a) build a request when the plan is `hold` (the only-when-ambiguous test fails);
- (b) skip the rights check for the judge and keep the QoS check (the rights test fails);
- (b2) skip the QoS check for the judge and keep the rights check (`judge_qos_excluded_builds_no_request` fails);
- (b3) drop the summary length check (the summary-limit test fails);
- (c) accept a response whose `model` differs from the pin (the pin test fails);
- (d) ignore `elapsed_ms` (the deadline test fails);
- (e) resolve a `transport_failed` exchange to `force_stronger` (the fallback test fails);
- (f) set `recordable_as_affinity: true` on a fallback (the same test fails).

---

## S-27 Dispatch decision record — kind: implement — epics E1 E2

Requirements (provisional): R-64; amends R-16 (seven ledger files) and R-21 (the new schema names). Depends on: V-26 accepted and S-26 merged.
Write prefixes: `crates/core/src/dispatch.rs` (new), `crates/core/src/lib.rs` (module registration and schema names only), `crates/core/tests/`, `crates/cli/src/ledger.rs`, `crates/cli/src/main.rs`, `crates/cli/tests/`, `skill/SKILL.md` (one section), `skill/references/routing-record.md` (one section).

Name: the record is `tier-drop.dispatch_decision/1`, kept in `dispatch-decisions.jsonl`. The existing `tier-drop.routing_decision/1` (`crates/core/src/decision.rs:87-124`) records what won after attempts; its meaning and version do not change. The new record says why one dispatch went where it did, before the attempt.

Types (closed enums):
- `ExclusionReason`: `shape_mismatch`, `no_provisioned_candidates`, `no_qos_qualified_candidates`, `disqualified` (the four `SkipReason` values, reused); `below_target`, for open tiers under the target that are not in `passed_over`; `not_reached`, for tiers above the target; `already_tried` and `qos_excluded` (with the gate's reason), which name single models of the target tier.
- `Resolution` and `ForceStep`: the S-24 enums, unchanged (`forced_by_signal`, `held_by_signals`, `ambiguous_held`, `held_for_warm_cache`, `judge_force`, `judge_hold`, `judge_fallback_held`; `none`, `stepped`, `already_top`, `no_lawful_step`).

Record:

```
DispatchDecision {
  schema_version: "tier-drop.dispatch_decision/1",
  decision_id,                  // "dd-" + first 16 hex of inputs_sha256
  task_id, family,
  current: Identity | null,
  verdict, resolution, step,
  base_tier, target_tier, passed_over: [ { tier, reason } ],
  ranked: [ { position, identity: Identity, tier,
              open_weight, local, list_cost_micro_usd: u64 | null,
              reread_micro_usd: u64 | null, reread_wall_ms: u64 | null,
              cost_basis, affinity } ],
  excluded: [ { tier, model_id | null, reasoning_level | null, reason: ExclusionReason, detail } ],
  signals: [ { signal: Signal, effect: SignalEffect } ],
  judge: { outcome, rule | null, returned_model | null, response_sha256 | null },
  inputs: {
    task_sha256, registry_sha256, policy_sha256,
    disqualification_ids: [..], attempt_ids: [..],   // sorted
    turn_signals: TurnSignals, switch: SwitchInput,  // in full: small, typed, no content
    judge_exchange_sha256 | null, summary_sha256 | null
  },
  inputs_sha256,                // sha256 of the canonical JSON of `inputs`
  decided_at,                   // supplied by the caller, which owns the clock
  record_sha256
}
```

Rules:
- `dispatch_decision(&SignalPlan, inputs…, decided_at: &str) -> DispatchDecision` is pure. It reads a `signal_plan/3` (the S-26 output) and refuses any other version, naming the version offered and `/3`. The CLI fills `decided_at` from its clock and appends the record with `O_APPEND`, as for the other six files. `ledger verify` covers the seventh file. A record is never rewritten. A second decision for the same dispatch with different inputs is a new record; appending a record whose `decision_id` is already in the file is refused with exit 1.
- Every tier of the task's considered tiers has exactly one place, chosen in this order: `target_tier` (its candidates in `ranked`); else `passed_over`, for tiers skipped inside the forced step (between base and target, reading A only); else a tier-level `excluded` entry (`model_id: null`) with its structural reason or `disqualified`; else a tier-level `excluded` entry with `below_target`, for open tiers under the target, including the base tier after a step; else a tier-level `excluded` entry with `not_reached`. `passed_over` and the tier-level entries of `excluded` are disjoint, so a passed-over tier is never also `below_target`. Model-level `excluded` entries (`already_tried`, `qos_excluded`) name models of the target tier only. No tier is silent.
- The record holds signals, switch inputs, identities and digests only. It holds no task text, transcript, judge `state` or summary; the summary is kept as `summary_sha256`.
- `inputs_sha256` can be recomputed from the record plus the task, registry and policy files whose digests it names. `tier-drop ledger verify --inputs DIR` recomputes it when those files are supplied and reports the record's line on a mismatch.
- A reader refuses `dispatch_decision/2` or later and names the version it supports.

Record versions introduced: `tier-drop.dispatch_decision/1`; ledger file `dispatch-decisions.jsonl`; schema name `dispatch_decision` in `tier-drop schemas` (S-24 adds `turn_signals` and `signal_plan`, S-25 `switch_input`, S-26 `judge_exchange`).

Steps: 1. Tests first: every considered tier has exactly one place; under reading A, a decision-shaped task forced from `system_one` has `specialised` in `passed_over` and not in `excluded`, and `system_one` as `below_target`; under reading B the same task has `step: no_lawful_step`, an empty `passed_over`, and `specialised` excluded with its structural reason; changing one signal count changes `inputs_sha256`, and changing registry bytes changes `registry_sha256`; `switch_input_change_changes_inputs_digest`: changing only `switch.transcript_tokens`, with every other input equal, changes `inputs_sha256`; the same inputs give the same `decision_id`; `ledger verify` detects a one-byte change in `dispatch-decisions.jsonl`, naming the line; a `/2` record is refused naming `/1`; `money_fields_are_written_as_integers`: a record written by `tier-drop dispatch record` is read back from the file, its `reread_micro_usd` and `list_cost_micro_usd` are asserted to be JSON integers, and a line carrying `"reread_micro_usd": 1.5` is refused at parse; the record contains no key from the task other than `task_id` and `family`, and no summary text. 2. Implement `dispatch.rs`; CLI `tier-drop dispatch record`, which appends and prints, and the ledger kind. 3. The skill section "Before each dispatch: signals, switch cost, judge", and the record's fields in `routing-record.md`.

Checks: as S-24, plus `tier-drop schemas | jq "keys | length"` equal to the count before the slice plus one; the README walkthrough still passes; `git diff <base> -- crates/core/src/decision.rs` empty.
Leaves out: changing `routing_decision/1`; linking a dispatch decision to the attempt it led to (the attempt record does not change; an `attempt.dispatch_decision_id` field needs a new attempt version and is a later slice); exporting dispatch records to mister-clean's result row; Worker tools; replay of past records; reading earlier dispatch records back into a later dispatch (needed before `recordable_as_affinity` can be enforced).
Rollback: revert the branch. A ledger written by this slice keeps the extra file; older binaries do not open it, because their ledger kinds are a fixed list (`crates/cli/src/ledger.rs:20-34`).
Evidence: the outputs, and one appended record for the S-24 evidence task.

## V-27 Verify the dispatch decision record — kind: verify — verifies S-27

QA (a different family from the author) reruns every S-27 check on the frozen tip, recomputes `inputs_sha256` and `record_sha256` for one record by hand from the canonical JSON, and confirms the walkthrough. Fail-without mutants:
- (a) drop `not_reached` tiers from the record (the every-tier-once test fails);
- (b) leave `switch` out of `inputs` (`switch_input_change_changes_inputs_digest` fails);
- (c) let `ledger verify` skip `dispatch-decisions.jsonl` (the tamper test fails);
- (d) accept a `/2` record (the version test fails);
- (e) serialise `reread_micro_usd` as a float (`money_fields_are_written_as_integers` fails);
- (f) also list passed-over tiers as `below_target` (the reading-A placement test fails).

---

## S-28 (optional) Embed NVIDIA Switchyard's Rust core `libsy` v0.4.0 as a library — kind: implement — epic E2

Status: an option, not a contract. It is not dispatchable until every item under "Before dispatch" is recorded with evidence in an amendment and the owner approves it.

What it would be: `libsy` at exactly `=0.4.0`, a dependency of the CLI or of a harness adapter, never of `crates/core`. Its stage router would score turn and tool signals as a second producer of S-24's `SignalVerdict`. When the two producers differ, S-24's table wins: it alone forces or holds, and the `libsy` verdict is recorded beside it for the replay in item 5. Only the owner can change that order. It would run through one adapter module that maps its output into the S-24 types, so a later `libsy` version touches one file. The host program makes every model call. Out of scope: its prefill router (the review reports it embeds Python through pyo3 and ships no checkpoint), its server (a demo) and its benchmark harness (Python and Docker).

Before dispatch, verify and record:
1. **Licence.** The `LICENSE` file at the v0.4.0 tag and the crate's `license` metadata both say Apache-2.0 (the review's claim, not yet checked here), and the licence is compatible with this repository's Apache-2.0.
2. **Pinned version.** The exact source: a crates.io release `0.4.0` with its `Cargo.lock` checksum, or a git tag with its commit id. Record the tag's commit and the sha256 of the packaged crate. The review notes that 0.4.0 broke the API of 0.3, so the pin is exact (`=0.4.0`), never a range.
3. **Purity of the call surface.** The functions used take values and return values. They open no socket or file, read no clock, spawn no thread or process, use no global mutable state, and need no async runtime. Confirm by reading the source of every function called and its transitive calls. `cargo tree -p libsy -e features`, with the features used, lists no `pyo3`, and no `build.rs` in the tree downloads anything or builds Python.
4. **Placement.** `cargo tree -p tier-drop-core` does not list `libsy`; the core's wasm build and purity grep are unchanged; `libsy` appears only in `crates/cli/Cargo.toml` or in a harness adapter's manifest.
5. **Benefit claim.** The review reports that the published result for a local decision model is an offline replay scored with a rubric written from training tasks. No claim that `libsy` routes better is made until a replay over this repository's own attempt records compares it with S-24's table.

Requirements: none until approved. Depends on: V-24 accepted, and the five items above recorded. Write prefixes (if approved): `crates/cli/Cargo.toml`, `crates/cli/src/stage_router.rs` (new), `crates/cli/tests/`, `Cargo.lock`.
Steps (if approved): 1. Tests first: `libsy_requirement_is_exactly_0_4_0` reads `crates/cli/Cargo.toml` with `include_str!` and fails unless the `libsy` requirement is exactly `=0.4.0`; `core_does_not_depend_on_libsy` reads `crates/core/Cargo.toml` the same way and fails if it names `libsy`; when the two verdicts differ, the S-24 verdict is the one returned and the `libsy` verdict is recorded beside it. 2. Add the dependency and the adapter module. 3. Run the core's wasm build and the `cargo tree` checks of items 3 and 4.
Leaves out: running `libsy` as a service; its prefill router, server and benchmarks; any Python; replacing S-24's table without the replay.

## V-28 Verify the libsy embedding (only if S-28 is approved) — kind: verify — verifies S-28

QA reruns the five "Before dispatch" checks against the frozen tip and applies these mutants: (a) move the dependency into `crates/core/Cargo.toml` (`core_does_not_depend_on_libsy` fails); (b) loosen the pin to `0.4` (`libsy_requirement_is_exactly_0_4_0` fails); (c) enable a feature that pulls `pyo3` (the `cargo tree` check fails); (d) return the `libsy` verdict when the two differ (the S-24-wins test fails).

---

## Open questions for the owner

1. Whether a skipped tier counts as one escalation step. This is the question in the order of 2026-12-15, still the owner's. The forced step in S-24 and the step-up candidate in S-25 follow `adjacent`'s `one_tier_up` under whichever reading is chosen. Each slice keeps a test for each reading until the owner answers.
2. "Repeated failure or compaction forces the stronger tier": this plan reads "stronger" as one escalation step up, matching the 2026-10-31 decision "never several tiers at once". Should it instead go straight to frontier?
3. A forced step skips the rule that a tier is left only after a recorded disqualification. This plan limits it to one dispatch and writes no disqualification. Is that the intended scope?
4. Should lean-stronger signals alone (write intent, deep turns, a single critical error) count as ambiguous and go to the judge, as proposed, or should they hold?
5. Is the `CriticalErrorClass` set (`tool_error`, `malformed_output`, `model_refusal`, `harness_abort`) the right closed list?
6. With a remote judge, tasks whose rights forbid `send_remote` never consult it and hold. Is that acceptable, or should a local judge be provisioned first?
7. S-26 sends the judge a short task summary written by the harness, as the routing review describes. Should the judge instead receive no task content at all, only the typed signal fields?
8. Should the new record be named `dispatch_decision/1`, beside the unchanged `routing_decision/1`, as proposed, or should it become `routing_decision/2`?
9. The shared identity rule asks for reasoning effort as a closed list, but registry levels are free strings per model today. Should a later registry version close the list?
10. Should S-28 be planned at all?
11. Are the five numbers acceptable as named guesses until mister-clean evidence can replace them? They are repeated failures 2, turn depth 30, switch hold 20000 micro-USD or 15000 ms, judge 0.7, and summary length 1000 characters.
