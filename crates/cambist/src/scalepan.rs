//! Deterministic benchmark primitives shared by every scalepan
//! comparison: a pure SplitMix64 stream, paired descriptive
//! statistics, proper scoring rules, and exact Shapley values for
//! small coalition games.
//!
//! Every function is deterministic. Stochastic helpers take an
//! explicit `u64` seed; nothing here reads a clock, the OS, or any
//! ambient entropy source.
//!
//! # Quickstart
//!
//! ```rust
//! use cambist::scalepan::{brier_loss, exact_shapley, paired_summary, u01};
//!
//! let draw = u01(2026_1129);
//! assert!((0.0..1.0).contains(&draw));
//!
//! let brier = brier_loss(&[0.8, 0.2], &[1.0, 0.0]).unwrap();
//! assert!((brier - 0.04).abs() < 1e-12);
//!
//! let phi = exact_shapley(&[0.0, 3.0, 3.0, 10.0], 2).unwrap();
//! assert!((phi[0] - 5.0).abs() < 1e-12);
//!
//! let summary = paired_summary(&[-0.04, -0.05], &[-0.16, -0.15]).unwrap();
//! assert!(summary.mean_delta > 0.0);
//! ```

use serde::{Deserialize, Serialize};
use thiserror::Error;

/// Errors returned by scalepan primitives.
#[derive(Debug, Error, Clone, PartialEq)]
pub enum ScalepanError {
    /// An input slice was empty where a value was required.
    #[error("empty input: {0}")]
    EmptyInput(&'static str),
    /// Two slices that must align elementwise had different lengths.
    #[error("length mismatch: {left} vs {right}")]
    LengthMismatch {
        /// Length of the first slice.
        left: usize,
        /// Length of the second slice.
        right: usize,
    },
    /// A probability fell outside `[0, 1]` or was not finite.
    #[error("invalid probability: {0}")]
    InvalidProbability(f64),
    /// A coalition value table did not have exactly `2^n` entries.
    #[error("coalition table has {got} entries, expected {expected}")]
    BadCoalitionTable {
        /// Number of entries supplied.
        got: usize,
        /// Number of entries required.
        expected: usize,
    },
}

/// One SplitMix64 step: advance `state` and return the mixed output.
fn splitmix64_next(state: &mut u64) -> u64 {
    *state = state.wrapping_add(0x9E37_79B9_7F4A_7C15);
    let mut z = *state;
    z = (z ^ (z >> 30)).wrapping_mul(0xBF58_476D_1CE4_E5B9);
    z = (z ^ (z >> 27)).wrapping_mul(0x94D0_49BB_1331_11EB);
    z ^ (z >> 31)
}

/// A deterministic SplitMix64 stream.
#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct SplitMix64 {
    state: u64,
}

impl SplitMix64 {
    /// Create a stream seeded with `seed`.
    pub fn new(seed: u64) -> Self {
        Self { state: seed }
    }

    /// Next raw `u64` in the stream.
    pub fn next_u64(&mut self) -> u64 {
        splitmix64_next(&mut self.state)
    }

    /// Next value uniform on `[0, 1)` (top 53 bits).
    pub fn next_f64(&mut self) -> f64 {
        (self.next_u64() >> 11) as f64 / (1u64 << 53) as f64
    }
}

/// One-shot uniform draw on `[0, 1)`: the first output of a
/// SplitMix64 stream seeded with `seed`. This is the `u01` of the
/// pre-registered scenario (`benchmarks/SCENARIO.md`).
pub fn u01(seed: u64) -> f64 {
    let mut state = seed;
    (splitmix64_next(&mut state) >> 11) as f64 / (1u64 << 53) as f64
}

fn check_finite_prob(p: f64) -> Result<(), ScalepanError> {
    if !p.is_finite() || !(0.0..=1.0).contains(&p) {
        return Err(ScalepanError::InvalidProbability(p));
    }
    Ok(())
}

/// Arithmetic mean of a non-empty slice.
pub fn mean(xs: &[f64]) -> Result<f64, ScalepanError> {
    if xs.is_empty() {
        return Err(ScalepanError::EmptyInput("mean"));
    }
    Ok(xs.iter().sum::<f64>() / xs.len() as f64)
}

/// Median of a non-empty slice (average of the two middle values
/// for even lengths).
pub fn median(xs: &[f64]) -> Result<f64, ScalepanError> {
    if xs.is_empty() {
        return Err(ScalepanError::EmptyInput("median"));
    }
    let mut sorted = xs.to_vec();
    sorted.sort_by(f64::total_cmp);
    let mid = sorted.len() / 2;
    if sorted.len() % 2 == 1 {
        Ok(sorted[mid])
    } else {
        Ok((sorted[mid - 1] + sorted[mid]) / 2.0)
    }
}

