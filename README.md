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

[**Playground**](https://david-engelmann.github.io/cambist) · [**Did It Work?**](#did-it-actually-work) · [**Quickstart**](#30-second-quickstart) · [**Contract & Invariants**](#contract-invariants) · [**Modules**](#feature-flags--modules)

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
| **`vickrey`** (0% shirking) | Honest First-Score (no audit) | `60.28` vs `69.26` surplus | `-8.971` (`0%` seed wins) | **Loss** |
| **`vickrey`** (100% shirking) | Unbonded First-Score | `48.46` vs `47.27` surplus | `+1.195` (`100%` seed wins) | **Win** |
| **`pigou`** (1.50x M/M/1 surge) | Value-Sorted Greedy / Naive Retry | `57.16` vs `67.50` greedy / `13.60` retry | `-10.340` greedy / `+43.552` retry | **Loss** vs greedy, **Win** vs retry (`0` 429s) |
| **`wald`** (`p0 = 0.15` null) | Classic SPRT / 10-Look Bonf / Naive Z | `0.0279` FP vs `0.4062` Naive Z; `62.3` ONS samples vs `196.0` Bonf | `-133.69` samples vs Bonf; SPRT wins fixed-`p1` (`44.7` vs `56.2` at `0.30`) | **Win** vs peeking & Bonf, **Loss** vs fixed-`p1` SPRT |
| **`kantor`** (0.00 chunk overlap) | Value-Per-Token Greedy | `39.921` vs `39.921` net gain | `-0.000` (`0%` diff) | **Tie** |
| **`kantor`** (0.60 overlap) | Value-Per-Token Greedy | `38.167` vs `36.679` net gain | `+1.488` (`100%` seed wins) | **Win** |
| **`weitzman`** (homogeneous) | Cheapest-First | `69.651` vs `69.651` net utility | `+0.000` (`0%` diff) | **Tie** |
| **`weitzman`** (`mixed_high_spread`) | Cheapest-First | `76.583` vs `73.573` net utility | `+3.011` (`100%` seed wins) | **Win** |
| **`deror`** (`0%` vs `25%` locks) | Plain Priority Queue | `37.63` (`100%` fill) -> `28.25` (`74.8%` fill) vs `40.47` | `-2.843` -> `-12.242` under 2% unreplenished demurrage | **Loss** |

Reproduce byte-identical JSON and SVGs (`benchmarks/results/v1.0.0/`) locally at zero cloud cost:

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
