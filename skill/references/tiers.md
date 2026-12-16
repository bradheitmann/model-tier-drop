# Tiers

A tier is a compute category. It says what kind of model the work runs on, not which model. Which models belong to a tier is configuration data in the registry (`references/registry.md`). The model names on this page are indicative as of 2026-10-19; they are examples of the category, not instructions to use them.

## The ladder

`Tier` values and their ordinals:

| `Tier` value | Ordinal | Default ladder position |
|---|---|---|
| `system_one` | 1 | first |
| `specialised` | 2 | second |
| `cheap_generalist` | 3 | third |
| `frontier` | 4 | fourth |
| `tailored` | 5 | bound and `policy.tailored_first` true: first; bound and `tailored_first` false: last, as a real tier; unbound: not on the ladder (a trailing skipped entry) |

`ladder(task)` starts from `[system_one, specialised, cheap_generalist, frontier]`. When the registry has a `tailored` model whose `families` include the task's family and `policy.tailored_first` is true, `tailored` is placed at the front. When a tailored model is bound but `tailored_first` is false, `tailored` is appended at the end as a real tier, tried after `frontier` like any other. When no tailored model is bound to the family, `tailored` is not on the ladder; plans and decisions report it as a trailing `skipped` entry with `no_provisioned_candidates`.

## Trial order inside a tier

`tier-drop plan` orders the untried singles of a tier by these keys, in turn:

1. open-weight models before closed-weight models, when `policy.prefer_open_weight` is true (default);
2. models on `local` deployments before `remote`, when `policy.prefer_local` is true (default);
3. cost ascending (input plus output price per million tokens);
4. reasoning-level order as listed in the registry.

This carries the tier text into the plan: open-weight first in `frontier`, your own equipment preferred in `cheap_generalist`. Panels and composition helpers are chosen by cost alone (see `references/composition.md`).

The task moves along the ladder one tier at a time. It leaves a tier only when a disqualification for that tier and the task's family is in force, or when `tier-drop plan` skips the tier for a structural reason.

## Next tier up

Compositions use a helper (judge, auditor or finisher) from the next tier up. This is a fixed order, independent of where `tailored` sits on the task's ladder:

| Tier under test | Next tier up |
|---|---|
| `system_one` | `specialised` |
| `specialised` | `cheap_generalist` |
| `cheap_generalist` | `frontier` |
| `tailored` | `frontier` |
| `frontier` | none, so no compositions |

The helper is the cheapest model of that tier that passes the QoS gate and serves the task's family.

## Tier 1: `system_one`

What it is for: decision-shaped work. The tier accepts only the decision shapes `classify`, `choose`, `route` and `yes_no`, and a tier-1 model must list its shapes explicitly. Output is a label, a choice among fixed options, a route or a yes/no answer.

Indicative models as of 2026-10-19: Jev, Laya and similar decision models.

What disqualifies it: attempts on the family that fail the floors, for example a classifier whose `accuracy` on held-out items stays below the floor once every candidate has been tried on held-out items and, over at least `policy.disqualify.min_attempts` held-out attempts, the upper bound of the pass rate's Wilson interval is at or below `policy.disqualify.max_pass_rate` (`references/eval-harness.md`).

Structural skip: `shape_mismatch` for any task whose `shape` is not a decision shape. A `generate`, `extract` or `summarise` task never starts at tier 1; `tier-drop plan` reports the skip with its detail, and no attempts are needed.

## Tier 2: `specialised`

What it is for: small, fast models trained for exactly the job, such as document layout parsing, OCR, or compressing text to a target length.

Indicative models as of 2026-10-19: ScaleDown models, Docling, Qwen OCR models.

A tier-2 model must list the families it serves (`families` non-empty). It is a candidate only for those families.

What disqualifies it: floor failures on evidence, as for every tier. A layout parser whose `completeness` on tables falls below the floor is a typical case.

Structural skip: `no_provisioned_candidates` when no tier-2 model is bound to the task's family or serves its shape.

## Tier 3: `cheap_generalist`

What it is for: generalists that are inexpensive and close to the frontier on the job. Prefer deployments on your own hardware (`locality: "local"`); with `policy.prefer_local` true, the plan tries local models before remote ones. Generalists usually list `shapes: []`, which means any shape.

Indicative models as of 2026-10-19: DeepSeek 4.1 Flash, Qwen 3.8 27B, GLM-5.3-flash.

What disqualifies it: floor failures on evidence across every provisioned model and reasoning level, and then across the compositions the plan offers (panel with a `frontier` judge, cascade with a `frontier` auditor, draft with a `frontier` finisher).

Structural skips: `no_provisioned_candidates`, or `no_qos_qualified_candidates` when every deployment is removed by the QoS gate.

## Tier 4: `frontier`

What it is for: work the cheaper tiers cannot do. Try the best open-weight models first, then closed models: with `policy.prefer_open_weight` true, the plan offers every open-weight single before any closed one. Within each group, local comes before remote and then cost decides, so set `open_weight` and the registry costs accurately.

Indicative models as of 2026-10-19: GLM-5.3, Qwen 3.8 Max, Mistral 4, Kimi K3 (open weight), then Opus 5.5 and GPT-6.1-Sol.

What disqualifies it: floor failures across every single. There is no next tier up, so the tier has no compositions. When tier 4 is disqualified and no bound tailored model remains, the plan is `exhausted` and the decision's `winner` is null.

Structural skips: as tier 3. A task with `send_remote: false` loses every remote deployment at the QoS gate; if only remote frontier models are provisioned, the tier is skipped with `no_qos_qualified_candidates`, and the detail names `rights_forbid_remote` as the cause.

## Tier 5: `tailored`

What it is for: a model you fine-tuned, pruned (for example with REAP), trained with reinforcement learning, or otherwise modified for one high-volume family that tiers 1 to 4 already satisfy. It exists to do that family's work more cheaply or faster.

No model names are indicative for this tier; each tailored model is your own artefact, named in your registry.

A tier-5 model must list its `families`. It is a candidate only for them. `references/dataset.md` describes when a family is worth a tailored model.

What disqualifies it: the same evidence rule. A tailored model that drifts below the floors on new held-out items is disqualified, and the ladder continues at tier 1 (or, when `tailored` was last, the plan is `exhausted`). Its compositions use a `frontier` helper.

## Plan skip reasons

| Reason | When `tier-drop plan` reports it |
|---|---|
| `disqualified` | an in-force `Disqualification` exists for the family and tier |
| `shape_mismatch` | tier 1 and a non-decision task shape |
| `no_provisioned_candidates` | no model in the tier serves the family and shape (always the case for tier 2 or tier 5 with no bound model) |
| `no_qos_qualified_candidates` | every model in the tier is removed by the QoS gate; the detail gives the causes, including `rights_forbid_remote` when `send_remote` is false |

Structural skips are reported in the plan and in the decision's `tiers[]`. They are never written as `Disqualification` records. Disqualification records carry the evidence reasons `floors_not_met` (appended by `attempt record`) and `operator` (appended by `tier-drop disqualify`); these are what normally move a task up the ladder.