/// Interquartile range (75th minus 25th percentile, linear
/// interpolation) of a non-empty slice.
pub fn iqr(xs: &[f64]) -> Result<f64, ScalepanError> {
    if xs.is_empty() {
        return Err(ScalepanError::EmptyInput("iqr"));
    }
    let mut sorted = xs.to_vec();
    sorted.sort_by(f64::total_cmp);
    let pct = |p: f64| -> f64 {
        let rank = p * (sorted.len() - 1) as f64;
        let lo = rank.floor() as usize;
        let hi = rank.ceil() as usize;
        if lo == hi {
            sorted[lo]
        } else {
            sorted[lo] + (sorted[hi] - sorted[lo]) * (rank - lo as f64)
        }
    };
    Ok(pct(0.75) - pct(0.25))
}

/// Mean Brier loss `mean((p_i - y_i)^2)` for probabilities `p`
/// against binary outcomes `y` (0 or 1).
pub fn brier_loss(p: &[f64], y: &[f64]) -> Result<f64, ScalepanError> {
    if p.len() != y.len() {
        return Err(ScalepanError::LengthMismatch {
            left: p.len(),
            right: y.len(),
        });
    }
    if p.is_empty() {
        return Err(ScalepanError::EmptyInput("brier_loss"));
    }
    let mut acc = 0.0;
    for (&pi, &yi) in p.iter().zip(y.iter()) {
        check_finite_prob(pi)?;
        if yi != 0.0 && yi != 1.0 {
            return Err(ScalepanError::InvalidProbability(yi));
        }
        acc += (pi - yi) * (pi - yi);
    }
    Ok(acc / p.len() as f64)
}

/// Mean log loss with probabilities clipped to `[eps, 1 - eps]`.
pub fn log_loss(p: &[f64], y: &[f64], eps: f64) -> Result<f64, ScalepanError> {
    if p.len() != y.len() {
        return Err(ScalepanError::LengthMismatch {
            left: p.len(),
            right: y.len(),
        });
    }
    if p.is_empty() {
        return Err(ScalepanError::EmptyInput("log_loss"));
    }
    if !eps.is_finite() || eps <= 0.0 || eps >= 0.5 {
        return Err(ScalepanError::InvalidProbability(eps));
    }
    let mut acc = 0.0;
    for (&pi, &yi) in p.iter().zip(y.iter()) {
        check_finite_prob(pi)?;
        if yi != 0.0 && yi != 1.0 {
            return Err(ScalepanError::InvalidProbability(yi));
        }
        let c = pi.clamp(eps, 1.0 - eps);
        acc += -(yi * c.ln() + (1.0 - yi) * (1.0 - c).ln());
    }
    Ok(acc / p.len() as f64)
}

/// Expected calibration error over `bins` equal-width bins on
/// `[0, 1]`: the sample-weighted mean gap between each bin's mean
/// forecast and its realized frequency.
pub fn expected_calibration_error(p: &[f64], y: &[f64], bins: usize) -> Result<f64, ScalepanError> {
    if p.len() != y.len() {
        return Err(ScalepanError::LengthMismatch {
            left: p.len(),
            right: y.len(),
        });
    }
    if p.is_empty() || bins == 0 {
        return Err(ScalepanError::EmptyInput("expected_calibration_error"));
    }
    let mut counts = vec![0usize; bins];
    let mut psum = vec![0.0f64; bins];
    let mut ysum = vec![0.0f64; bins];
    for (&pi, &yi) in p.iter().zip(y.iter()) {
        check_finite_prob(pi)?;
        if yi != 0.0 && yi != 1.0 {
            return Err(ScalepanError::InvalidProbability(yi));
        }
        let b = ((pi * bins as f64) as usize).min(bins - 1);
        counts[b] += 1;
        psum[b] += pi;
        ysum[b] += yi;
    }
    let n = p.len() as f64;
    let mut ece = 0.0;
    for b in 0..bins {
        if counts[b] > 0 {
            let gap = (psum[b] / counts[b] as f64 - ysum[b] / counts[b] as f64).abs();
            ece += counts[b] as f64 / n * gap;
        }
    }
    Ok(ece)
}

/// Exact Shapley values for an `n`-player coalition game whose
/// values are given for all `2^n` subsets in bitmask order
/// (`values[mask]` is the value of the coalition whose member bits
/// are set in `mask`). Requires `n <= 20`.
pub fn exact_shapley(values: &[f64], n: usize) -> Result<Vec<f64>, ScalepanError> {
    if n > 20 {
        return Err(ScalepanError::BadCoalitionTable {
            got: values.len(),
            expected: 1usize << 20,
        });
    }
    let expected = 1usize << n;
    if values.len() != expected {
        return Err(ScalepanError::BadCoalitionTable {
            got: values.len(),
            expected,
        });
    }
    // Factorials up to n for the Shapley weights.
    let mut fact = vec![1.0f64; n + 1];
    for i in 1..=n {
        fact[i] = fact[i - 1] * i as f64;
    }
    let mut phi = vec![0.0f64; n];
    for (i, phi_i) in phi.iter_mut().enumerate() {
        let bit = 1usize << i;
        let mut acc = 0.0;
        for mask in 0..expected {
            if mask & bit != 0 {
                continue;
            }
            let s = mask.count_ones() as usize;
            let weight = fact[s] * fact[n - s - 1] / fact[n];
            acc += weight * (values[mask | bit] - values[mask]);
        }
        *phi_i = acc;
    }
    Ok(phi)
}

