# Slice contracts (REVENG P10)

Every implementation slice `S-nn` has exactly one paired verification slice `V-nn`, run by a separate QA context that never implemented the slice. Checks are commands with expected exit codes; "evidence required" is what the worker must paste into its completion report. Write prefixes are exclusive: two concurrent slices never write the same prefix. Paths are relative to the repository root.

Common rules for every slice: Rust by default, strict TypeScript only in `adapters/dsh`; no Python, no `.js/.mjs/.cjs` authored files; no secret, phone number, account identifier or internal hostname in any file; `gitleaks protect --staged --redact` before each commit; never write the owner's forbidden organisation name (grep pattern `O[K]OA`) or the forbidden phrase (grep pattern `needs[ ]you`); plain, specific prose; work only in the slice's worktree and branch; never touch `main`.

---

## S-01 Scaffold and plan — kind: implement — epic E5

Requirements: R-50 (workflow file), R-51 (ignore rules), R-53 (licence), R-54 (plan prose), R-55.
Depends on: none. Write prefixes: `LICENSE`, `.gitignore`, `rust-toolchain.toml`, `Cargo.toml`, `crates/*/Cargo.toml`, `crates/*/src/{lib,main}.rs` (stubs), `plan/*.md`, `.github/`, `AGENTS.md`, `README.md` (skeleton), `registry/README.md`.

Steps: 1 licence, ignore rules, toolchain pin; 2 workspace with three crate stubs that build (`core` lib, `cli` bin, `worker` detached workspace); 3 plan documents (commission, requirements, technology decisions, contracts, implementation plan, slice coverage); 4 CI workflow; 5 AGENTS.md with the repository rules.

Checks: `cargo build --workspace` exit 0; `cargo build --manifest-path crates/worker/Cargo.toml --target wasm32-unknown-unknown` exit 0 (stub); `gitleaks protect --staged --redact` exit 0.
Rollback: delete the branch. Evidence: command outputs.

## V-01 Verify scaffold and plan — kind: verify — verifies S-01

Checks: the six plan files exist and each requirement in `plan/requirements.md` has at least one `T-` test; every commission sentence in "What must exist from the beginning" maps to a requirement; `cargo build --workspace` exit 0; `gitleaks detect --redact --source .` exit 0; `grep -rnE "O[K]OA" .` empty; `.github/workflows/ci.yml` parses as YAML and names fmt, clippy, test, wasm build, adapter check and gitleaks.

---

## S-02 Core engine library — kind: implement — epic E2

Requirements: R-10 R-11 R-12 R-13 R-14 R-15 R-17 R-18 R-19 R-22.
Depends on: S-01. Write prefixes: `crates/core/`, `registry/registry.example.json`, `registry/policy.default.json`, `Cargo.lock`.

