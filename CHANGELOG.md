# Changelog

All notable changes to `cambist` are documented in this file.

The format is based on [Keep a Changelog](https://keepachangelog.com/en/1.1.0/),
and this project adheres to [Semantic Versioning](https://semver.org/spec/v2.0.0.html).

## Unreleased

- Suite hygiene: added `deny.toml`, set crate `homepage` to `https://david-engelmann.github.io/cambist/`, linked the live `scalepan` empirical report site, and decoupled `macos` from blocking GitHub Release creation in `release.yml`.

## [1.0.0] - 2026-12-15

### Added
- Initial v1.0.0 umbrella release composing all 11 published pure Rust (`#![forbid(unsafe_code)]`, edition `2024`) mechanism-design crates (`vickrey`, `pigou`, `walras`, `harsanyi`, `wald`, `chow`, `weitzman`, `kantor`, `brierbook`, `kamenica`, `deror`) plus the embedded `scalepan` CRN core and six-stage `ClearingFloor` pipeline.
- Added C-01 through C-04 contract tests in `crates/cambist/tests/contract_invariants.rs` verifying zero empirical unilateral misreport regret, anytime Type-I error bounds, closed-loop karma conservation, and bounded M/M/1 surge queues.
- Added `crates/cambist-bench` Rayon-parallelized 100,000-episode / 100-seed local CRN benchmark runner emitting SHA-256 reproducible artifacts into `benchmarks/results/v1.0.0/`.
- Added `crates/cambist-py` (`PyO3 0.30.1`, `abi3-py310`) single-wheel Python distribution exposing all 12 submodules and `ClearingFloor`.
- Added `crates/cambist-wasm` (`wasm-bindgen`) and `web/` interactive React + TypeScript playground with `?embed=1` mode for GitHub Pages and `panegrid`.
