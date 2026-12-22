<div align="center">

![cambist - Agent Economics and Mechanism Design Suite](https://raw.githubusercontent.com/david-engelmann/cambist/main/assets/banner.jpg)

# cambist

**Unified agent-economics and mechanism-design suite for Rust (`edition = "2024"`), Python (`PyO3 0.30.1` ABI3), and WebAssembly**

[![CI](https://github.com/david-engelmann/cambist/actions/workflows/ci.yml/badge.svg)](https://github.com/david-engelmann/cambist/actions/workflows/ci.yml)
[![Playground](https://img.shields.io/badge/wasm-playground-10B981?style=flat-square&logo=webassembly&logoColor=white)](https://david-engelmann.github.io/cambist)
[![crates.io](https://img.shields.io/crates/v/cambist?style=flat-square&color=F59E0B)](https://crates.io/crates/cambist)
[![docs.rs](https://img.shields.io/docsrs/cambist?style=flat-square)](https://docs.rs/cambist)
[![PyPI](https://img.shields.io/pypi/v/cambist?style=flat-square&color=3776AB)](https://pypi.org/project/cambist/)
[![Python 3.10+](https://img.shields.io/badge/python-3.10%2B%20(abi3)-3776AB?style=flat-square&logo=python&logoColor=white)](https://github.com/david-engelmann/cambist/blob/main/crates/cambist-py/pyproject.toml)
[![unsafe forbidden](https://img.shields.io/badge/unsafe-forbidden-10B981?style=flat-square&logo=rust)](https://github.com/david-engelmann/cambist/blob/main/CONTRACT.md)
[![License: MIT](https://img.shields.io/badge/license-MIT-F59E0B?style=flat-square)](https://github.com/david-engelmann/cambist/blob/main/LICENSE)

[**Playground**](https://david-engelmann.github.io/cambist) | [**Empirical Report (`scalepan`)**](https://david-engelmann.github.io/scalepan/) | [**Did It Work?**](#did-it-actually-work) | [**Quickstart**](#30-second-quickstart) | [**Architecture Docs**](https://github.com/david-engelmann/cambist/blob/main/docs/README.md) | [**Modules**](#feature-flags--modules)

</div>

---

## One Distribution, Eleven Mechanisms + Pre-Registered CRN Harness

`cambist` packages the 11 modular Agent Economics Rust crates (`vickrey`, `pigou`, `walras`, `harsanyi`, `wald`, `chow`, `weitzman`, `kantor`, `brierbook`, `kamenica`, `deror`), the embedded deterministic `scalepan` CRN/statistics core, and the composed 6-stage `ClearingFloor` pipeline into:

- **Rust:** `cargo add cambist` (all 13 feature flags enabled by default)
- **Python 3.10+ (`abi3`):** `pip install cambist` (`import cambist.vickrey`, `cambist.wald`, ..., `cambist.ClearingFloor`)
- **WebAssembly Playground:** Live interactive simulator at [david-engelmann.github.io/cambist](https://david-engelmann.github.io/cambist) (supports `?embed=1` for `panegrid` embedding)

## Did It Actually Work?

**Honesty is the product.** Per [`CONTRACT.md`](https://github.com/david-engelmann/cambist/blob/main/CONTRACT.md) and [`benchmarks/SCENARIO.md`](https://github.com/david-engelmann/cambist/blob/main/benchmarks/SCENARIO.md), `cambist-bench` evaluates every mechanism across **100,000 episodes per sweep cell (100 deterministic `SplitMix64` seeds x 1,000 episodes)** against both naive baselines and the **strongest simple engineering heuristics**. Ties and losses are reported as prominently as wins:

![cambist 100k-episode CRN scorecard vs strong baselines](https://raw.githubusercontent.com/david-engelmann/cambist/main/assets/money-shot.svg)

| Suite / Regime (100 seeds, 100k eps/cell) | Strongest Simple Baseline | Mechanism vs Baseline | Mean Margin (100 seeds) | Verdict |
| :--- | :--- | :--- | :--- | :--- |
| **`vickrey`** (0% vs 100% shirking) | Honest / Unbonded First-Score | `60.28` vs `69.26` (0%); `48.46` vs `47.27` (100%) | `-8.971` (`0%` wins) -> `+1.195` (`100%` wins); regret `0.0` | **Loss** at 0% shirk, **Win** at 100% shirk |
| **`pigou`** (1.50x M/M/1 surge) | Value-Sorted Greedy / Naive Retry | `57.16` vs `67.50` greedy / `13.60` retry | `-10.340` greedy / `+43.552` retry (`0` 429s) | **Loss** vs greedy, **Win** vs retry |
| **`wald`** (`p0 = 0.15` null) | Classic SPRT / 10-Look Bonf / Naive Z | `0.0279` FP vs `0.4062` Naive Z; `62.31` ONS vs `196.00` Bonf | `-133.69` samples vs Bonf; SPRT wins fixed-`p1` (`44.71` vs `56.21` at `0.30`) | **Win** vs peeking & Bonf, **Loss** vs fixed-`p1` SPRT |
| **`kantor`** (0.00 vs 0.60 overlap) | Value-Per-Token Greedy | `39.9212` vs `39.9212` (0%); `38.1666` vs `36.6785` (60%) | `-0.0000` (tie) -> `+1.4881` (`100%` seed wins) | **Tie** at 0% overlap, **Win** at >=15% |
| **`weitzman`** (homogeneous vs spread) | Cheapest-First | `69.6511` vs `69.6511` (homog); `76.5834` vs `73.5728` (mixed) | `+0.0000` (tie) -> `+3.0106` (`100%` seed wins) | **Tie** (homog), **Win** (skewed/high-spread) |
| **`deror`** (`0%`/`10%`/`25%` locks, steady-state rebate) | Plain Priority Queue | `51.31` (`100%` fill) -> `38.71` (`75.0%` fill) vs `40.45` | `+10.86` (`0%`), `+5.77` (`10%`), `-1.74` (`25%`); unreplenished loses (`37.63` vs `40.47`) | **Win** at <=10% steady locks, **Loss** at >=25% |
| **`chow`** (`0.04`/`0.12`/`0.25` fraud) | Unconditional LLM Panel | `57.44` vs `56.48` (4%); `51.64` vs `49.61` (12%); `42.23` vs `38.73` (25%) | `+0.965` / `+2.030` / `+3.507` (`100%` seed wins) | **Win** across calibrated fraud tiers |
| **`brierbook`** (`0` vs `2` / `4` clones) | Follow-the-Leader (Brier loss, lower better) | `0.0401` vs `0.0414` (0 clones); `0.0474` vs `0.0416` (2 clones) | `+0.0013` (0 clones) -> `-0.0058` / `-0.0106` vs FTL (beats unweighted `0.0869`) | **Win** at 0 clones, **Loss** vs FTL with clones |
| **`walras`** (`rho = 0.5` / `0.0` / `-2.0`) | Budget-Proportional Split NSW | `541.63` vs `340.26` (`0.5`); `343.75` vs `339.30` (`0.0`); `291.15` vs `337.93` (`-2.0`) | `+201.37` (`0.5`) / `+4.45` (`0.0`) / `-46.78` (`-2.0`); residual `<= 5.68e-14` | **Win** for substitutes (`rho >= 0`), **Loss** at `-2.0` |
| **`harsanyi`** (`0`/`1`/`2` deadweight DAG) | Prune-Once Reuse / Unpruned DAG | Exec `69.99`/`64.97`/`60.01` vs unpruned `60.47`/`51.01`; net-of-profiling `-17.982` | `+8.999` execution at 2 deadweight nodes; `-17.982` net of per-episode profiling | **Loss** net of re-profiling (beats unpruned exec) |
| **`kamenica`** (`kappa = 0.5` / `2.0` / `4.5`) | Aligned 4-Bucket Rule / Raw Telemetry | `16.557` vs `16.031` (`0.5`); `15.064` vs `15.060` (`2.0`); `12.713` vs `13.452` (`4.5`) | `+0.5263` (`0.5`), `+0.0036` (`2.0` tie), `-0.7385` (`4.5`); beats raw `12.586` | **Win** (low kappa), **Tie** (`2.0`), **Loss** (`4.5`) |

All 45 sweep cells and raw distributions are inspectable live in the [Playground `100k Scorecard` tab](https://david-engelmann.github.io/cambist) and in [`benchmarks/results/v1.0.0/sweep_100k.json`](https://github.com/david-engelmann/cambist/blob/main/benchmarks/results/v1.0.0/sweep_100k.json). Reproduce byte-identical JSON and SVGs locally at zero cloud cost:

```sh
cargo run --release -p cambist-bench -- --episodes 100000 --seeds 100 --out benchmarks/results/v1.0.0
```

## Contract & Invariants

C-01 through C-04 are verified in [`crates/cambist/tests/contract_invariants.rs`](https://github.com/david-engelmann/cambist/blob/main/crates/cambist/tests/contract_invariants.rs):

- **C-01 (`#![forbid(unsafe_code)]`):** `cambist`, `cambist-bench`, `cambist-wasm`, and all 11 pure Rust crates forbid unsafe code. Only `crates/cambist-py` generates PyO3 FFI glue.
- **C-02 (Uniform Toolchain):** Rust `edition = "2024"` (`resolver = "3"`) and `pyo3 = "0.30.1"` (`abi3-py310`) across the workspace.
- **C-03 (Pre-Registered CRN):** `CONTRACT.md` and `benchmarks/SCENARIO.md` were committed before `cambist-bench`, producing byte-identical SHA-256 artifacts.
- **C-04 (Quantitative Invariants):**
  - `vickrey`: Empirical max unilateral misreport regret = `0.0000` (`<= 1e-12`) across 10,000 random valuations.
  - `wald`: Empirical boundary anytime false-alarm rate at `p0 = 0.15`, `alpha = 0.05` stays `<= alpha + 3*SE` (`2.79%` in 100k sweep).
  - `deror`: Closed-loop rebate karma max drift = `1.14e-13` (`<= 1e-9`) with exact exponential demurrage and Jubilee reset checks.
  - `pigou`: Strictly non-negative finite shadow prices and `0` capacity overloads across 2,000 M/M/1 surge epochs.

For full architecture details, Cargo feature combinations, Python submodules, and `panegrid` iframe embedding, see [`docs/README.md`](https://github.com/david-engelmann/cambist/blob/main/docs/README.md) or run `cargo run -p cambist --example clearing_floor`.

## 30-Second Quickstart

**Rust** (covered by `cargo test --doc` in CI):

```rust
use cambist::vickrey::{AttributeBid, ScoreAuction};
use cambist::wald::{EProcess, Side, Strategy};

let auction = ScoreAuction::new(100.0, 1.0, 2.0, 1.0, 0.0, 0.70, Some(10.0)).unwrap();
let bids = vec![
    AttributeBid::new("agent_a", 0.95, 1.5, 14.0).unwrap(),
    AttributeBid::new("agent_b", 0.88, 2.2, 11.0).unwrap(),
];
assert_eq!(auction.clear(&bids).unwrap().winner_id.as_deref(), Some("agent_a"));

let mut mon = EProcess::new(0.15, 0.05, Side::Greater, Strategy::Ons, 200).unwrap();
let st = mon.update_batch(&[1.0, 0.0, 1.0, 1.0, 0.0, 1.0, 1.0, 0.0, 1.0]).unwrap();
assert!(st.rejected);
```

**Python 3.10+** (`pip install cambist`):

```python
import cambist
import cambist.wald
import cambist.vickrey

auction = cambist.vickrey.ScoreAuction(min_quality=0.70)
res = auction.clear([
    cambist.vickrey.AttributeBid("agent_a", 0.95, 1.5, 14.0),
    cambist.vickrey.AttributeBid("agent_b", 0.88, 2.2, 11.0),
])
print(res.winner_id, round(res.clearing_payment, 2))

floor = cambist.ClearingFloor()
step = floor.step(
    "task_1",
    45.0,
    [cambist.ContextAtom("sys", 320, 6.0)],
    [cambist.AttributeBid("agent_a", 0.93, 1.4, 12.0)],
    0.90,
    {"llm_a": 0.90, "llm_b": 0.88, "det_check": 0.92},
)
print(step.admitted, step.winner_id, step.verification_regime, round(step.wald_e_value, 3))
```

For the independent 5-seed Round v0.5 baseline audit across all 11 individual crates (including Q16 `TierCalibrator` and Q17 `pigou` stability findings), see the live [`scalepan` Empirical Report](https://david-engelmann.github.io/scalepan/) and [`david-engelmann/scalepan`](https://github.com/david-engelmann/scalepan).

## Feature Flags & Modules

Every feature is enabled in `default` and can be toggled individually with `default-features = false`:

| Feature | Crate / Module | Role |
| :--- | :--- | :--- |
| `vickrey` | `cambist::vickrey` | Multi-attribute second-score auctions, VCG procurement, slashable escrow |
| `pigou` | `cambist::pigou` | Dynamic shadow-priced congestion admission and tenant budget caps |
| `walras` | `cambist::walras` | Linear, Leontief, and CES Fisher market clearing |
| `harsanyi` | `cambist::harsanyi` | DAG Shapley-Taylor credit attribution and marginal deadweight pruning |
| `wald` | `cambist::wald` | Anytime-valid e-processes, shift detectors, e-BH FDR control |
| `chow` | `cambist::chow` | CHT tiered verification ladder and Bellman cascade routing |
| `weitzman` | `cambist::weitzman` | Pandora's Box reservation-price scheduling with DAG prerequisites |
| `kantor` | `cambist::kantor` | Shadow-priced LLM context packing, dependency closure, overlap dedup |
| `brierbook` | `cambist::brierbook` | LMSR + Brier correlation-discounted judge aggregation and BTS |
| `kamenica` | `cambist::kamenica` | Rate-distortion rational inattention and Bayesian persuasion auditing |
| `deror` | `cambist::deror` | Karma credit clearing, stable matching, demurrage, deadlock cycle netting |
| `scalepan` | `cambist::scalepan` | Pure deterministic SplitMix64 CRN generator, paired stats, exact Shapley |
| `floor` | `cambist::ClearingFloor` | Composed 6-stage `kantor -> pigou -> vickrey -> chow -> brierbook -> wald` pipeline |

## License

MIT. Copyright (c) 2026 David Engelmann. See [LICENSE](https://github.com/david-engelmann/cambist/blob/main/LICENSE).