Steps:
1. Implement the types of `plan/technology-decisions.md` "Data contracts" in `crates/core/src/` as modules: `tier`, `registry`, `task`, `candidate`, `attempt`, `disqualification`, `decision`, `plan`, `eval`, `policy`, `canonical` (canonical JSON + `record_sha256`), `rights`. `#[serde(deny_unknown_fields)]`, `schemars::JsonSchema` derives on every record type.
2. Implement functions with exactly these signatures (module paths free):
   - `validate_registry(&Registry) -> Vec<Issue>` (`Issue { code: String, message: String }`)
   - `validate_task(&Task, &Policy) -> Vec<Issue>` (floors cover `required_floors`; strict-review rule R-22)
   - `qos_gate(&Registry, &Task, &Policy) -> QosGateResult`
   - `ladder(&Task, &Registry, &Policy) -> Vec<Tier>`
   - `plan_next(&Task, &Registry, &[Disqualification], &[Attempt], &Policy) -> Plan`
   - `check_floors(&Task, &Attempt, &Policy) -> FloorResult`
   - `validate_attempt(&Task, &Attempt, &Registry) -> Vec<Issue>` (issues: `task_id_mismatch`, `family_mismatch`, `tier_mismatch` when the candidate's tier differs from `attempt.tier`, `unknown_model` for any model id in the candidate, `recorded_before_task_created` when `attempt.recorded_at < task.created_at`, so floors provably predate results)
   - `assess_disqualification(family: &str, tier: Tier, &[Attempt], &Task, &Registry, registry_as_of: &str, &Policy) -> Option<Disqualification>` (the registry is needed to enumerate the tier's candidates for the coverage rule)
   - `decide(&Task, &Registry, &[Disqualification], &[Attempt], &Policy) -> RoutingDecision`
   - `split_holdout(&[EvalItem], &Policy) -> EvalSplit`
   - `summarise_eval` taking `(family, tier, &Candidate, &[Attempt], &[Floor])` and returning `EvalRun`
   - `dataset_filter<'a>(&'a [Attempt], Purpose) -> Vec<&'a Attempt>` (`Purpose::{Process, Train, SendRemote, Export}`)
   - `canonical_json(&serde_json::Value) -> String`, `record_sha256(&serde_json::Value) -> String` (excludes the `record_sha256` key)
   - `schemas() -> BTreeMap<&'static str, schemars::Schema>` for the names listed under the CLI `schemas` command
   - `Policy::default()` equals `registry/policy.default.json`; `Registry::example()` parses `registry/registry.example.json` (both via `include_str!`).
3. Write `registry/registry.example.json`: the commission's indicative models as of 2026-10-19 across tiers 1–4 (Jev, Laya; a Docling model, a Qwen OCR model, a ScaleDown model; DeepSeek 4.1 Flash, Qwen 3.8 27B, GLM-5.3-flash; GLM-5.3, Qwen 3.8 Max, Mistral 4, Kimi K3, Opus 5.5, GPT-6.1-Sol), one tailored example bound to a family, two embedding helpers, deployments with ids only (`local-mbp`, `local-mini`, `zai`, `anthropic`, `openai`, `deepseek`, `mistral`, `moonshot`, `alibaba`), plausible placeholder costs and QoS marked as example values in the registry's optional top-level `notes`. No hostnames, no keys.
4. Unit tests per requirement, named so `cargo test -p tier-drop-core registry|qos|plan|floors|disqualify|decide|holdout|eval|dataset|review` each select at least one test. Property-style tests for `split_holdout` determinism and whole-family assignment.
5. `cargo fmt`, `cargo clippy -p tier-drop-core --all-targets -- -D warnings`, `cargo test -p tier-drop-core`.

Outputs: `crates/core/src/**/*.rs`, `crates/core/Cargo.toml` (deps: serde, serde_json, sha2, schemars, hex or manual hex), `registry/registry.example.json`, `registry/policy.default.json`.
Checks: `cargo test -p tier-drop-core` exit 0 with ≥ 25 tests; `cargo clippy -p tier-drop-core --all-targets -- -D warnings` exit 0; `cargo fmt --check` exit 0; `cargo build -p tier-drop-core --target wasm32-unknown-unknown` exit 0 (no I/O or time dependencies in the library; timestamps are inputs).
Risk controls: the library has no `std::fs`, `std::time`, `rand` or network use; all ids and timestamps are parameters.
Rollback: revert the branch. Evidence: the four command outputs, the test count, the `wc -l` of `crates/core/src`.

## V-02 Verify core engine — kind: verify — verifies S-02

QA runs the S-02 checks, then: reads every test named in T-10…T-19 and T-22 and confirms each assertion in `plan/requirements.md` is actually asserted (not merely a test with that name); writes one extra adversarial test in a scratch file (not committed) for each of: a tier-5 model placed first by `ladder`; a disqualification with a stale `registry_as_of` ignored by `plan_next`; a candidate below a floor never ranked above one that clears it; and confirms they pass. Confirms `grep -rn "std::fs\|std::time\|SystemTime\|rand" crates/core/src` is empty. Verdict: accept or reject with the failing check and defect list.

---

## S-03 CLI — kind: implement — epic E2

Requirements: R-16 R-20 R-21.
Depends on: S-02. Write prefixes: `crates/cli/`, `Cargo.lock`, `README.md` (the "Walkthrough" section only; keep the rest).

Steps:
1. `clap` derive CLI exactly as the "CLI surface" table in `plan/technology-decisions.md`.
2. Ledger module: append-only JSONL writes with `O_APPEND`, canonical JSON lines, `record_sha256` filled before write, `verify` recomputing hashes and reporting `file:line`, `show` filtering.
3. `attempt record` reads the attempt from stdin (any `outcome`), validates it with `validate_attempt` (exit 1 with the issues on failure), fills `schema_version` and `record_sha256`, appends, prints the `FloorResult`, then calls `assess_disqualification` over the family's attempts for that tier and appends a `Disqualification` when returned (print it too). It appends the task to `tasks.jsonl` when its `task_id` is not yet present (so does `decide`).
4. `decide` loads the ledger's disqualifications, drops those whose `expires_at` is non-null and earlier than the CLI's clock (`SystemTime::now()` formatted as RFC 3339 UTC; the engine has no clock), takes the task's attempts, calls `decide`, appends and prints. `plan` filters the same way.
4a. `disqualify --ledger DIR --registry r.json --family F --tier T --reason <shape_mismatch|no_provisioned_candidates|no_qos_qualified_candidates|rights_forbid_remote|floors_not_met|operator> --evidence id[,id…] --detail "…" [--expires-at RFC3339]` writes an operator-authored record with `registry_as_of` from the registry and `decided_at` from the clock.
5. Integration tests in `crates/cli/tests/` using `std::process::Command` on the built binary (`env!("CARGO_BIN_EXE_tier-drop")`) over a temporary directory: the README walkthrough end to end; ledger tamper detection (T-16); `schemas routing_decision` title (T-21); exit codes (T-20).
6. Write the README "Walkthrough" section: the exact commands a stranger runs (create registry from the example, write a task, plan, record two attempts, decide, verify ledger, export dataset).

Checks: `cargo test -p tier-drop-cli` exit 0; `cargo clippy -p tier-drop-cli --all-targets -- -D warnings` exit 0; `cargo fmt --check` exit 0; the walkthrough commands pasted from README run in a temporary directory and end with a decision whose `winner` is non-null.
Rollback: revert the branch. Evidence: outputs of the checks and the walkthrough transcript.

## V-03 Verify CLI — kind: verify — verifies S-03

QA runs the S-03 checks; executes the README walkthrough by copying it verbatim into a fresh temporary directory; tampers one byte in `attempts.jsonl` and confirms `ledger verify` exits 1 naming the line; confirms `dataset export --purpose train` omits an attempt whose rights have `train: false`; confirms `tier-drop schemas` lists all ten names.

---

## S-04 Skill — kind: implement — epic E1

Requirements: R-01 R-02 R-03 R-04 R-05 R-06.
Depends on: S-01 (uses the data contracts in `plan/technology-decisions.md`; does not need S-02 merged). Write prefixes: `skill/`.

Steps:
1. `skill/SKILL.md` with frontmatter `name: model-tier-drop`, `description` (one sentence, when to use), `whenToUse`, `metadata: { version: "0.1.0", harnesses: [claude-code, codex, dsh, pi, any] }`. Body sections, in this order: The rule (five tiers, embeddings are helpers, QoS gate, ranking order, strict review default); Before you route (write the task record with floors first, copy the registry, check rights); Procedure (numbered: load in-force disqualifications; `plan` → candidates; execute each candidate through your harness; record every attempt including failures and abstentions; when the plan says the tier is done, let `attempt record` assess disqualification; `decide`; append nothing by hand); Composition patterns (panel, cascade, draft, embedding helpers, with when to use each); Records you leave behind (routing decision, attempts, disqualifications, eval runs, with the ledger paths); Eval harness and datasets (pointer to references); Install (CLI via `cargo install --path crates/cli`; hosted MCP URL and how to add it in Claude Code, Codex, dsh, Pi; skill symlink paths per harness). Keep SKILL.md under 300 lines; detail goes in references.
2. References: `references/tiers.md` (what each tier is for, what disqualifies it, examples of structural skips), `references/routing-record.md` (every `RoutingDecision` field with meaning), `references/composition.md`, `references/eval-harness.md` (metric vector, held-out split by source family with the hash rule, EvalRun → Disqualification, strict review default and the sampled exception with its conditions), `references/dataset.md` (attempt record as dataset row, rights by purpose, export, what a tier-5 candidate family looks like: high volume, stable, pass rate, sample size), `references/registry.md` (registry fields, how to add a deployment, QoS fields and that they are measured values, model names are configuration).
3. Wording rules: plain and specific; never the forbidden phrase (`needs[ ]you`); harness names only in the frontmatter `harnesses` list and under Install; model names only when labelled indicative as of 2026-10-19.

Checks: `grep -nE "mcp__|Bash\(|Claude Code|Codex|dsh|Pi " skill/SKILL.md` shows matches only inside the YAML frontmatter (the `harnesses:` line) or below the `## Install` heading; frontmatter has the three keys; `wc -l skill/SKILL.md` ≤ 300; every reference file ≥ 40 lines; `grep -rnE "needs[ ]you" skill` empty.
Rollback: revert the branch. Evidence: the grep outputs and line counts.

## V-04 Verify skill — kind: verify — verifies S-04

QA walks T-01…T-06 literally; additionally cross-checks every field named in `references/routing-record.md` and `references/registry.md` against `plan/technology-decisions.md` (and against `crates/core` if S-02 is merged); role-plays the procedure for a `classify` task and a `generate` task and confirms the steps produce the right first tier for each; checks that the procedure never tells the agent to skip a tier without a recorded disqualification.

---

## S-05 MCP Worker — kind: implement — epic E3

Requirements: R-30 R-31 R-32 R-33 R-34.
Depends on: S-02, S-04. Write prefixes: `crates/worker/`.

Steps:
1. `crates/worker/Cargo.toml`: own `[workspace]` table (detached), `worker = "0.8"`, `tier-drop-core = { path = "../core" }`, `serde_json`; `crate-type = ["cdylib"]`.
2. `wrangler.jsonc`: `name: "model-tier-drop-mcp"`, `main: "build/worker/shim.mjs"`, `compatibility_date: "2026-10-16"`, `build.command: "cargo install -q worker-build --locked && worker-build --release"` (amended 2026-11-17 by S-19: the install names `worker-build@0.8.7`), `workers_dev: false`, `preview_urls: false`, `routes: [{ pattern: "model-tier-drop-mcp.bradheitmann.ai", custom_domain: true }]`, `observability: { enabled: true }`. No account id in the file (wrangler takes it from the login).
3. `src/lib.rs`: `#[event(fetch)]` handler; `src/mcp.rs`: JSON-RPC parsing and the method switch mirroring the reference (`initialize`, `server/discover`, `ping`, `tools/list` with `ttlMs: 3600000`, `cacheScope: "public"`, `tools/call`, notifications → 202, batches → -32600, unknown → -32601, `_meta` stateless version check); `src/tools.rs`: the twelve tools with `inputSchema` (`additionalProperties: false`), dispatching to `tier_drop_core`; `src/assets.rs`: `include_str!` of `../../skill/SKILL.md`, every `../../skill/references/*.md`, `../../registry/registry.example.json`; GET routes; security headers; body cap 262144; Origin check; Accept and Content-Type checks.
4. `README.md` in the crate: build, `wrangler dev`, deploy, rollback (`wrangler rollback`), the curl transcript.
5. Local verification: `worker-build --release`; `wrangler dev --port 8787` in the background; curl `initialize`, `tools/list`, `tools/call plan_next` (registry example + a `classify` task), `GET /skill/SKILL.md` sha256 equality; Origin 403; 413 on a 300 KiB body.

Checks: `cargo clippy --manifest-path crates/worker/Cargo.toml --target wasm32-unknown-unknown -- -D warnings` exit 0; `worker-build --release` in `crates/worker` exit 0; the five curl checks against `wrangler dev` with the expected status codes and fields; `cargo fmt --check` in the crate.
Risk controls: no secrets, no bindings, no storage; body cap; Origin check.
Rollback: `wrangler rollback` after deploy; revert the branch before. Evidence: command outputs, the curl transcript.

## V-05 Verify MCP Worker — kind: verify — verifies S-05

QA rebuilds (`worker-build --release`), runs `wrangler dev` itself, performs its own curl transcript for T-30…T-34 (including a `tools/list` check that every tool has `additionalProperties: false`, and `tools/call` with an invalid payload returning `isError: true` and a JSON-RPC 200, not a 500), and confirms the served `SKILL.md` hash equals the repository file.

---

## S-06 Deploy and live verification — kind: implement — epic E3

Requirements: R-35.
Depends on: S-03, S-05 (both S-03 and S-06 write `README.md`, so they are ordered). Write prefixes: `crates/worker/README.md` (live URL and transcript section), `README.md` (MCP URL).

Steps: 1 `wrangler whoami | grep -v -iE 'account id|[0-9a-f]{32}'` to confirm login without printing identifiers; 2 `wrangler deploy` from `crates/worker`; if the custom domain fails to attach, switch to `workers_dev: true`, redeploy and record the reason; 3 live curls: `initialize`, `tools/list`, `tools/call plan_next`, `GET /skill/SKILL.md` hash; 4 record the redacted transcript in `crates/worker/README.md`.

Checks: three live HTTP 200s with the fields of T-31/T-32; hash equality; `wrangler deployments list` shows the version (identifiers redacted in the evidence).
Rollback: `wrangler rollback`. Evidence: the redacted transcript.

## V-06 Verify live deployment — kind: verify — verifies S-06

QA performs its own live `initialize`, `tools/list`, `tools/call decide` with a two-attempt payload, and `GET /registry/example.json`, from a fresh shell; confirms no account identifier appears in any committed file (`grep -rEo '\b[0-9a-f]{32}\b' --exclude-dir=target --exclude-dir=node_modules --exclude-dir=.git --exclude=Cargo.lock --exclude=pnpm-lock.yaml .` is empty; the word boundaries keep 64-character sha256 digests in `plan/graph.json`, `plan/build.json` and tests from matching).

---

## S-07 dsh adapter — kind: implement — epic E4

Requirements: R-40 R-41 R-42 R-43.
Depends on: S-03, S-04, S-06 (for the live URL; use the planned URL if S-06 is not yet merged and update after). Write prefixes: `adapters/`.

Steps:
1. `adapters/dsh/package.json` (`name: dsh-tier-drop`, `private: true`, `type: module`, `engines.node >= 24`, `packageManager: pnpm`), peer deps pinned to the installed dsh: `@deepseek-ai/cordis` 4.0.2, `@deepseek-ai/dsh-tools` 0.1.6-alpha.2, `@deepseek-ai/schemastery`; `dsh.bundle.patch: ./cordis.patch.yml`; scripts `build` (tsc), `typecheck` (tsc --noEmit), `test` (node --test tests/*.test.ts), `check`.
2. `tsconfig.json` strict (`strict`, `noUncheckedIndexedAccess`, `exactOptionalPropertyTypes`, `module: NodeNext`), `rootDir: src`, `outDir: dist`.
3. `src/index.ts`: `name`, `inject = ['tools']`, `Config` via schemastery (`binary`, `ledgerDir`, `registryPath`, `policyPath?`, `timeoutMs?`), `apply(ctx, config)` registering the five tools with `defineTool`; a `runCli(args, stdin, signal)` helper with `execFile` (no shell), `timeout`, `maxBuffer 8 MiB`, JSON parse of stdout, error → `{ ok: false, error: { code, message } }`; tool arguments are validated and may not carry paths.
4. `cordis.patch.yml` with the two rows (native plugin and `mcp-tier-drop` streamable-http mount); `README.md` with install steps (CLI install, `pnpm install && pnpm build`, `dsh plugin --profile <p> add <path>`, patch rows, skill symlink) and the **Pi** section (R-43).
5. `tests/plugin.test.ts`: a fake `ctx` with `tools.register` capturing definitions; point `binary` at the real `tier-drop` built by `cargo build -p tier-drop-cli` (`../../target/debug/tier-drop`) and run `tier_drop_plan` over a temporary ledger; assert five registrations and the plan's `kind`.
6. Isolated dsh composition check (R-41): `export DSH_HOME=$(mktemp -d)`; `npx -y @deepseek-ai/dsh@0.1.6-alpha.2 --profile tdcheck --from-default-profile headless --dump-config` to initialise; `npx -y @deepseek-ai/dsh@0.1.6-alpha.2 plugin --profile tdcheck add <absolute path to adapters/dsh>`; `npx … --profile tdcheck --patch <absolute path to adapters/dsh/cordis.patch.yml> --dump-config`; confirm both rows appear resolved. Record the exact commands and output in `adapters/dsh/README.md` under "Verified". Do not touch `~/.dsh`.

Checks: `pnpm --dir adapters/dsh install` exit 0; `pnpm --dir adapters/dsh check` exit 0; the dump-config output contains `dsh-tier-drop` and `mcp-tier-drop`; `ls adapters/dsh/src` contains only `.ts`.
Rollback: revert the branch; the temporary `DSH_HOME` is deleted. Evidence: outputs, the dump-config excerpt.

## V-07 Verify dsh adapter — kind: verify — verifies S-07

QA runs `pnpm --dir adapters/dsh check`, repeats the isolated `DSH_HOME` composition check from scratch, confirms a tool argument carrying `ledgerDir` is rejected, confirms the Pi section has the three differences and does not claim a built Pi adapter, confirms `~/.dsh` was not modified (`stat -f %m ~/.dsh/profiles/headless/cordis.patch.yml` unchanged versus the value recorded before the slice).

---

## S-08 Plan graph and compiled build — kind: implement — epic E5

Requirements: R-54.
Depends on: S-01. Write prefixes: `plan/graph.json`, `plan/scope.json`, `plan/build.json`, `plan/contracts/`, `plan/sources.md`.

Steps:
1. Build the REVENG core in a disposable copy: `cp -R ~/.agents/skills/reveng/core /tmp/reveng-core && cargo build --release --manifest-path /tmp/reveng-core/Cargo.toml`.
2. Author `plan/graph.json` as `reveng.graph/1` (types in `~/.agents/skills/reveng/core/src/model.rs`, validation in `graph.rs`): sources (this repository's `plan/commission.md` with its sha256, and the two owner decision documents by logical uri `owner:<filename>` with sha256, read_status full); node types for intent, job, epic, story, requirement, test, slice; edge categories and types including the contract roles (`requirement_of_epic`, `accepted_by_test`, `story_of_epic`, `slice_of_story`, `implements_obligation`, `verifies_obligation`, `prerequisite` with `execution_dependency: true`); nodes: the root intent, jobs, the five epics, one story per slice group, every `R-` requirement with `requirement` payload (epic, tests, critical, kind, applicability), every `T-` test, every `S-`/`V-` slice with a full `Slice` payload copied from `plan/contracts.md` (steps, outputs, checks as `command` or `file_exists` primitives, risk controls, rollback, evidence); edges: every relation above, with `prerequisite` edges exactly equal to each slice's `depends_on`.
3. `plan/scope.json` with `mode: full`.
4. `reveng compile plan/graph.json plan/scope.json plan/build` then move `build.json` and `contracts/` under `plan/`; run twice and diff.
5. `plan/sources.md`: the source list with hashes and how to recompute them.

Checks: `/tmp/reveng-core/target/release/reveng compile plan/graph.json plan/scope.json /tmp/out1` exit 0 and again to `/tmp/out2`; `diff -r /tmp/out1 /tmp/out2` empty; `jq '.slices | length' plan/build.json` equals the number of `## S-` and `## V-` headings in `plan/contracts.md` (18 at S-08; 22 after S-10); `jq -r '.selected_requirement_ids[]' plan/build.json | sort` equals the sorted R-ids in `plan/requirements.md`.
Rollback: revert the branch. Evidence: compile output JSON, diff result, the two jq outputs.

## V-08 Verify plan graph — kind: verify — verifies S-08

QA rebuilds the compiler in its own disposable directory, compiles, compares bytes with the committed `plan/build.json` and `plan/contracts/*.json`, deletes one verifier slice from a scratch copy of the graph and confirms the compiler rejects it, and confirms every `depends_on` in `plan/contracts.md` matches a `prerequisite` edge.

---

## S-09 README, docs, CI green, publication — kind: implement — epic E5

Requirements: R-50 R-52 R-53 R-55.
Depends on: S-03, S-06, S-07, S-08 merged. Write prefixes: `README.md`, `AGENTS.md`, `docs/`, `.github/`.

Steps: 1 README: the rule in one screen, layout, install CLI, walkthrough (from S-03), hosted MCP (URL, add to Claude Code / Codex / dsh / Pi), dsh adapter, eval and dataset summary, development (fmt, clippy, test, wasm build, adapter check, gitleaks), licence; 2 run every CI command locally from a fresh clone in a temporary directory; 3 `gitleaks detect --redact`; 4 `gh repo create bradheitmann/model-tier-drop --public --source . --remote origin --push` (from `main` after the QA gate), set description and topics; 5 confirm CI runs green on GitHub (`gh run list`), fix if not, within the three-attempt budget.

Checks: fresh-clone run of all CI commands exit 0; `gh repo view --json visibility,licenseInfo`; `gh run list --limit 1` shows success (or the exact failure is reported).
Rollback: the repository can be made private with `gh repo edit --visibility private` if a defect is found after publication. Evidence: outputs.

## V-09 Verify publication — kind: verify — verifies S-09

QA clones `https://github.com/bradheitmann/model-tier-drop` into a temporary directory with no prior context, follows the README top to bottom, runs the CI commands and the walkthrough, confirms licence and visibility, and confirms the live MCP URL in the README answers `initialize`.

---

## S-10 Adjacent escalation moves — kind: implement — epics E1 E2 E3 (amendment 2026-10-31)

Requirements: R-07, R-20 (adjacent command), R-21 (eleven schemas), R-23, R-24, R-32 (thirteen tools). Normative design: `plan/amendments/2026-10-31-adjacent-escalation.md` and "AdjacentMoves" in `plan/technology-decisions.md`.
Depends on: S-01 to S-09 merged (main 30ffe92 or later). Write prefixes: `crates/core/`, `crates/cli/`, `crates/worker/src/`, `crates/worker/README.md`, `registry/registry.example.json`, `skill/SKILL.md`, `README.md`, `plan/graph.json`, `plan/build.json`, `plan/contracts/`, `plan/sources.md`, `Cargo.lock`.

Steps:
1. `crates/core`: add `Model.lineage: Option<String>` (`#[serde(default)]`); add module `adjacent` with `ModelRef`, `AdjacentMoves`, `Move`, `MoveKind`, `PassedOver` and `adjacent(&ModelRef, &Task, &Registry, &[Disqualification], &Policy) -> AdjacentMoves`, reusing `ladder`, `qos_gate` and the existing single-candidate ordering (no second copy of either); register `adjacent_moves` in `schemas()`.
2. Unit tests named `adjacent_*` covering every observation in T-23, plus a test for each reading of the owner decision point (passed-over tiers count as one step; the alternative returns nothing), with the alternative behind a test-only flag or as a documented assertion of the current reading.
3. `registry/registry.example.json`: set `lineage` on every model (indicative, as of the registry date). Test fixtures for `more_reasoning` use a model with at least three reasoning levels (T-23).
4. CLI `tier-drop adjacent` per `plan/technology-decisions.md`; integration test over the example registry; update `schemas_lists_ten…` to eleven (rename the test).
5. Worker: tool `adjacent` with a closed `inputSchema`; update the tool count to thirteen in code, tests, module docs and `crates/worker/README.md`.
6. `skill/SKILL.md`: section "After a failure: adjacent moves" (R-07). `README.md`: the tool list and the CLI line.
7. `plan/graph.json`: add R-07, R-23, R-24, T-07, T-23, T-24, S-10, V-10, S-11, V-11 with their edges; recompile `plan/build.json` and `plan/contracts/` as in S-08 and diff two compiles.

Checks: `cargo fmt --all --check` exit 0; `cargo clippy --workspace --all-targets -- -D warnings` exit 0; `cargo test --workspace` exit 0; `cargo test --manifest-path crates/worker/Cargo.toml` exit 0; `cargo clippy --manifest-path crates/worker/Cargo.toml --target wasm32-unknown-unknown -- -D warnings` exit 0; `tier-drop schemas | jq "keys | length"` = 11; `jq ".slices | length" plan/build.json` = 22; `charter check --strict` exit 0; `gitleaks protect --staged --redact` exit 0.
Rollback: revert the branch. Evidence: outputs, the `adjacent` output for the README task from the tier-3 example model at its first level.

## V-10 Verify adjacent escalation moves — kind: verify — verifies S-10

QA (a model family different from the author's) reruns every S-10 check on the frozen tip, then, by hand over the example registry: confirms no move spans two effective ladder steps for every model × level as `from`; confirms a remote target is absent with `send_remote: false`; confirms `one_tier_down_specialist` never names an unbound non-`system_one` model; confirms the core crate gained no `std::fs`, `std::net`, `std::time` or `SystemTime` use; mutants: (a) make `one_tier_up` look two steps up (an `adjacent_*` test must fail), (b) drop the QoS filter from targets (a test must fail), (c) return all higher reasoning levels instead of the next (the three-level `more_reasoning` test of T-23 must fail).

## S-11 Deploy the adjacent tool — kind: implement — epic E3

Requirements: R-32, R-35. Depends on: V-14 accepted; S-19 merged (amendment 2026-11-17). Write prefixes: `crates/worker/README.md` (deployment record only).
Steps: deploy the Worker from the V-14-accepted S-14 tip (S-10 plus registry /2; amendment 2026-11-05), with main merged into it after S-19 lands (amendment 2026-11-17, corrected the same day after S-19 landed: the deploy tip is branch s11, main with s14 merged in, so it carries the pinned build tool and the tokio 1.54.1 lock; `git diff <S-14 tip> <deploy tip> -- crates/worker/src` names only S-19's test module `build_pin.rs` and its `#[cfg(test)]` registration in `lib.rs`, so no non-test Worker code differs from what V-14 accepted). The PM deploys, through `doppler run --project model-tier-drop --config dev`; no pair seat handles the Cloudflare token (`wrangler deploy` as in S-06), BEFORE S-10 merges to main: the deployed Worker rejects unknown fields, so the Slice Zero test (`crates/cli/tests/slice_zero.rs`) fails between a merge that adds `lineage` to the example registry and the deploy. Record the deployment id and the live checks.
Checks: live `tools/list` has 13 tools; live `tools/call adjacent` for the README task returns `isError: false`; `cargo test -p tier-drop-cli --test slice_zero -- --ignored` passes on the S-10 tip against the live MCP.
Rollback: `wrangler rollback` to the previous deployment (recorded in S-06). Evidence: deployment id, the three live outputs.

## V-11 Verify the adjacent deployment — kind: verify — verifies S-11

QA reruns the three live checks from a fresh clone of the deploy tip (branch s11; amendment 2026-11-17) and confirms the deployment id in `crates/worker/README.md` matches `wrangler deployments list`. The PM runs that list through Doppler and keeps its output with the slice evidence; QA compares against the kept output, so no pair seat handles the Cloudflare token.

---

## S-12 Registry facts from a pinned model-atlas export — kind: implement — epic E2 (amendment 2026-11-01)

Requirements: R-25. Normative design: `plan/amendments/2026-11-01-atlas-export-customer.md`.
Depends on: S-01 to S-09 merged; independent of S-10 and S-11. Write prefixes: `crates/cli/src/atlas.rs`, `crates/cli/src/lib.rs` or `crates/cli/src/main.rs` (module registration only), `crates/cli/tests/atlas_export.rs`, `crates/cli/tests/fixtures/`, `crates/cli/Cargo.toml`, `Cargo.lock`. Not `plan/graph.json`: s10 (unmerged, waiting on S-11) carries the 22-slice graph, so the graph is recompiled once, to 24 slices, after s10 and S-12 have both merged (STATE next item).

Steps:
1. Vendor the export file that PM-MODEL-ATLAS announced for the focus window as `crates/cli/tests/fixtures/model-atlas-export-<export_version>.json`, byte for byte. Record its export_version, sha256 and source commit in a comment at the top of the test.
2. Tests first (`crates/cli/tests/atlas_export.rs`): the fixture's sha256 equals the pinned constant; every card resolves without `atlas_fact_missing`; an Unknown tariff stays Unknown, never 0.0; a stale record keeps its flag; every Known fact's source resolves.
3. Implement `crates/cli/src/atlas.rs`: serde types for the parts of `model-atlas.export/1` used here, `resolve(card, route?) -> ResolvedFacts`, and the issues. The core crate is untouched.

Checks: `cargo fmt --all --check` exit 0; `cargo clippy --workspace --all-targets -- -D warnings` exit 0; `cargo test --workspace` exit 0; `cargo test -p tier-drop-cli --test atlas_export` exit 0; `git diff main -- crates/core plan/graph.json plan/build.json` empty; `charter check --strict` exit 0; `gitleaks protect --staged --redact` exit 0; `grep -rn '/Users/' crates/cli/tests/fixtures` prints nothing.
Rollback: revert the branch. Evidence: outputs, plus the pinned export_version and sha256.

## V-12 Verify registry facts from a pinned model-atlas export — kind: verify — verifies S-12

QA (a model family different from the author's) reruns every S-12 check on the frozen tip. It confirms the fixture bytes equal the export at the announced model-atlas commit (`git -C <model-atlas> show <commit>:<path> | shasum -a 256`). Mutants:
- (a) edit one fact value in the fixture: the sha256 test fails;
- (b) map an Unknown tariff to 0.0: the unpriced-route test fails;
- (c) drop the stale flag: the stale test fails;
- (d) skip the source lookup: the source test fails.

---

## S-13 Re-pin the model-atlas export to 2026.11.01-4 — kind: implement — epic E2 (amendment 2026-11-01, addendum 2026-11-02)

Requirements: R-25. Depends on: S-12 merged. Write prefixes: `crates/cli/src/atlas.rs`, `crates/cli/tests/atlas_export.rs`, `crates/cli/tests/fixtures/`.
Steps: 1. Vendor exports/model-atlas.export-2026.11.01-4.json byte for byte as `crates/cli/tests/fixtures/model-atlas-export-2026.11.01-4.json`, replace the pinned sha256, and remove the -2 fixture in the same commit with `git rm` (not a filesystem delete). 2. Tests first: every one of the 4 cards resolves; route costs with cost_basis and is_free; the implied free route resolves to 0.15/0.5 with is_free true; an implied price of 0 on a derived copy raises `atlas_implied_price_zero`; lineage from maker_id (deepseek, qwen, xiaomi) with architecture Unknown; the existing unpriced and stale derived-copy tests are kept. 3. Implement the addendum rules in `atlas.rs`.
Checks: `cargo fmt --all --check` exit 0; `cargo clippy --workspace --all-targets -- -D warnings` exit 0; `cargo test --workspace` exit 0; `cargo test -p tier-drop-cli --test atlas_export` exit 0; `git diff main -- crates/core` empty; `charter check --strict` exit 0; `gitleaks protect --staged --redact` exit 0.
Rollback: revert the branch.

## V-13 Verify the re-pin — kind: verify — verifies S-13

QA (different family) reruns the S-13 checks on the frozen tip, confirms the fixture bytes equal model-atlas 7435bbd's file, and applies mutants: (a) map an implied price of 0 as a valid zero (the implied-zero test fails); (b) build lineage as maker/architecture with an unknown architecture (the lineage test fails); (c) edit one byte of the fixture (the sha test fails).

## S-14 Registry version 2 for lineage-bearing registries — kind: implement — epic E2 (amendment 2026-11-05)

Requirements: R-26. Depends on: V-10 accepted; built on the S-10 tip, before S-11. Write prefixes: `crates/core/src/registry.rs`, `crates/core/tests/`, `registry/registry.example.json`, `crates/cli/tests/`, `skill/references/registry.md` (it documents the version and the Worker serves it).
Steps: 1. Tests first, as in T-26. 2. Accept `tier-drop.registry/1` and `/2` in the engine's validator; refuse `/1` with lineage naming `/2`; list accepted versions in every version refusal. 3. Set the example registry to `/2`.
Checks: `cargo fmt --all --check` exit 0; `cargo clippy --workspace --all-targets -- -D warnings` exit 0; `cargo test --workspace` exit 0; the core stays pure (no new I/O, clock or network); `charter check --strict` exit 0; `gitleaks protect --staged --redact` exit 0.
Rollback: revert the branch.

## V-14 Verify registry version 2 — kind: verify — verifies S-14

QA (different family) reruns the S-14 checks on the frozen tip and applies mutants: (a) accept `/1` with lineage (the refusal test fails); (b) drop `/2` from the accepted list (the `/2` test fails); (c) remove the accepted-versions list from the refusal message (the `/3` test fails).

## S-16 Re-pin the model-atlas export to 2026.11.05-2 and de-duplicate the unknown-cost reason — kind: implement — epic E2 (pin refresh 2026-11-10; S-15 is reserved for committed schemas)

Requirements: R-25. Depends on: nothing unmerged (main; `crates/cli` only, independent of s10/s14). Write prefixes: `crates/cli/src/atlas.rs`, `crates/cli/tests/atlas_export.rs`, `crates/cli/tests/fixtures/`.
Steps: 1. Vendor model-atlas `exports/model-atlas.export-2026.11.05-2.json` byte for byte as `crates/cli/tests/fixtures/model-atlas-export-2026.11.05-2.json`, replace the pinned sha256 (7c75a2cf476d370808505bb8ffb3af12170d9721498fc26015246dde507ef93b) and version, and remove the 2026.11.02-3 fixture in the same commit with `git rm`. 2. Tests first: all 6 cards resolve with no `atlas_fact_missing` (adds `deepseek-v4.1-flash` and `glm-5.3-flash`); `route.deepseek.deepseek-flash` belongs to card `deepseek-v4.1-flash` and card `deepseek-v4-flash` has no route (cost Unknown "no route in export"); the glm-5.3-flash route cost is Unknown, never 0, and its reason states each distinct tariff reason once (no repeated clause); the existing tests are kept, with their expectations moved to the new export where its facts differ. 3. In `atlas.rs`, join the input and output tariff reasons without repeating an identical or contained reason.
Checks: `cargo fmt --all --check` exit 0; `cargo clippy --workspace --all-targets -- -D warnings` exit 0; `cargo test --workspace` exit 0; `git diff main -- crates/core` empty; `charter check --strict` exit 0; `gitleaks protect --staged --redact` exit 0.
Rollback: revert the branch. After landing, the PM asks PM-MODEL-ATLAS to update the tier-drop row in model-atlas `exports/CONSUMERS.tsv` (their repository).

## V-16 Verify the re-pin to 2026.11.05-2 — kind: verify — verifies S-16

QA (different family from the author) reruns the S-16 checks on the frozen tip, confirms the fixture bytes equal model-atlas's file at its PINS.tsv current row, and applies mutants: (a) edit one byte of the fixture (the sha test fails); (b) restore the plain join of both tariff reasons (the no-repeated-clause test fails); (c) map the glm unknown tariff to 0.0 (the never-zero test fails).

## S-17 Re-pin the model-atlas export to 2026.11.10-1 — kind: implement — epic E2 (pin refresh 2026-11-10, second of the day; ordered by reveng's acting EXEC-PM for the run 54 ladder)

Requirements: R-25. Depends on: S-16 merged. Write prefixes: `crates/cli/src/atlas.rs`, `crates/cli/tests/atlas_export.rs`, `crates/cli/tests/fixtures/`.
Steps: 1. Vendor model-atlas `exports/model-atlas.export-2026.11.10-1.json` byte for byte as `crates/cli/tests/fixtures/model-atlas-export-2026.11.10-1.json`, replace the pinned sha256 (ee364d3869efbd040bdb7f45bce176d08308152162033411d9f8966e36f06a81) and version, and remove the 2026.11.05-2 fixture in the same commit with `git rm`. 2. Tests first. This export is the first pinned one with records the producer itself marks stale: a card read with no route keeps its own record's flag; a read through a stale route carries `stale: true` on the route-derived facts (context window and cost) and on the result; no stale fact is dropped or turned Unknown because it is stale. The six cards still resolve with no `atlas_fact_missing`; the export's new `observations.role_outcomes` are ignored by the reader without error (reading them is out of scope). Every S-16 test is kept, with expectations moved only where this export's facts differ. 3. Change `atlas.rs` only if a test requires it.
Checks: as S-16.
Rollback: revert the branch.

## V-17 Verify the re-pin to 2026.11.10-1 — kind: verify — verifies S-17

QA (different family from the author) reruns the S-17 checks on the frozen tip, confirms the fixture bytes equal model-atlas's file at its PINS.tsv current row, and applies mutants: (a) edit one byte of the fixture (the sha test fails); (b) make a read through a stale route report `stale: false` (the stale-route test fails); (c) restore the plain join of both tariff reasons (the no-repeated-clause test fails).

## S-18 Re-pin the model-atlas export to 2026.11.10-2 — kind: implement — epic E2 (pin refresh 2026-11-10, third of the day; the export that adds the xiaomi-mimo-v2.6-pro card)

Requirements: R-25. Depends on: S-17 merged. Write prefixes: `crates/cli/src/atlas.rs`, `crates/cli/tests/atlas_export.rs`, `crates/cli/tests/fixtures/`.
Steps: 1. Vendor model-atlas `exports/model-atlas.export-2026.11.10-2.json` byte for byte as `crates/cli/tests/fixtures/model-atlas-export-2026.11.10-2.json`, replace the pinned sha256 (fe83a346aa4809dd1356747b0d55823f1a3166261703d128303930cf79741a9c) and version, and remove the 2026.11.10-1 fixture in the same commit with `git rm`. 2. Tests first: seven cards resolve with no `atlas_fact_missing`; card `xiaomi-mimo-v2.6-pro` read through `route.openrouter.xiaomi-mimo-v2-6-pro` gives cost Known 0.435 in / 0.87 out with its source, maker Known xiaomi, reasoning levels Unknown with the export's reason, the route's stated context, and the route's stale flag; every S-17 test is kept, with expectations moved only where this export's facts differ. 3. Change `atlas.rs` only if a test requires it.
Checks: as S-16.
Rollback: revert the branch. After landing, the PM tells PM-MODEL-ATLAS, who updates the tier-drop row in model-atlas `exports/CONSUMERS.tsv`.

## V-18 Verify the re-pin to 2026.11.10-2 — kind: verify — verifies S-18

QA (different family from the author) reruns the S-18 checks on the frozen tip, confirms the fixture bytes equal model-atlas's file at its PINS.tsv current row, and applies mutants: (a) edit one byte of the fixture (the sha test fails); (b) remove `xiaomi-mimo-v2.6-pro` from the card list (the card-count test fails); (c) change the expected mimo-pro output price (the mimo-pro test fails, proving it reads the export).

## S-19 Pin the Worker build tool — kind: implement — epic E3 (amendment 2026-11-17; main's CI has been red since 2026-11-12, and S-11 cannot build)

Requirements: R-35. Normative design: `plan/amendments/2026-11-17-worker-build-pin.md`. Depends on: nothing unmerged. Write prefixes: `.github/workflows/ci.yml` (the `worker build` step only), `crates/worker/wrangler.jsonc` (`build.command` only), `crates/worker/src/` (one test module, compiled only under `cfg(test)`), `crates/worker/README.md` and `README.md` (the lines that name the install command).
Steps: 1. Tests first, in the Worker crate, reading `wrangler.jsonc`, `.github/workflows/ci.yml` and `Cargo.lock` with `include_str!`: `build_tool_is_pinned_in_wrangler_and_ci` (both files install the same exact `worker-build@<version>`, and neither installs worker-build without a version) and `build_tool_pin_matches_locked_worker` (the pin's major.minor equals the locked `worker` crate's). Both fail before the change. 2. Change the two install commands to `worker-build@0.8.7`. 3. README.md's gate line names the pinned install, and the build section of crates/worker/README.md states the pinned install once.
Checks: `cargo fmt --all --check --manifest-path crates/worker/Cargo.toml` exit 0; `cargo test --manifest-path crates/worker/Cargo.toml` exit 0; `cargo clippy --manifest-path crates/worker/Cargo.toml --target wasm32-unknown-unknown -- -D warnings` exit 0; in `crates/worker`, the `build.command` from `wrangler.jsonc` run as written exits 0; the root workspace gates (`cargo fmt --all --check`, `cargo clippy --workspace --all-targets -- -D warnings`, `cargo test --workspace`) exit 0; `git diff main -- crates/core crates/cli crates/worker/Cargo.toml crates/worker/Cargo.lock` is empty; `charter check --strict` exit 0; `gitleaks protect --staged --redact` exit 0. After the PM pushes the frozen head: the `ci` run on that commit succeeds, including the step `worker build`.
Rollback: revert the branch. Evidence: the outputs, and the CI run id on the frozen head.

## V-19 Verify the build tool pin — kind: verify — verifies S-19

QA (different family from the author) reruns the S-19 checks on the frozen tip, reads the CI run on the frozen head with `gh run view`, and applies mutants: (a) remove `@0.8.7` from the install in `ci.yml` (`build_tool_is_pinned_in_wrangler_and_ci` fails); (b) remove it from `wrangler.jsonc` (the same test fails); (c) set both installs to `worker-build@0.9.0` (`build_tool_pin_matches_locked_worker` fails). QA does not run an unpinned install on the host: it would replace the shared worker-build.

## S-20 Re-pin the model-atlas export to 2026.11.17-7 — kind: implement — epic E2 (owner order 2026-12-15, relayed by the llm-serve PM)

Requirements: R-25. Depends on: nothing unmerged (main; `crates/cli` only). Write prefixes: `crates/cli/src/atlas.rs`, `crates/cli/tests/atlas_export.rs`, `crates/cli/tests/fixtures/`.
Steps: 1. Vendor model-atlas `exports/model-atlas.export-2026.11.17-7.json` byte for byte as `crates/cli/tests/fixtures/model-atlas-export-2026.11.17-7.json`, replace the pinned sha256 (80b930ee2dc724cad613193ece7654a395da7802fc08cbfb267409460461efd5) and version, and remove the 2026.11.10-2 fixture in the same commit with `git rm`. 2. Tests first: eight cards resolve with no `atlas_fact_missing` (adds `gpt-6.1-terra`); card `gpt-6.1-terra` read through `route.openai.gpt-6-1-terra` gives cost Known 1.0 in / 5.0 out with a source that resolves in the export, maker Known, and the route's stated context (1050000); every S-18 test is kept, with expectations moved only where this export's facts differ, each named in the commit message. 3. Change `atlas.rs` only if a test requires it. No new comments; delete comment lines the change makes false.
Checks: as S-16.
Rollback: revert the branch. After landing, the PM tells PM-MODEL-ATLAS, who updates the tier-drop row in model-atlas `exports/CONSUMERS.tsv`.

## V-20 Verify the re-pin to 2026.11.17-7 — kind: verify — verifies S-20

QA (different family from the author, different reasoning level) reruns the S-20 checks on the frozen tip, confirms the fixture bytes equal model-atlas's file at its PINS.tsv current row, and applies mutants: (a) edit one byte of the fixture (the sha test fails); (b) remove `gpt-6.1-terra` from the card list (the card-count test fails); (c) change the expected terra output price (the terra test fails, proving it reads the export).

## S-21 Ship registry/2 with atlas_ref and llm-serve deployment ids — kind: implement — epic E2 (amendment 2026-12-15)

Requirements: R-26, R-25. Normative design: `plan/amendments/2026-12-15-registry-v2-atlas-ref.md`. Depends on: S-20 merged; V-10 and V-14 accepted (their branches merge in as step 1). Write prefixes: the paths s10 and s14 changed (merged as accepted, not edited), `crates/core/src/registry.rs`, `crates/core/tests/`, `registry/registry.example.json`, `crates/cli/tests/`, `crates/worker/src/` (only if a Worker test needs the new field), `skill/references/registry.md`.
Steps: 1. Merge branch s14 (ce2cc3b, which contains s10) into the slice branch with `--no-ff`; on a conflict in `charter/STATE.md` keep the slice branch's text; report any other conflict before resolving it. 2. Tests first: `atlas_ref` accepted in the valid form on a /2 registry; `atlas_ref_malformed` for a value without the `model-atlas:` prefix, without `@`, with an uppercase card or with a malformed export version; `atlas_ref_requires_registry_v2` on a /1 registry; the example's `atlas_ref` values name cards in the vendored export at the pinned version; the URL and secret ban holds outside `atlas_ref`. 3. Add the field and the two issues to the engine's validator. 4. Edit the example registry: deployment ids, the three `atlas_ref` values, and `ds4` per the rule. 5. Document `atlas_ref` once in `skill/references/registry.md`.
Checks: the root workspace gates (`cargo fmt --all --check`, `cargo clippy --workspace --all-targets -- -D warnings`, `cargo test --workspace`) exit 0; the Worker gates (`cargo fmt --all --check --manifest-path crates/worker/Cargo.toml`, `cargo test --manifest-path crates/worker/Cargo.toml`, `cargo clippy --manifest-path crates/worker/Cargo.toml --target wasm32-unknown-unknown -- -D warnings`) exit 0; the core stays pure; no comment line added in first-party code; `charter check --strict` exit 0; `gitleaks protect --staged --redact` exit 0; the CI run on the frozen head succeeds.
Rollback: revert the merge commit on main.

## V-21 Verify registry/2 with atlas_ref — kind: verify — verifies S-21

QA (different family, model and reasoning level from the author) reruns the S-21 checks on the frozen tip and applies mutants: (a) accept an `atlas_ref` without `@` (the malformed test fails); (b) accept `atlas_ref` on a /1 registry (the v2 test fails); (c) change one example `atlas_ref` to `@2026.11.10-2` (the pin-tie test fails); (d) put `http` in a model's notes (the ban test fails). QA also confirms that the s10 and s14 trees arrive unchanged: `git diff s14 <frozen head> -- crates/core/src/adjacent.rs` is empty.

## S-22 Trustworthy disqualification — kind: implement — epic E1 (amendment 2026-12-15-trustworthy-disqualification)

Requirements: R-04, R-14, R-15 (G1). Normative design: `plan/amendments/2026-12-15-trustworthy-disqualification.md`. Depends on: S-21 merged. Write prefixes: `crates/core/src/`, `crates/core/tests/`, `crates/cli/src/`, `crates/cli/tests/`, `crates/worker/src/`, `registry/policy.default.json`, `skill/references/` (the pages that state the threshold or the policy fields).
Steps: 1. Tests first, each failing before the change: an attempt off the held-out side never counts; with only training-side attempts a tier failing every attempt is not disqualified; the Wilson bounds for 0 of 5 and 1 of 5 at 0.95 equal reference values to 1e-9; 0 of 5 disqualifies and 1 of 5 does not at `max_pass_rate` 0.5; `threshold_basis` is required in a /2 policy and read as a guess from /1; an attempt missing a floor metric ranks after every measured one and is listed as unmeasured; the record tallies judge kinds; a /1 disqualification record still parses. 2. Implement in the engine (pure: no I/O, clock or network). 3. Thread the split through the CLI and the Worker tool. 4. Update the default policy to /2.
Checks: the root workspace gates and the Worker gates (as S-21) exit 0; the core stays pure; no comment line added in first-party code; `charter check --strict` exit 0; `gitleaks protect --staged --redact` exit 0; the CI run on the frozen head succeeds.
Rollback: revert the merge commit on main.

## V-22 Verify trustworthy disqualification — kind: verify — verifies S-22

QA (different family, model and reasoning level from the author) reruns the S-22 checks on the frozen tip and applies mutants: (a) count every attempt regardless of split (the training-side test fails); (b) decide on the point estimate instead of the upper bound (the 1-of-5 test fails); (c) score a missing metric as 0.0 (the unmeasured test fails); (d) accept a /2 policy without `threshold_basis` (its test fails); (e) refuse a /1 disqualification record (the old-record test fails).

## S-23 Money as integer micro-USD — kind: implement — epic E1 (amendment 2026-12-15-money-micro-usd)

Requirements: R-10, R-15, R-16. Normative design: `plan/amendments/2026-12-15-money-micro-usd.md`. Depends on: S-22 merged. Write prefixes: `crates/core/src/`, `crates/core/tests/`, `crates/cli/src/`, `crates/cli/tests/`, `crates/worker/src/`, `registry/`, `skill/references/` (the pages that state cost fields), `adapters/dsh/src/` (only if it writes cost).
Steps: 1. Tests first, each failing before the change: no money field in the core's public records is a float (a schema test over the generated JSON schemas); an attempt with `cost_micro_usd: null` validates and ranks after a priced attempt of equal quality; a `/1` attempt line with `cost_usd: 0.25` parses as 250000; a `/1` local attempt with `0.0` reads as unpriced; a `/1` registry tariff 0.435 reads as 435000; the example registry prices remote models in micro-USD and leaves local models unpriced; a decision record lists unpriced entries. 2. Implement in the engine (pure). 3. Thread through the CLI, the Worker and the example registry.
Checks: the root workspace gates and the Worker gates (as S-21) exit 0; the core stays pure; no comment line added in first-party code; `charter check --strict` exit 0; `gitleaks protect --staged --redact` exit 0; the CI run on the frozen head succeeds.
Rollback: revert the merge commit on main.

## V-23 Verify money as integer micro-USD — kind: verify — verifies S-23

QA (different family, model and reasoning level from the author) reruns the S-23 checks on the frozen tip and applies mutants: (a) read an unpriced cost as 0 (the ranking test fails); (b) make one money field an `f64` again (the schema test fails); (c) round a `/1` float by truncation (the conversion test with a value that rounds differently fails); (d) refuse a `/1` attempt line (the old-record test fails).

## S-24 Execution tiers in the registry (registry/3) — kind: implement — epic E2 (amendments 2026-12-16-routing-agent-proposed, 2026-12-16-routing-approved-build-2; interim, not protected)

Requirements: R-60 (provisional). Normative design: `plan/amendments/2026-12-16-routing-agent-proposed.md`, section S-24, with the corrections L1, L2 and S-23 in `plan/amendments/2026-12-16-routing-approved-build-2.md`. Depends on: S-21, S-22 and S-23 merged. Write prefixes: `crates/core/src/execution_tier.rs` (new), `crates/core/src/registry.rs`, `crates/core/src/plan.rs` (`structural_skip`, `fitting_models` and `helper` only), `crates/core/src/lib.rs` (module registration and the schema list only), `crates/core/tests/`, `skill/references/registry.md`.
Steps and checks: as the normative section states. The elite fixture entry is family-compatible, QoS-qualified and priced in integer micro-USD per Mtok with the lowest `Cost::key` of every frontier-tier model.
Rollback: revert the merge commit on main.

## V-24 Verify execution tiers in the registry — kind: verify — verifies S-24

QA (different family, model and reasoning level from the author) reruns the S-24 checks on the frozen tip and applies the normative section's mutants (a), (b), (c), (d), (e), (e2) and (f), each turning its named test red.

## S-31 A produced disqualification/2 record, published — kind: implement — epic E1 (amendment 2026-12-16-routing-approved-build-2; interim, not protected)

Requirements: R-14, R-15. Normative design: `plan/amendments/2026-12-16-routing-approved-build-2.md`, section S-31. Depends on: S-22 merged. Write prefixes: `crates/cli/tests/`, `crates/cli/tests/fixtures/`.
Steps: 1. Write the integration test driving the shipped binary (it fails while the fixture is absent). 2. Publish the produced line as the fixture. 3. Add the byte, family, held_out, record_sha256, disqualification_id and round-trip assertions.
Checks: the root workspace gates exit 0; `git diff <base> -- crates/core crates/worker registry` empty; no comment line added in first-party code; `charter check --strict` exit 0; `gitleaks protect --staged --redact` exit 0; the CI run on the frozen head succeeds.
Rollback: revert the merge commit on main.

## V-31 Verify the produced disqualification/2 record — kind: verify — verifies S-31

QA (different family, model and reasoning level from the author) reruns the S-31 checks on the frozen tip, recomputes `record_sha256` and `disqualification_id` of the fixture by its own means, and applies mutants: (a) change one byte of the fixture (the byte test fails); (b) change `family` to `s31` in the test's scenario (the family test fails); (c) drop `held_out` from the produced record in a scratch copy of the core (the held_out test fails); (d) compute the id over unsorted evidence in the test's own recomputation (the id test fails).

## S-25 Stage 0, the tier-drop gate, and the route object — kind: implement — epics E1 E2 (amendments 2026-12-16-routing-agent-proposed, 2026-12-16-routing-approved-build-2; interim, not protected)

Requirements: R-61, R-62 (provisional); amends R-16 and R-21. Normative design: `plan/amendments/2026-12-16-routing-agent-proposed.md`, section S-25, with the correction M1 and the Build 2 mapping in `plan/amendments/2026-12-16-routing-approved-build-2.md` (the added test `flash_is_never_assigned_without_both_pre_llm_proofs`). Depends on: V-24 accepted and S-24 merged; S-22 merged. Write prefixes: as the normative section states.
Steps and checks: as the normative section states, plus the added test. Stage 0 reads decision-evidence/1 only in S-35, not here.
Rollback: revert the merge commit on main.

## V-25 Verify Stage 0 and the route object — kind: verify — verifies S-25

QA (different family, model and reasoning level from the author) reruns the S-25 checks on the frozen tip, recomputes `inputs_sha256` and `record_sha256` for one record by hand, runs `tier-drop route` for the classify, generate and invoice tasks, and applies the normative section's mutants (a) to (i), plus (j) let a `flash` route through with `specialized_slm_exclusion` null (`flash_is_never_assigned_without_both_pre_llm_proofs`).

## S-36 Re-pin the model-atlas export to 2026.12.16-2 — kind: implement — epic E2 (model-atlas re-pin request 2026-12-16, after local-1 and local-2 landed together; interim, not protected)

Requirements: R-25. Depends on: S-31 merged (main). Write prefixes: `crates/cli/src/atlas.rs`, `crates/cli/tests/atlas_export.rs`, `crates/cli/tests/fixtures/`, `registry/registry.example.json` (the `atlas_ref` export versions only), and any existing test that names the old export version.
Steps: 1. Vendor model-atlas `exports/model-atlas.export-2026.12.16-2.json` (model-atlas main 712cce7, producing commit 31f2b7f, PINS.tsv current row) byte for byte as `crates/cli/tests/fixtures/model-atlas-export-2026.12.16-2.json`, replace the pinned sha256 (10e8b0bafd5facdf51643e9eee84f6e57e8475d22592bddbf872028e20650f40) and version, and remove the 2026.11.17-7 fixture in the same commit with `git rm` (2026.12.16-1 was an intermediate pin and is skipped). 2. Tests first: fifteen cards resolve with no `atlas_fact_missing`; a local route joins exactly (`route.provider == "provider." + deployment id` and `provider_model_id == wire id`; `artifacts[].id` is never a join key); a record the export marks stale reads as stale; the example registry's `atlas_ref` values name `@2026.12.16-2`. Every S-20 test is kept, with expectations moved only where this export's facts differ, each named in the commit message. 3. Change `atlas.rs` only if a test requires it. Money in this export is still float and converts at the boundary as S-23 does.
Checks: the root workspace gates exit 0; `cargo test -p tier-drop-cli --test atlas_export` exit 0; `git diff <base> -- crates/core crates/worker` empty; no comment line added in first-party code; `charter check --strict` exit 0; `gitleaks protect --staged --redact` exit 0; the CI run on the frozen head succeeds.
Rollback: revert the merge commit on main. After landing, the PM sends PM-MODEL-ATLAS the consumer commit sha and date for its CONSUMERS.tsv row.

## V-36 Verify the re-pin to 2026.12.16-2 — kind: verify — verifies S-36

QA (different family, model and reasoning level from the author) reruns the S-36 checks on the frozen tip, confirms the fixture bytes equal model-atlas's file at its PINS.tsv current row, and applies mutants: (a) edit one byte of the fixture (the sha test fails); (b) remove one of the seven new cards from the expected list (the card test fails); (c) join a local route through `artifacts[].id` instead of the wire id (the join test fails); (d) read a stale record as fresh (the stale test fails).

## S-35 Stage 0 reads decision-evidence/1 — kind: implement — epic E1 (amendment 2026-12-16-routing-approved-build-2; interim, not protected)

Requirements: R-62 (provisional). Normative design: `plan/amendments/2026-12-16-routing-approved-build-2.md`, section S-35; the record is `mister-clean.decision-evidence/1`, declared and validated at mister-clean c79bc68 (AGREED text r6). Depends on: S-25 merged. Write prefixes: `crates/core/src/decision_evidence.rs` (new), `crates/core/src/route.rs`, `crates/core/src/policy.rs`, `crates/core/src/lib.rs` (module registration and schema names only), `crates/core/tests/`, `crates/cli/src/main.rs` (the `route` subcommand's arguments only), `crates/cli/tests/`, `crates/cli/tests/fixtures/`, `registry/policy.default.json`, `skill/references/routing-record.md` (one section).
Design decided here:
- Input: `tier-drop route --decision-evidence <file.jsonl>` (optional). The CLI reads only `record: "aggregate"` lines, refuses any `schema_version` other than `mister-clean.decision-evidence/1` (naming it and the accepted one), and parses the fields it uses strictly; the harness runs mister-clean's validator before (the engine never does). The engine takes the parsed aggregates as a typed argument.
- Join: an aggregate speaks for a registry model only when `group.identity.route.provider_id` equals the model's `deployment_id` and the card in `group.identity.model` (`model-atlas:<card>@<version>`) equals the card of the model's `atlas_ref`, versions ignored. A test provider (for example `omlx-mbp-test`) therefore never qualifies a fleet deployment (`omlx-mbp`).
- Which question speaks for which family: policy field `decision_evidence.question_for_family` (a map from task family to `question_id`), in the next policy version `tier-drop.policy/3`; `/1` and `/2` read with an empty map.
- Counting: only aggregates with `group.split == "sealed_holdout"`, `group.scoring == "trained_head"`, and no `simulated` count in `population`. A `system_one` model is qualified for the family when its counting aggregate has `wilson_95` lower bound at or above `decision_evidence.min_accuracy_lower` (constant `S1_MIN_ACCURACY_LOWER_GUESS`, default "0.8") and `coverage` at or above `decision_evidence.min_coverage` (`S1_MIN_COVERAGE_GUESS`, default "0.9"), compared as decimals, never floats. `brier`, `log_loss` and `ece` are cited, never thresholded. `option_scoring` aggregates are reported beside the route and never qualify.
- Effect on Stage 0: with evidence supplied, a `system_one` decision model that is not qualified is left out of the route's candidates, and when no `system_one` candidate is left the tier is excluded with reason `decision_evidence_not_qualified` and a detail naming each model's lower bound, coverage and the thresholds (or `no_counting_aggregate`). With no evidence supplied: behaviour is unchanged when `decision_evidence.required` is false (the default, a named guess for the owner), and the tier is excluded with `decision_evidence_missing` when it is true. Deterministic tools are never affected.
- Record: `tier-drop.route_record/2` adds `decision_evidence` (each considered aggregate: model id, question_id, split, scoring, wilson_95, coverage, qualified, and why not) and `inputs.decision_evidence_sha256` (sha256 of the file bytes, or null); readers accept `/1` and `/2`.
Steps: 1. Vendor mister-clean `src/decision-evidence.fixtures/valid-1.jsonl` at c79bc68 byte for byte as `crates/cli/tests/fixtures/decision-evidence-valid-1.jsonl` (sha256 1d6b7467c1b446fe51b2e71039580e4e60d2c2cf65c672407cd3764ffb07b38c) with a test pinning its sha256. 2. Tests first: `option_scoring_never_qualifies`; `low_coverage_never_qualifies` (high `wilson_95`, coverage below the floor); `training_split_never_counts`; `simulated_never_counts`; `newer_decision_evidence_version_is_refused`; `test_provider_never_qualifies_a_fleet_deployment` (the vendored fixture against the example registry); `qualified_trained_head_keeps_the_model`; `unqualified_system_one_is_excluded_with_its_numbers`; `evidence_absent_and_not_required_changes_nothing` (every existing route test passes unmodified); `evidence_required_and_absent_excludes_system_one`; `decimal_comparison_is_exact_at_the_threshold`; `policy_v2_reads_with_an_empty_question_map`; `route_record_v1_still_reads`. 3. Implement. 4. Document the field once in `skill/references/routing-record.md`.
Checks: the root workspace gates; the wasm build of `tier-drop-core`; the purity grep empty; the Worker gates with the Worker unchanged; `git diff <base> -- crates/core/src/decision.rs crates/core/src/adjacent.rs crates/core/src/plan.rs crates/worker` empty; no comment line added in first-party code; `charter check --strict`; `gitleaks protect --staged --redact`; the CI run on the frozen head succeeds.
Rollback: revert the merge commit on main.

## V-35 Verify Stage 0 reads decision-evidence/1 — kind: verify — verifies S-35

QA (different family, model and reasoning level from the author) reruns the S-35 checks on the frozen tip, recomputes one aggregate's qualification by hand from its `wilson_95` and `coverage`, and applies mutants: (a) let an `option_scoring` aggregate qualify; (b) drop the coverage floor; (c) count a `test` split aggregate; (d) count an aggregate with `simulated` population; (e) join on card alone, ignoring `provider_id` (the test-provider test fails); (f) compare thresholds as f64 with a value that differs at the eighth decimal (the exact-threshold test fails); (g) treat absent evidence as qualified when `required` is true.

## S-32 Trusted UTC and evidence freshness — kind: implement — epics E1 E2 (amendment 2026-12-16-routing-approved-build-2; interim, not protected)

Requirements: none named (provisional R-60 to R-66 family). Normative design: `plan/amendments/2026-12-16-routing-approved-build-2.md`, section S-32. Depends on: S-35 merged. Write prefixes: `crates/core/src/`, `crates/core/tests/`, `crates/cli/src/`, `crates/cli/tests/`, `crates/cli/tests/fixtures/`, `crates/worker/src/`, `registry/policy.default.json`, `skill/references/registry.md` and `skill/references/routing-record.md` (one section each).
Design decided here, beyond the normative section:
- `UtcInstant` lives in the core, parses only RFC 3339 UTC with `Z`, and has no constructor that reads a clock; the CLI builds it from its clock at each command, the Worker from the request's runtime time, tests from literals. `plan_next`, `adjacent`, `decide` and `route` each take it; no default.
- Route facts reach the core as typed values: the CLI's atlas reader resolves a registry/3 model's `atlas_route` against the pinned export (model-atlas 2026.12.16-2) and passes `{model_id, route_id, last_verified, freshness_days}`; the exact local-route join of S-36 (provider id plus wire id) moves from the S-36 test into the reader (S-36 obligation), and the reader parses `provider` and `provider_model_id`.
- Drift canary: `tier-drop route --canary-status <file.json>` reads the JSON output of mister-clean's `canary status --ledger <file> --json` (mister-clean 2f725e6, policy schema `mister-clean.canary-policy/1`), produced by the harness, never by the CLI. Each quarantined route is listed in the route record with its reason, never dropped silently. A missing or unreadable file named on the command line is refused naming the path; the canary's exit codes (0 ok, 1 quarantined, 2 broken or empty ledger) are the harness's to act on.
- The decision record and the route record list stale, unknown and quarantined routes; the route record moves to its next version and readers accept every older one.
- V-24 D1 (presence check): an explicit `"kind"` on a `/1` or `/2` registry is refused even when its value is `model`.
- V-35 D1: when Stage 0 evidence excludes system_one and every later tier is disqualified, `route` refuses with `ladder_exhausted` (plan.rs may change for this only).
Steps: 1. Tests first: every test the normative section names, plus `local_route_join_lives_in_the_reader`, `quarantined_route_is_listed_never_dropped`, `canary_status_file_missing_is_refused`, `explicit_kind_model_on_v2_is_refused`, `older_route_records_still_read`. 2. Implement. 3. Document `atlas_route` in `skill/references/registry.md` and the new record fields in `skill/references/routing-record.md`.
Checks: the root workspace gates; the wasm build of `tier-drop-core`; the purity grep empty; the Worker gates; no comment line added in first-party code; `charter check --strict`; `gitleaks protect --staged --redact`; the CI run on the frozen head succeeds.
Rollback: revert the merge commit on main.

## V-32 Verify trusted UTC and evidence freshness — kind: verify — verifies S-32

As the amendment's section "V-32 to V-35" states: QA (different family, model and reasoning level from the author) reruns every S-32 check on the frozen tip, recomputes one stale route by hand from its `last_verified`, `freshness_days` and the injected `now`, and applies the DONE list's mutants.

## S-34 Docs and cost rows — kind: implement — epic E5 (amendment 2026-12-16-routing-approved-build-2; interim, not protected)

Requirements: none. Normative design: `plan/amendments/2026-12-16-routing-approved-build-2.md`, section S-34. Depends on: S-25 merged. Write prefixes: `skill/SKILL.md`, `README.md`, `adapters/dsh/`, `charter/COST.jsonl`, and, for deleting false comment lines only, `crates/core/src/lib.rs` (its module doc) and `crates/cli/tests/atlas_export.rs`.
Steps: 1. SKILL.md and README.md state what the code does today: the held-out pass-rate rule with `split` and the Wilson upper bound (S-22), the policy's `threshold_basis` and `confidence`, the money fields `cost_micro_usd` and `cost_basis` and unpriced-after-priced (S-23), `ledger verify` over seven ledger files including routes.jsonl (S-25), and the route command in one place (S-25 already added a section to SKILL.md; do not duplicate it). The README walkthrough keeps passing (`walkthrough_from_readme_runs_end_to_end`). 2. The dsh test fixture uses `cost_micro_usd`; `pnpm check` in adapters/dsh stays green. 3. Delete the false comment lines: crates/core/src/lib.rs's module doc that says timestamps reach the engine as plain strings (S-32 injects `UtcInstant`), and atlas_export.rs's comments that say deepseek-v4-flash has no route (V-36 D1). Add no comment. 4. Cost rows with `charter cost add` for s20, s21, s22, s23, s24, s25, s31, s35 and s36, one per seat, summed from the seat session logs kept in the private evidence root (sessions/), each with its source and the log's sha256; a seat whose log is not kept, and s10 and s14 (their seats' logs are not in the evidence root), get an unmeasured row with the reason. Never write 0 for unknown.
Checks: the root workspace gates; `pnpm check` in adapters/dsh; `charter check --strict` with no cost-row warning for the listed slices; no comment line added in first-party code; `gitleaks protect --staged --redact`; the CI run on the frozen head succeeds.
Rollback: revert the merge commit on main.

## V-34 Verify docs and cost rows — kind: verify — verifies S-34

As the amendment's section "V-32 to V-35" states: QA (different family, model and reasoning level from the author) reruns every S-34 check on the frozen tip, recomputes one cost row by hand from its session log, and applies the DONE list's mutants.

## S-26 Stage 1, the pre-dispatch extreme filter — kind: implement — epic E2 (amendments 2026-12-16-routing-agent-proposed, 2026-12-16-routing-approved-build-2; interim, not protected)

Requirements: R-63 (provisional). Normative design: `plan/amendments/2026-12-16-routing-agent-proposed.md`, section S-26, with these version moves because S-32 and S-35 landed first: the route record S-26 writes is the next version after `tier-drop.route_record/3` (that is `/4`), its readers accept `/1` to `/4`; the policy `route` block lands in the next version after `tier-drop.policy/4` (that is `/5`), and `/1` to `/4` read with the default; `tier-drop.route_inputs/1` is new and the CLI's schema list grows by one; `route` keeps taking the injected `now`. Depends on: S-32 merged. Write prefixes: as the normative section states, plus `crates/core/src/route.rs` callers in `crates/cli/src/main.rs` (the `route` flags only) and `crates/cli/tests/`.
Also (V-32 ND1): a CLI test that fails when the disqualification expiry is compared as text instead of as an instant (a fractional-second `expires_at`).
Steps and checks: as the normative section states, plus `git diff <base> -- crates/core/src/plan.rs crates/core/src/decision.rs crates/core/src/adjacent.rs` empty.
Rollback: revert the merge commit on main.

## V-26 Verify Stage 1 — kind: verify — verifies S-26

QA (different family, model and reasoning level from the author) reruns the S-26 checks on the frozen tip and applies the normative section's mutants (a) to (h), plus (i) compare the disqualification expiry as text (the ND1 test fails).
