# Amendment 2026-12-15: money as integer micro-USD; unpriced is null, never zero

Status: ordered by the owner on 2026-12-15 (relayed by the llm-serve PM; the shared language across model-atlas, mister-clean, llm-serve and this repository). Binds slice S-23 / V-23.

## Need

Money here is an `f64` in four places: the registry's per-Mtok tariff (`Cost`), an attempt's `cost_usd`, and two `cost_usd` fields in the decision record. A float cannot state an exact amount, and a local run records `0.0`, which reads as free and ranks first, when the truth is that nobody priced it.

## Rules

- Money is an integer count of micro-USD (`u64`, 1 USD = 1,000,000). A per-Mtok tariff is micro-USD per million tokens (0.435 USD/Mtok = 435000). No money field is a float.
- Unpriced is `null`, a distinct state, never `0`. Zero means priced at zero (a free route), which a source must state.
- An attempt may carry `cost_basis`, a closed type: `tariff` (cost computed from a stated tariff) or `wall_time` with `wall_time_ms` (a local run, unpriced, whose cost can later be derived from machine time). A local run records `cost_micro_usd: null` with `cost_basis: wall_time`.
- Ranking: within a quality band, priced entries order by cost as before; an unpriced entry is not cheaper than any priced entry: it orders after them, by latency, and the decision record lists it as unpriced. `prefer_local` keeps its existing effect where it applies today.
- Versions. Persisted records already written are never edited. An attempt becomes `tier-drop.attempt/2` (`cost_micro_usd`, optional `cost_basis`); `/1` lines still parse, their float converted to micro-USD rounded half to even, and a `/1` cost of exactly `0.0` on a local deployment read as unpriced. The decision record becomes the next version of its schema with `cost_micro_usd` fields; earlier records still parse. The registry: `/2` is not yet released, so its `Cost` changes in place to optional micro-USD integers; a `/1` registry's float costs convert on read the same way.
- `cost_band` and `quality_band` are ratios, not money, and stay as they are.
