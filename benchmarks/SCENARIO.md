# `cambist` v1.0.0 Pre-Registered Benchmark Scenarios (`benchmarks/SCENARIO.md`)

**Status:** LOCKED BEFORE BENCHMARK IMPLEMENTATION OR EXECUTION.
**Generator:** Pure SplitMix64 (`cambist::scalepan::SplitMix64` and `u01`), zero ambient entropy.
**Scale:** `--episodes 100000 --seeds 100` (100 deterministic seeds `1..=100`, 1,000 episodes per seed = 100,000 episodes per sweep cell where applicable).

## Common Paired Pass / Tie / Loss Rule

For every mechanism vs. baseline comparison across the `S = 100` seeds:
- Compute paired per-seed deltas `delta_s = mechanism_metric_s - baseline_metric_s` (oriented `+` = mechanism improves desired welfare/accuracy or negative `-` where lower sample count / lower error is desired).
- Report mean delta, median delta, IQR, `[min, max]` seed range, and fraction of seeds won.
- If the mechanism loses (`< 0` on welfare or `> 0` on cost/error) on `>= 20%` of seeds or its mean delta falls within `+/- 0.25%` of zero, classify the regime honestly as a **tie** (or **loss** if negative overall); never hide ties or losses.

## Sweep 1: `vcg_shirking_phase` (`vickrey`)
- **Mechanisms:** `ScoreAuction` + slashable verification escrow (`vickrey`) vs. Naive First-Score (no audit/bond) vs. Honest-Regime Strong First-Score (`0%` shirking baseline).
- **Grid:** Strategic shirking rate in `[0.00, 0.10, 0.25, 0.50, 0.75, 1.00]`, 100 seeds x 1,000 episodes per cell (600,000 auction episodes total).
- **Additional Check:** 10,000 randomized bid/quality profiles verifying max unilateral misreport gain `<= 1e-12`.
- **Pre-registered Hypothesis:** At `0.00` shirking, VCG + audit escrow loses slightly due to verification/second-score cost; above the honesty breakdown threshold (`>= 0.25`), escrow slashing restores net buyer surplus while naive first-score collapses.

## Sweep 2: `pigou_surge_phase` (`pigou`)
- **Mechanisms:** `CongestionController` (`pigou`) vs. Value-Sorted Greedy Admission (strong baseline) vs. Drop-Overflow FIFO vs. Naive Unthrottled Retry.
- **Grid:** M/M/1 arrival load factor `lambda / mu` in `[0.60, 0.90, 1.20, 1.50, 2.00]`, 100 seeds x 1,000 epochs per cell.
- **Pre-registered Hypothesis:** Pigou eliminates 429 overload (`0` capacity breaches) vs. naive retry collapse, while any local capacity check also achieves `0` breaches and value-sorted greedy remains competitive on static static-price value welfare.

## Sweep 3: `wald_stopping_phase` (`wald`)
- **Mechanisms:** `EProcess` (ONS betting + reverse futility stop), Reject-only `EProcess`, Classic Reject-Only SPRT (`p1 = 0.30`), 10-Look Bonferroni Group Sequential, and Naive Peeking Z-Test.
- **Grid:** True failure rate `p` in `[0.05, 0.10, 0.15, 0.20, 0.30, 0.45]` at `p0 = 0.15`, `alpha = 0.05`, `max_n = 200`, 100 seeds x 200 streams per cell (120,000 sequential eval streams total).
- **Pre-registered Hypothesis:** At `p = 0.15` (boundary null), Naive Peeking Z inflates Type-I error (`> 20%`), while E-Process, SPRT, and 10-look Bonferroni all stay `<= 5%`. On fixed-`p1` rejection, classic SPRT wins sample count; adaptive `EProcess` handles unknown alternatives with zero peeking inflation.

## Sweep 4: `kantor_overlap_phase` (`kantor`)
- **Mechanisms:** `ContextCompiler` with dedup/cache/closure (`kantor`) vs. Value-Per-Token Greedy (with and without overlap penalties).
- **Grid:** Pairwise cluster redundancy overlap in `[0.00, 0.15, 0.30, 0.45, 0.60]`, 100 seeds x 1,000 episodes per cell.
- **Pre-registered Hypothesis:** At `0.00` overlap (independent chunks), `ContextCompiler` ties greedy; as overlap rises (`>= 0.30`), shadow-priced deduplication pulls ahead cleanly.

