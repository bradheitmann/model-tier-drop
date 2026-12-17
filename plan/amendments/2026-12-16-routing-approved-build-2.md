Departures from dated owner text: none beyond the eight that plan revision routing-agent-2026-12-16 states on its line 1, which the owner approved by name; one reading is stated here for review: the order's word "activity" is the existing record field `family` (both this repository and the minimill reader name it `family`, and its doc string reads "the task family (activity)"), so no field is renamed.

# Amendment 2026-12-16: routing-agent-2026-12-16 approved; Build 2 slices S-31 to S-35

Status: interim, not protected. Every landing under this amendment is labelled "interim, not protected" until round-authority completes OP-ACTIVATE, and is re-judged after it.

## Authority

- The owner approved plan revision routing-agent-2026-12-16 (`plan/amendments/2026-12-16-routing-agent-proposed.md`, main 3299055, text 689df6c) by name: Owner Packet 1, item P3, ratified 2026-12-16 14:53 MT, relayed by PO-NEON. S-24 to S-30 are unlocked.
- The same packet's P2 amends the master order's workload rule (Owner Facts 7 and 8): subscriptions are first-class (Anthropic, Google, OpenAI, Factory Droid, Z.ai, Muse, Grok); free models are permitted for `eval_public` only and never for `feature_dev` or `production`; Jev (typesafe.ai) is permitted for non-secret, non-sealed decisions; strict zero-data-retention refusal is deferred; secrets, PII and the sealed holden-mcp store are `local_only`.
- The owner's answers recorded for the proposal's open questions: S-25 Stage 0 counts a trained decision head only, with a coverage floor (S-35 below); S-28 frontier-elite stays gated on a confirmed frontier deadlock bound to a failed attempt on the same task AND explicit owner approval, and is not dispatched by this amendment; S-11 and the hosted MCP stay parked.
- The other open questions of the proposal (1 to 3 and 5 to 10) stay open; each slice that depends on one takes the proposal's stated default and names it in its DONE list.

## Corrections to the approved text (QA notes of 2026-12-16, attempt 2, and S-23)

- M1: line 1's clause "only on that route may `system_1_exclusion` be null" reads "only on that route may `system_1_exclusion` be null with `specialized-slm`"; a `system-1` route carries both proofs null.
- M2: the Stage 2 boundary tests state their expected tiers, for an otherwise flash packet: `n` 2 gives `flash` and `n` 3 gives `core`; `n` 6 does not give `frontier` and `n` 7 gives `frontier`; `m` 1 gives `flash`, `m` 2 gives `core` and `m` 3 gives `frontier`.
- M3: S-28's readers accept `tier-drop.route_inputs/1` to `/3` and `tier-drop.route_record/1` to `/4`; S-29's readers accept `route_inputs/1` to `/4` and `route_record/1` to `/5`.
- L1: in S-24, the elite fixture entry is family-compatible and QoS-qualified for the composition task, because `helper` filters on family and QoS before the cost key.
- L2: the purity grep is line-oriented; the wasm build of `tier-drop-core` is the binding purity gate and the grep is the quick check.
- S-23: S-24's cost key is `Cost::key` in integer micro-USD per Mtok (S-23); the elite fixture entry is priced, because `by_cost` ranks an unpriced model after every priced one.

## Build 2 deliverables, mapped

| Deliverable (master order v2.2, Build 2 item 2) | Where |
|---|---|
| Reconcile S10/S14/S11/S20 with main | Records only, below. |
| Deterministic/S1 evaluation, then a specialised-SLM trial or evidenced exclusion, before Flash | S-24 (deterministic tools are `system_one` entries) and S-25 (both pre-LLM proofs non-null before any LLM tier). S-25 adds the test `flash_is_never_assigned_without_both_pre_llm_proofs`. |
| An actual `/2` record with `activity` distinct from `slice` and `held_out` survives producer, launcher and close unchanged | S-31 (producer side and the published fixture). The launcher and close side is minimill's reader (Build 1); the customer test is mister-clean's. |
| Trusted UTC at every routing entry point; expiry from `last_verified` + `freshness_days`; reject stale (once a fresh export publishes), altered or misbound evidence | S-32. |
| Workload policy (Owner Facts 7 and 8) | S-33. |
| Stage 0 proof before LLM escalation | S-25, then S-35 for decision-evidence/1. |
| Tokedex joint evaluation with model-atlas | Done 2026-12-16: joint verdict co-signed by both PMs (borrow ideas only, no fork); S-30 records it. |

## Reconciliation of S10, S14, S11 and S20 with main (records only)

- s10 (5840a73), s14 (ce2cc3b) and s20 (e36b77d) are ancestors of main.
- s11 (415efb3) has one commit main lacks: the merge of s14 into the older main, whose content main already holds. S-11 deploys from main when it is unparked; nothing on s11 needs carrying.

## Shared rules for S-31 to S-35

