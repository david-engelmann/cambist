# cambist Architecture & API Guide

`cambist` bundles 11 pure-Rust mechanism-design crates (`#![forbid(unsafe_code)]`), an embedded deterministic `scalepan` CRN/statistics module, and the composed 6-stage [`ClearingFloor`](../crates/cambist/src/floor.rs) pipeline into one Rust crate, one Python ABI3 package (`cambist`), and one WebAssembly interactive playground.

## Workspace Crates

| Crate | Purpose | Unsafe Policy |
| :--- | :--- | :--- |
| `crates/cambist` | Re-exports all 11 upstream crates behind Cargo features, embeds `scalepan`, provides `ClearingFloor` | `#![forbid(unsafe_code)]` |
| `crates/cambist-py` | PyO3 `0.30.1` (`abi3-py310`) bindings exposing `cambist.<crate>` submodules + CLI entrypoints | Confined to PyO3 glue only |
| `crates/cambist-wasm` | `wasm-bindgen` entrypoints powering all 12 live interactive browser simulations | `#![forbid(unsafe_code)]` |
| `crates/cambist-bench` | Rayon-parallelized 100k-episode CRN Monte Carlo sweep & SVG/JSON report generator | `#![forbid(unsafe_code)]` |

## Contract Invariants (`CONTRACT.md`)

- **C-01 (Safe Core):** Every pure Rust target compiles with `#![forbid(unsafe_code)]`.
- **C-02 (Uniform Toolchain):** Workspace targets Rust `edition = "2024"` and `pyo3 = "0.30.1"` (`abi3-py310`).
- **C-03 (Pre-Registered CRN):** `CONTRACT.md` and `benchmarks/SCENARIO.md` lock seeds, hypotheses, and baselines before execution.
- **C-04 (Quantitative Invariants):** Verified in [`crates/cambist/tests/contract_invariants.rs`](../crates/cambist/tests/contract_invariants.rs):
  - `vickrey` max unilateral misreport regret = `0.0000` (`<= 1e-12`) across 10,000 random valuations.
  - `wald` empirical boundary anytime false-alarm rate <= `alpha + 3*SE` (`0.0279` in 100k sweep at `p0 = 0.15`).
  - `deror` closed-loop rebate conservation max drift <= `1e-9` (`1.14e-13` observed) with demurrage and Jubilee reset invariants.
  - `pigou` non-negative finite shadow prices and `0` overload under M/M/1 surge arrivals.

## Cargo Feature Flags

Default features enable everything: `vickrey`, `pigou`, `walras`, `harsanyi`, `wald`, `chow`, `weitzman`, `kantor`, `brierbook`, `kamenica`, `deror`, `scalepan`, `floor`.

To pull only specific mechanisms:

```toml
[dependencies]
cambist = { version = "1.0.0", default-features = false, features = ["vickrey", "wald", "floor"] }
```

(`floor` requires `vickrey`, `pigou`, `wald`, `chow`, `kantor`, and `brierbook`.)

## Python Submodules (`pip install cambist`)

Every Rust crate maps 1-to-1 to a typed submodule with `.pyi` stubs verified via `mypy --strict`:

- `cambist.vickrey`, `cambist.pigou`, `cambist.walras`, `cambist.harsanyi`, `cambist.wald`
- `cambist.chow`, `cambist.weitzman`, `cambist.kantor`, `cambist.brierbook`, `cambist.kamenica`
- `cambist.deror`, `cambist.scalepan`, `cambist.ClearingFloor`

## Embedding the WASM Playground (`panegrid` / Iframe)

Append `?embed=1` to hide headers/footers and emit `postMessage` height updates from `ResizeObserver`:

```html
<iframe
  id="cambist-playground"
  src="https://david-engelmann.github.io/cambist/?embed=1"
  style="width: 100%; border: 0; min-height: 540px;"
  title="cambist interactive playground"
></iframe>
<script>
  window.addEventListener("message", (event) => {
    if (event.origin !== "https://david-engelmann.github.io") return;
    if (event.data && event.data.type === "cambist:resize") {
      document.getElementById("cambist-playground").style.height = `${event.data.height}px`;
    }
  });
</script>
```