## Sweep 5: `weitzman_frontier_phase` (`weitzman`)
- **Mechanisms:** `PandoraScheduler` (Weitzman reservation index) vs. Cheapest-First (strong baseline) vs. Highest-Expected-Value-First.
- **Grid:** Four box heterogeneity regimes: `homogeneous`, `cost_skew`, `variance_skew`, `mixed_high_spread`, 100 seeds x 1,000 episodes per regime (400,000 episodes).
- **Pre-registered Hypothesis:** Ties or trails insignificantly on near-homogeneous / cost-aligned boxes against Cheapest-First; outperforms only under strong variance + cost dispersion (`mixed_high_spread`).

## Sweep 6: `deror_locks_phase` (`deror`)
- **Mechanisms:** `Clearinghouse` Walrasian + Karma matching (`deror`) vs. Plain Priority Queue (strong baseline) vs. Advance-Locked Walrasian.
- **Grid:** Advance-lock reservation ratio in `[0.00, 0.10, 0.25, 0.40]`, 100 seeds x 500 matching rounds per cell.
- **Pre-registered Hypothesis:** At `0.00` advance locks, Walrasian matching achieves near-100% fill and beats FIFO/priority queue on allocative welfare; advance locking degrades fill rate cleanly as lock fraction rises.

## Amendment 1: Steady-State Deror + Sweeps 7-11 (Full 11-Mechanism Coverage)

**Locked BEFORE adding Sweeps 7-11 or `deror` steady-state execution to `crates/cambist-bench`.**
All runs continue on the exact `SplitMix64` schedule (`100` seeds `1..=100`, `--episodes 100000`) with zero post-hoc tuning.

### Sweep 6b: `deror_steady_locks_phase` (`deror`)
- **Mechanisms:** Closed-loop `Clearinghouse::match_walrasian` with periodic yield credit (`+2.0` per round for non-winning yielders) and periodic Jubilee reset every 25 rounds (`JubileeMode::ResetToBaseline`), vs. Plain Priority Queue across advance-lock ratios `[0.00, 0.10, 0.25, 0.40]`. Kept strictly separate from Sweep 6 unreplenished `2%` demurrage arm.

### Sweep 7: `chow_ladder_phase` (`chow`)
- **Mechanisms:** `LadderPolicy::decide_cascade` / `decide` vs. Unconditional `judge_panel` (`llm_judge` on every item) vs. `verify_all` (`human_review` on every item).
- **Grid:** Fraud rates in `[0.04, 0.12, 0.25]` across 100 seeds x 1,000 items/seed.

### Sweep 8: `brierbook_judges_phase` (`brierbook`)
- **Mechanisms:** `Market` (no oracle judge, correlation-penalized pooling) vs. `follow_the_leader` (most accurate past judge) vs. Unweighted average across `[0, 2, 4]` correlated clone judges.
- **Grid:** 100 seeds x 250 settled markets per seed (`eval_events = 25,000` per clone cell).

### Sweep 9: `walras_budget_phase` (`walras`)
- **Mechanisms:** `FisherMarket::clear_ces` / `clear_leontief` vs. Proportional Split allocation across CES substitution `rho` in `[0.5, 0.0, -2.0]`.
- **Invariants verified:** `walras_law_residual <= 1e-9` and `envy_free == true` across all equilibrium clears.

### Sweep 10: `harsanyi_dag_phase` (`harsanyi`)
- **Mechanisms:** `AttributionEngine` Shapley DAG pruning vs. `prune_once_reuse` (profile once then reuse) vs. Unpruned DAG across `[0, 1, 2]` deadweight steps, reporting both pure execution welfare and net welfare including `2^n` profiling runs.

### Sweep 11: `kamenica_channel_phase` (`kamenica`)
- **Mechanisms:** `InattentionCompiler` rational-inattention channel vs. Regime-Aligned `fixed_4bucket` telemetry vs. Uncompressed raw signal across `info_cost_per_nat` in `[0.5, 2.0, 4.5]`, plus `solve_binary_persuasion` approval delta under trusting vs. skeptical receivers.