The proposal's engine purity and shared rules apply. Money is integer micro-USD. Every time the engine needs is a value the caller passes in: `crates/core` reads no clock. Every new record carries `schema_version` and, in a ledger, `record_sha256`. Closed sets are enums with no `_` arm. No comment line is added in first-party code.

## S-31 A produced disqualification/2 record, published — kind: implement — epic E1

Depends on: S-22 merged. Write prefixes: `crates/cli/tests/`, `crates/cli/tests/fixtures/`.
- An integration test drives the shipped `tier-drop` binary in a temporary ledger: one task of family `code.fix`, an eval split holding out five items for that family, five failing held-out attempts at `cheap_generalist` (recorded times fixed in the attempt records), recorded with `tier-drop record`. The disqualification the binary appends is the produced record.
- The produced record is published byte for byte as `crates/cli/tests/fixtures/disqualification-v2-produced.json` (one canonical JSON line) and the test fails if the binary's output differs from it.
- The test proves, on the published bytes: `schema_version` is `tier-drop.disqualification/2`; `family` is `code.fix`, which is not a slice id (it does not match `^s[0-9]+$` and differs from the slice id the test names as its launcher slice, `s31`); `held_out` is present and its counts equal the five attempts; `record_sha256` recomputes over the canonical JSON without that field; `disqualification_id` recomputes as `dq-` plus the first 16 hex characters of sha256 over `family|tier|` and the sorted, deduplicated evidence ids joined by `|` (the algorithm the minimill reader uses); parsing the line and serializing it again gives the same bytes.
- Leaves out: minimill's reader (Build 1 upgrades it to accept `/2`); the customer test, which mister-clean runs on minimill's main against this fixture's sha256.

## S-32 Trusted UTC and evidence freshness — kind: implement — epics E1 E2

Depends on: S-25 merged. Write prefixes: `crates/core/src/`, `crates/core/tests/`, `crates/cli/src/`, `crates/cli/tests/`, `crates/worker/src/`.
- Every routing entry point of the core (`plan_next`, `adjacent`, `decide`, the S-25 route) takes `now: UtcInstant`, a type that parses only RFC 3339 UTC with a `Z` suffix and is built only by the caller. The CLI builds it from its clock at each command; the Worker from the request time of its runtime; tests pass fixed values. No entry point defaults it.
- Freshness (rule agreed with mister-clean and model-atlas, drift canary r2, 2026-12-16): expiry is read from the model-atlas ROUTE record (`model-atlas.route/1`), not the card. A registry/3 model may name its route as `atlas_route` (`model-atlas:<route id>@<export_version>`, the route id read from the export, never derived by hand). A route is stale when the UTC date of `now` minus its `last_verified` is strictly greater than its `freshness_days`, in whole days. model-atlas applies its own defaults at load, so every exported route carries `freshness_days`; a route without one is refused as malformed, and this repository keeps no default and reads none from mister-clean. No `valid_until` field is added anywhere. A model with no `atlas_route` is listed as `freshness_unknown`. The decision and route records list stale and unknown routes by model id and route id. Before routing, the CLI may read mister-clean's `canary status` as evidence (quarantined routes listed, never silently dropped).
- Policy `freshness.reject_stale` (in the next policy version) defaults to `false`: stale facts are listed and routing continues. It becomes `true` only in a later slice, after model-atlas publishes a fresh export and the re-pin lands; until then the stale list goes in the Owner Decision Packet.
- Altered evidence is refused: a disqualification, attempt or route record whose `record_sha256` does not recompute is refused with the record id and both digests. Misbound evidence is refused: a disqualification whose `registry_as_of` or `family` does not match the registry and task it is used with, or an export fact whose card does not match the model's `atlas_ref`, is refused with both values.
- Tests: `entry_points_require_now` (a compile-time signature test per entry point), `stale_fact_is_listed_not_refused_by_default`, `stale_fact_is_refused_when_reject_stale`, `boundary_day_is_fresh` (on the UTC date `last_verified` + `freshness_days`, at 23:59:59Z, the route is fresh; at 00:00:00Z the next day it is stale), `route_without_freshness_days_is_refused`, `card_freshness_is_not_read`, `altered_record_is_refused`, `misbound_disqualification_is_refused`, `atlas_card_mismatch_is_refused`, `non_utc_offset_is_refused`.

## S-33 Workload policy — kind: implement — epic E2

Depends on: S-32 merged, and model-atlas publishing `data_class` routing metadata in an export this repository re-pins to (held until local-1 and local-2 ship together). Write prefixes: `crates/core/src/`, `crates/core/tests/`, `crates/cli/src/`, `crates/cli/tests/`.
- `Workload` (closed, on the task): `eval_public`, `feature_dev`, `production`, `sealed`. `secret` and `pii` are flags that force `local_only`.
- The endpoint's class comes from the export's `data_class` metadata through the model's `atlas_ref`, never a second copy in the registry: `subscription`, `free`, `jev`, `local`, or unknown.
- Rules, one exhaustive table: `local` serves every workload; `subscription` serves every workload except `sealed` and flagged tasks; `jev` serves non-sealed, unflagged tasks; `free` serves `eval_public` only; unknown serves nothing. A refused model is listed with the rule that refused it.
- Strict zero-data-retention refusal is deferred by the owner and is not built.