/// Summary of a paired comparison: per-item differences between a
/// contender and a baseline on common inputs.
#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct PairedSummary {
    /// Number of paired items.
    pub n: usize,
    /// Mean of `contender - baseline`.
    pub mean_delta: f64,
    /// Median of `contender - baseline`.
    pub median_delta: f64,
    /// Smallest (worst) paired difference.
    pub worst_delta: f64,
    /// Share of items where the contender is strictly greater.
    pub win_share: f64,
}

/// Paired differences `contender[i] - baseline[i]` summarized.
/// Higher is better for the contender by convention; callers with a
/// loss metric pass negated values.
pub fn paired_summary(contender: &[f64], baseline: &[f64]) -> Result<PairedSummary, ScalepanError> {
    if contender.len() != baseline.len() {
        return Err(ScalepanError::LengthMismatch {
            left: contender.len(),
            right: baseline.len(),
        });
    }
    if contender.is_empty() {
        return Err(ScalepanError::EmptyInput("paired_summary"));
    }
    let deltas: Vec<f64> = contender
        .iter()
        .zip(baseline.iter())
        .map(|(a, b)| a - b)
        .collect();
    let worst = deltas.iter().cloned().fold(f64::INFINITY, f64::min);
    let wins = deltas.iter().filter(|d| **d > 0.0).count();
    Ok(PairedSummary {
        n: deltas.len(),
        mean_delta: mean(&deltas)?,
        median_delta: median(&deltas)?,
        worst_delta: worst,
        win_share: wins as f64 / deltas.len() as f64,
    })
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn u01_is_deterministic_and_in_range() {
        for seed in [0u64, 1, 42, 20261129, u64::MAX] {
            let v = u01(seed);
            assert!((0.0..1.0).contains(&v));
            assert_eq!(v, u01(seed));
        }
        assert_ne!(u01(1), u01(2));
    }

    #[test]
    fn stream_matches_one_shot() {
        let mut s = SplitMix64::new(7);
        assert_eq!(s.next_f64(), u01(7));
    }

    #[test]
    fn stats_on_known_values() {
        let xs = [1.0, 2.0, 3.0, 4.0];
        assert_eq!(mean(&xs).unwrap(), 2.5);
        assert_eq!(median(&xs).unwrap(), 2.5);
        assert!((iqr(&xs).unwrap() - 1.5).abs() < 1e-12);
        assert!(mean(&[]).is_err());
    }

    #[test]
    fn brier_and_log_loss_on_perfect_and_worst() {
        let y = [1.0, 0.0];
        assert_eq!(brier_loss(&[1.0, 0.0], &y).unwrap(), 0.0);
        assert_eq!(brier_loss(&[0.0, 1.0], &y).unwrap(), 1.0);
        assert!(log_loss(&[1.0, 0.0], &y, 1e-6).unwrap() < 1e-5);
        assert!(brier_loss(&[1.5, 0.0], &y).is_err());
        assert!(brier_loss(&[0.5], &y).is_err());
    }

    #[test]
    fn ece_zero_when_calibrated() {
        let p = vec![0.5; 100];
        let mut y = vec![0.0; 100];
        for yi in y.iter_mut().take(50) {
            *yi = 1.0;
        }
        assert!(expected_calibration_error(&p, &y, 10).unwrap() < 1e-12);
    }

    #[test]
    fn shapley_efficiency_and_symmetry() {
        // 2-player game: v(00)=0, v(10)=3, v(01)=3, v(11)=10.
        let phi = exact_shapley(&[0.0, 3.0, 3.0, 10.0], 2).unwrap();
        assert!((phi[0] - 5.0).abs() < 1e-12);
        assert!((phi[1] - 5.0).abs() < 1e-12);
        assert!((phi.iter().sum::<f64>() - 10.0).abs() < 1e-12);
        assert!(exact_shapley(&[0.0, 1.0], 2).is_err());
    }

    #[test]
    fn shapley_dummy_player_gets_zero() {
        // Player 1 (bit 1) adds nothing in any coalition.
        let phi = exact_shapley(&[0.0, 4.0, 0.0, 4.0], 2).unwrap();
        assert!((phi[0] - 4.0).abs() < 1e-12);
        assert!(phi[1].abs() < 1e-12);
    }

    #[test]
    fn paired_summary_reports_worst_and_wins() {
        let s = paired_summary(&[3.0, 1.0, 5.0], &[1.0, 2.0, 5.0]).unwrap();
        assert_eq!(s.n, 3);
        assert!((s.mean_delta - 1.0 / 3.0).abs() < 1e-12);
        assert_eq!(s.worst_delta, -1.0);
        assert!((s.win_share - 1.0 / 3.0).abs() < 1e-12);
    }
}