## S-34 Docs and cost rows — kind: implement — epic E5

Depends on: nothing in this list. Write prefixes: `skill/SKILL.md`, `README.md`, `adapters/dsh/`, `charter/COST.jsonl`.
- V-22 D1 and V-23 D2: SKILL.md and the README state the held-out pass-rate rule with `split`, the policy's `threshold_basis` and `confidence`, the money fields `cost_micro_usd` and `cost_basis`, and unpriced-after-priced; the dsh test fixture uses `cost_micro_usd`.
- Cost rows for s10, s14, s20, s21, s22 and s23 with `charter cost add`, from the recorded seat sessions; a value the sessions do not show is recorded as unknown, never 0.

## S-35 Stage 0 reads decision-evidence/1 — kind: implement — epic E1

Depends on: S-25 merged, and `mister-clean.decision-evidence/1` landed in mister-clean; this repository pins the exact mister-clean commit of its declaration and validator. Landed 2026-12-16 at mister-clean c79bc68 (PR #113); the validator is `bun src/cli.ts validate decision-evidence <file> --json` with `MISTER_CLEAN_SOURCE_DEVELOPMENT=1`, run by the harness, never by the engine. Write prefixes: `crates/core/src/`, `crates/core/tests/`, `crates/cli/src/`, `crates/cli/tests/`, `crates/cli/tests/fixtures/`.
- Stage 0 reads `record: "aggregate"` lines only, with `ground_truth.split == sealed_holdout`, `probabilities.scoring == trained_head`, and provenance never `simulated`.
- A `system_one` model is qualified for a decision family only when its aggregate's `wilson_95` lower bound is at or above `S1_MIN_ACCURACY_LOWER_GUESS` and its `coverage` is at or above `S1_MIN_COVERAGE_GUESS` (both policy fields, named guesses until measured). `option_scoring` aggregates are reported beside the route and never qualify. `brier`, `log_loss` and `ece` are cited, never thresholded.
- Tests: `option_scoring_never_qualifies`, `low_coverage_never_qualifies` (high `wilson_95`, coverage below the floor), `training_split_never_counts`, `simulated_never_counts`, `newer_decision_evidence_version_is_refused`.

## V-32 to V-35 Verify slices S-32 to S-35 — kind: verify

For each of S-32, S-33, S-34 and S-35, its verify slice (V-32, V-33, V-34, V-35) is run by QA from a different family, model and reasoning level from the author. It reruns every check of the slice on the frozen tip and applies every fail-without mutant of the slice's DONE list, which is written before dispatch. Each mutant turns its named test red. V-32 also recomputes one stale route by hand, from its `last_verified`, its `freshness_days` and the injected `now`. V-35 also recomputes one aggregate's qualification by hand from its `wilson_95` and `coverage`.

## Resolved inconsistency: Stage 1 moving up to core (PM, 2026-12-17)

S-26 says an assigned tier with no fitting model moves up `flash`, `core`, `frontier`; S-25's stage table allows only `flash`, `frontier` and `frontier-elite` at `pre_dispatch_extreme`. The more specific rule wins: `validate_route` also allows `core` at `pre_dispatch_extreme`, and only when the route carries a trigger `assigned_tier_empty_moved_up` (a Stage 1 move from an empty `flash`); `core` without that trigger at `pre_dispatch_extreme` is still `stage_tier_mismatch`. This is a reading of two approved sections against each other, not a departure from the owner's Dec 9 prompt, whose Stage 1 names no table.

## Order of dispatch

S-24 and S-31 in parallel (disjoint write prefixes); then S-36 (the model-atlas re-pin to 2026.12.16-2, requested after local-1 and local-2 landed together), S-25, S-35 (decision-evidence/1 landed at mister-clean c79bc68), S-32, S-26 in order; S-34 after S-25; S-33 when model-atlas's `data_class` export is pinned (placed last in the PlanGraph until then); S-27 when the outrider packet schema is agreed; S-28 only on the owner's explicit approval after a confirmed frontier deadlock; S-29 after the owner answers the proposal's open question 10 and its five pre-dispatch checks pass. At most two DEV seats at once; QA one at a time.

## Backlog (recorded; not a build, and not inside the three-build cap)

- Quota-aware routing across subscription accounts: accept a live per-account rolling session and weekly quota-headroom feed from usage-ledger, and route across subscription accounts by headroom while keeping DEV, ABLATOR and QA makers pairwise distinct. Needs: usage-ledger's feed format, an owner decision on which accounts take which roles, and a freshness rule for the feed (S-32's clock).
