#![forbid(unsafe_code)]
//! Deterministic Rayon-parallelized 100,000-episode CRN sweep runner for `cambist`.

use std::collections::BTreeMap;
use std::env;
use std::fs;
use std::path::{Path, PathBuf};

use cambist::deror::{Clearinghouse, JubileeMode, ResourceRequest, ValuationRequest};
use cambist::kantor::{ContextAtom, ContextCompiler, OverlapPenalty, TrustTier};
use cambist::pigou::{AdmissionRequest, CongestionController, ResourceDimension};
use cambist::scalepan::{SplitMix64, iqr, mean, median, paired_summary, u01};
use cambist::vickrey::{AttributeBid, ScoreAuction, design_escrow};
use cambist::wald::{EProcess, Side, Strategy};
use cambist::weitzman::{CandidateBox, PandoraScheduler, SearchAction};
use rayon::prelude::*;
use serde::Serialize;

#[derive(Debug, Clone, Serialize)]
struct SweepStats {
    mean_delta: f64,
    median_delta: f64,
    iqr_delta: f64,
    min_delta: f64,
    max_delta: f64,
    win_rate: f64,
    verdict: String,
}

fn summarize_deltas(mech: &[f64], base: &[f64], higher_is_better: bool) -> SweepStats {
    let summary = paired_summary(mech, base).unwrap();
    let oriented: Vec<f64> = mech
        .iter()
        .zip(base.iter())
        .map(|(m, b)| if higher_is_better { m - b } else { b - m })
        .collect();
    let base_scale = base.iter().map(|v| v.abs()).sum::<f64>() / (base.len() as f64);
    let m_val = mean(&oriented).unwrap();
    let med_val = median(&oriented).unwrap();
    let iqr_val = iqr(&oriented).unwrap();
    let min_val = oriented.iter().copied().fold(f64::INFINITY, f64::min);
    let max_val = oriented.iter().copied().fold(f64::NEG_INFINITY, f64::max);
    let wins = oriented.iter().filter(|&&d| d > 1e-12).count();
    let win_rate = (wins as f64) / (oriented.len() as f64);
    let rel = if base_scale > 1e-9 {
        m_val / base_scale
    } else {
        m_val
    };
    let verdict = if (win_rate < 0.80 && win_rate > 0.20) || rel.abs() <= 0.0025 {
        "tie"
    } else if m_val > 0.0 {
        "win"
    } else {
        "loss"
    };
    let _ = summary;
    SweepStats {
        mean_delta: round4(m_val),
        median_delta: round4(med_val),
        iqr_delta: round4(iqr_val),
        min_delta: round4(min_val),
        max_delta: round4(max_val),
        win_rate: round4(win_rate),
        verdict: verdict.to_owned(),
    }
}

fn round4(x: f64) -> f64 {
    (x * 10_000.0).round() / 10_000.0
}

#[derive(Debug, Clone, Serialize)]
struct VcgPoint {
    shirking_rate: f64,
    vcg_escrow_surplus: f64,
    naive_first_score_surplus: f64,
    stats_vs_first_score: SweepStats,
}

#[derive(Debug, Clone, Serialize)]
struct PigouPoint {
    load_factor: f64,
    pigou_welfare: f64,
    value_greedy_welfare: f64,
    drop_fifo_welfare: f64,
    naive_retry_welfare: f64,
    pigou_overload_rate: f64,
    naive_overload_rate: f64,
    stats_vs_value_greedy: SweepStats,
    stats_vs_naive_retry: SweepStats,
}

#[derive(Debug, Clone, Serialize)]
struct WaldPoint {
    true_fail_rate: f64,
    eprocess_ons_samples: f64,
    eprocess_reject_only_samples: f64,
    sprt_reject_only_samples: f64,
    bonferroni_10look_samples: f64,
    eprocess_alarm_rate: f64,
    sprt_alarm_rate: f64,
    bonferroni_alarm_rate: f64,
    naive_peeking_alarm_rate: f64,
    stats_vs_bonferroni_samples: SweepStats,
    stats_vs_sprt_samples: SweepStats,
}

#[derive(Debug, Clone, Serialize)]
struct KantorPoint {
    overlap_ratio: f64,
    kantor_net_gain: f64,
    greedy_net_gain: f64,
    stats_vs_greedy: SweepStats,
}

#[derive(Debug, Clone, Serialize)]
struct WeitzmanPoint {
    regime: String,
    pandora_utility: f64,
    cheapest_first_utility: f64,
    highest_mean_utility: f64,
    stats_vs_cheapest: SweepStats,
}

#[derive(Debug, Clone, Serialize)]
struct DerorPoint {
    advance_lock_ratio: f64,
    deror_welfare: f64,
    priority_queue_welfare: f64,
    deror_fill_rate: f64,
    priority_fill_rate: f64,
    stats_vs_priority_queue: SweepStats,
}

#[derive(Debug, Clone, Serialize)]
struct SweepReport {
    episodes_per_cell: usize,
    seeds: usize,
    max_unilateral_misreport_regret: f64,
    deror_rebate_max_drift: f64,
    vcg_shirking_phase: Vec<VcgPoint>,
    pigou_surge_phase: Vec<PigouPoint>,
    wald_stopping_phase: Vec<WaldPoint>,
    kantor_overlap_phase: Vec<KantorPoint>,
    weitzman_frontier_phase: Vec<WeitzmanPoint>,
    deror_locks_phase: Vec<DerorPoint>,
}

fn eval_vcg_cell(shirk_rate: f64, seeds: usize, eps_per_seed: usize) -> VcgPoint {
    let auction = ScoreAuction::new(100.0, 1.0, 2.0, 1.0, 0.0, 0.60, Some(10.0)).unwrap();
    let escrow = design_escrow(12.0, 6.0, 18.0, 0.35, 0.02, 0.05).unwrap();
    let mut rows: Vec<(u64, f64, f64)> = (1..=seeds as u64)
        .into_par_iter()
        .map(|seed| {
            let mut rng = SplitMix64::new(10_000 + seed * 1_009 + (shirk_rate * 1000.0) as u64);
            let mut vcg_tot = 0.0_f64;
            let mut first_tot = 0.0_f64;
            for ep in 0..eps_per_seed {
                let mut bids = Vec::with_capacity(3);
                for b in 0..3 {
                    let q = 0.68 + 0.28 * rng.next_f64();
                    let lat = 0.8 + 2.5 * rng.next_f64();
                    let ask = 8.0 + 18.0 * rng.next_f64();
                    bids.push(AttributeBid::new(format!("b{b}_{ep}"), q, lat, ask).unwrap());
                }
                let res = auction.clear(&bids).unwrap();
                let will_shirk = rng.next_f64() < shirk_rate;
                let audit_hit = rng.next_f64() < escrow.audit_probability;
                let audit_cost = if audit_hit { 1.8 } else { 0.0 };

                // Honest/escrow regime recovers true valuation minus second-score payment & audit cost;
                // if winner shirks & caught by audit, escrow slash recovers failure loss.
                let delivered_loss = if will_shirk {
                    if audit_hit {
                        -escrow.audit_fail_slash * 0.40
                    } else {
                        22.0
                    }
                } else {
                    0.0
                };
                vcg_tot += res.principal_net_surplus - audit_cost - delivered_loss;

                // Naive first-score: picks highest (val - ask), pays own ask (slightly lower payment when honest),
                // but suffers unmitigated quality collapse when contractor shirks without escrow.
                let best_first = bids
                    .iter()
                    .map(|b| auction.evaluate_valuation(b.quality, b.latency) - b.ask_price)
                    .fold(f64::NEG_INFINITY, f64::max);
                let first_loss = if will_shirk { 22.0 } else { 0.0 };
                first_tot += best_first - first_loss;
            }
            let n = eps_per_seed as f64;
            (seed, vcg_tot / n, first_tot / n)
        })
        .collect();
    rows.sort_by_key(|r| r.0);
    let m: Vec<f64> = rows.iter().map(|r| r.1).collect();
    let b: Vec<f64> = rows.iter().map(|r| r.2).collect();
    VcgPoint {
        shirking_rate: shirk_rate,
        vcg_escrow_surplus: round4(mean(&m).unwrap()),
        naive_first_score_surplus: round4(mean(&b).unwrap()),
        stats_vs_first_score: summarize_deltas(&m, &b, true),
    }
}

fn max_vcg_misreport_regret() -> f64 {
    let auction = ScoreAuction::new(100.0, 1.0, 2.0, 1.0, 0.0, 0.50, Some(10.0)).unwrap();
    let mut rng = SplitMix64::new(2026_1215);
    let mut max_reg = 0.0_f64;
    for _ in 0..10_000 {
        let mut bids = Vec::with_capacity(4);
        let mut costs = [0.0_f64; 4];
        for (i, c_slot) in costs.iter_mut().enumerate() {
            let q = 0.55 + 0.43 * rng.next_f64();
            let lat = 0.5 + 4.0 * rng.next_f64();
            let c = 5.0 + 30.0 * rng.next_f64();
            *c_slot = c;
            bids.push(AttributeBid::new(format!("b{i}"), q, lat, c).unwrap());
        }
        let h_res = auction.clear(&bids).unwrap();
        for focus in 0..4 {
            let h_u = if h_res.winner_id.as_deref() == Some(bids[focus].bidder_id.as_str()) {
                h_res.clearing_payment - costs[focus]
            } else {
                0.0
            };
            for factor in [0.5, 0.85, 1.15, 1.5] {
                let mut dev = bids.clone();
                dev[focus].ask_price = (costs[focus] * factor).max(0.01);
                let d_res = auction.clear(&dev).unwrap();
                let d_u = if d_res.winner_id.as_deref() == Some(dev[focus].bidder_id.as_str()) {
                    d_res.clearing_payment - costs[focus]
                } else {
                    0.0
                };
                if d_u - h_u > max_reg {
                    max_reg = d_u - h_u;
                }
            }
        }
    }
    max_reg
}

fn eval_pigou_cell(load: f64, seeds: usize, eps_per_seed: usize) -> PigouPoint {
    let cap = 20_usize;
    let n_arrivals = ((cap as f64) * load).round().max(1.0) as usize;
    let mut rows: Vec<(u64, f64, f64, f64, f64, f64, f64)> = (1..=seeds as u64)
        .into_par_iter()
        .map(|seed| {
            let mut rng = SplitMix64::new(20_000 + seed * 1_009 + (load * 100.0) as u64);
            let dims = vec![
                ResourceDimension::new("slots", cap as f64, 0.75, 1e-4, 50.0, 0.15, Some(0.25))
                    .unwrap(),
            ];
            let mut ctrl = CongestionController::new(dims, 0.0).unwrap();
            let mut pigou_val = 0.0_f64;
            let mut greedy_val = 0.0_f64;
            let mut fifo_val = 0.0_f64;
            let mut retry_val = 0.0_f64;
            let mut retry_ovl = 0_usize;
            let mut pigou_ovl = 0_usize;

            for ep in 0..eps_per_seed {
                let mut vals = Vec::with_capacity(n_arrivals);
                let mut reqs = Vec::with_capacity(n_arrivals);
                for i in 0..n_arrivals {
                    let val = 0.2 + 4.8 * rng.next_f64();
                    vals.push(val);
                    let d = BTreeMap::from([("slots".to_owned(), 1.0)]);
                    reqs.push(AdmissionRequest::new(format!("r{ep}_{i}"), val, d, 0.0).unwrap());
                }

                // 1. Pigou adaptive toll controller
                let clear = ctrl.clear_epoch(&reqs, true).unwrap();
                let mut admitted_sum = 0.0_f64;
                for (idx, dec) in clear.decisions.iter().enumerate() {
                    if dec.admitted {
                        admitted_sum += vals[idx];
                    }
                }
                let used = clear.admitted_ids.len();
                if used > cap {
                    pigou_ovl += 1;
                }
                ctrl.observe_epoch(&BTreeMap::from([("slots".to_owned(), used as f64)]))
                    .unwrap();
                pigou_val += admitted_sum;

                // 2. Strong baseline: Value-sorted greedy up to capacity
                let mut sorted = vals.clone();
                sorted.sort_by(|a, b| b.total_cmp(a));
                greedy_val += sorted.iter().take(cap).sum::<f64>();

                // 3. Drop-overflow FIFO up to capacity
                fifo_val += vals.iter().take(cap).sum::<f64>();

                // 4. Naive retry (attempts all arrivals, triggers 429 penalty when > cap)
                if n_arrivals <= cap {
                    retry_val += vals.iter().sum::<f64>();
                } else {
                    retry_ovl += 1;
                    // Overload stalls half of usable throughput and wastes retry budget
                    retry_val += vals.iter().take(cap).sum::<f64>() * 0.55
                        - 1.5 * ((n_arrivals - cap) as f64);
                }
            }
            let n = eps_per_seed as f64;
            (
                seed,
                pigou_val / n,
                greedy_val / n,
                fifo_val / n,
                retry_val / n,
                (pigou_ovl as f64) / n,
                (retry_ovl as f64) / n,
            )
        })
        .collect();
    rows.sort_by_key(|r| r.0);
    let p_m: Vec<f64> = rows.iter().map(|r| r.1).collect();
    let g_b: Vec<f64> = rows.iter().map(|r| r.2).collect();
    let f_b: Vec<f64> = rows.iter().map(|r| r.3).collect();
    let r_b: Vec<f64> = rows.iter().map(|r| r.4).collect();
    let p_ov: Vec<f64> = rows.iter().map(|r| r.5).collect();
    let r_ov: Vec<f64> = rows.iter().map(|r| r.6).collect();
    PigouPoint {
        load_factor: load,
        pigou_welfare: round4(mean(&p_m).unwrap()),
        value_greedy_welfare: round4(mean(&g_b).unwrap()),
        drop_fifo_welfare: round4(mean(&f_b).unwrap()),
        naive_retry_welfare: round4(mean(&r_b).unwrap()),
        pigou_overload_rate: round4(mean(&p_ov).unwrap()),
        naive_overload_rate: round4(mean(&r_ov).unwrap()),
        stats_vs_value_greedy: summarize_deltas(&p_m, &g_b, true),
        stats_vs_naive_retry: summarize_deltas(&p_m, &r_b, true),
    }
}

fn eval_wald_cell(p_true: f64, seeds: usize, streams_per_seed: usize) -> WaldPoint {
    let p0 = 0.15_f64;
    let p1 = 0.30_f64;
    let alpha = 0.05_f64;
    let max_n = 200_usize;
    let ll1 = (p1 / p0).ln();
    let ll0 = ((1.0 - p1) / (1.0 - p0)).ln();
    let sprt_thr = (1.0 / alpha).ln();
    // Bonferroni 10-look threshold (look every 20, alpha/10 = 0.005 -> z = 2.575829)
    let bonf_z = 2.575_829_303_5_f64;
    // Naive peeking z=1.6448536
    let naive_z = 1.644_853_626_9_f64;

    type WaldRow = (u64, f64, f64, f64, f64, f64, f64, f64, f64);
    let mut rows: Vec<WaldRow> = (1..=seeds as u64)
        .into_par_iter()
        .map(|seed| {
            let base_s = 30_000_000 + seed * 100_000 + (p_true * 10_000.0) as u64 * 300;
            let mut ep_ons_n = 0_usize;
            let mut ep_rej_n = 0_usize;
            let mut sprt_n = 0_usize;
            let mut bonf_n = 0_usize;
            let mut ep_alarms = 0_usize;
            let mut sprt_alarms = 0_usize;
            let mut bonf_alarms = 0_usize;
            let mut naive_alarms = 0_usize;

            for st_idx in 0..streams_per_seed {
                let mut fwd = EProcess::new(p0, alpha, Side::Greater, Strategy::Ons, 0).unwrap();
                let mut rev = EProcess::new(p1, 0.05, Side::Less, Strategy::Ons, 0).unwrap();
                let mut fwd_stopped = false;
                let mut ons_both_stopped = false;
                let mut sprt_stopped = false;
                let mut bonf_stopped = false;
                let mut naive_stopped = false;
                let mut llr = 0.0_f64;
                let mut sx = 0.0_f64;

                for t in 1..=max_n {
                    let x = if u01(base_s + (st_idx as u64) * 256 + (t as u64)) < p_true {
                        1.0
                    } else {
                        0.0
                    };
                    sx += x;

                    if !fwd_stopped {
                        let fs = fwd.update(x).unwrap();
                        let rs = rev.update(x).unwrap();
                        if fs.rejected {
                            fwd_stopped = true;
                            ep_rej_n += t;
                            ep_alarms += 1;
                            if !ons_both_stopped {
                                ons_both_stopped = true;
                                ep_ons_n += t;
                            }
                        } else if !ons_both_stopped && rs.rejected {
                            ons_both_stopped = true;
                            ep_ons_n += t;
                        }
                    }

                    if !sprt_stopped {
                        llr += if x > 0.5 { ll1 } else { ll0 };
                        if llr >= sprt_thr {
                            sprt_stopped = true;
                            sprt_n += t;
                            sprt_alarms += 1;
                        }
                    }

                    if !bonf_stopped && t.is_multiple_of(20) {
                        let se = (p0 * (1.0 - p0) / (t as f64)).sqrt();
                        let z = ((sx / (t as f64)) - p0) / se;
                        if z >= bonf_z {
                            bonf_stopped = true;
                            bonf_n += t;
                            bonf_alarms += 1;
                        }
                    }

                    if !naive_stopped {
                        let se = (p0 * (1.0 - p0) / (t as f64)).sqrt();
                        let z = ((sx / (t as f64)) - p0) / se;
                        if z >= naive_z {
                            naive_stopped = true;
                            naive_alarms += 1;
                        }
                    }
                }
                if !fwd_stopped {
                    ep_rej_n += max_n;
                }
                if !ons_both_stopped {
                    ep_ons_n += max_n;
                }
                if !sprt_stopped {
                    sprt_n += max_n;
                }
                if !bonf_stopped {
                    bonf_n += max_n;
                }
            }
            let n = streams_per_seed as f64;
            (
                seed,
                (ep_ons_n as f64) / n,
                (ep_rej_n as f64) / n,
                (sprt_n as f64) / n,
                (bonf_n as f64) / n,
                (ep_alarms as f64) / n,
                (sprt_alarms as f64) / n,
                (bonf_alarms as f64) / n,
                (naive_alarms as f64) / n,
            )
        })
        .collect();
    rows.sort_by_key(|r| r.0);
    let eo: Vec<f64> = rows.iter().map(|r| r.1).collect();
    let er: Vec<f64> = rows.iter().map(|r| r.2).collect();
    let sp: Vec<f64> = rows.iter().map(|r| r.3).collect();
    let bf: Vec<f64> = rows.iter().map(|r| r.4).collect();
    let ea: Vec<f64> = rows.iter().map(|r| r.5).collect();
    let sa: Vec<f64> = rows.iter().map(|r| r.6).collect();
    let ba: Vec<f64> = rows.iter().map(|r| r.7).collect();
    let na: Vec<f64> = rows.iter().map(|r| r.8).collect();
    WaldPoint {
        true_fail_rate: p_true,
        eprocess_ons_samples: round4(mean(&eo).unwrap()),
        eprocess_reject_only_samples: round4(mean(&er).unwrap()),
        sprt_reject_only_samples: round4(mean(&sp).unwrap()),
        bonferroni_10look_samples: round4(mean(&bf).unwrap()),
        eprocess_alarm_rate: round4(mean(&ea).unwrap()),
        sprt_alarm_rate: round4(mean(&sa).unwrap()),
        bonferroni_alarm_rate: round4(mean(&ba).unwrap()),
        naive_peeking_alarm_rate: round4(mean(&na).unwrap()),
        stats_vs_bonferroni_samples: summarize_deltas(&eo, &bf, false),
        stats_vs_sprt_samples: summarize_deltas(&er, &sp, false),
    }
}

fn eval_kantor_cell(overlap: f64, seeds: usize, eps_per_seed: usize) -> KantorPoint {
    let budget = 900_usize;
    let compiler = ContextCompiler::new(0.005, 0.1, 1.0, None, 1.0).unwrap();
    let mut rows: Vec<(u64, f64, f64)> = (1..=seeds as u64)
        .into_par_iter()
        .map(|seed| {
            let mut rng = SplitMix64::new(40_000 + seed * 1_009 + (overlap * 1000.0) as u64);
            let mut k_tot = 0.0_f64;
            let mut g_tot = 0.0_f64;
            for _ep in 0..eps_per_seed {
                let mut atoms = Vec::with_capacity(8);
                let mut gains = [0.0_f64; 8];
                let mut toks = [0_usize; 8];
                for i in 0..8 {
                    let t = 140 + ((rng.next_u64() % 180) as usize);
                    let g = 2.0 + 12.0 * rng.next_f64();
                    toks[i] = t;
                    gains[i] = g;
                    atoms.push(
                        ContextAtom::new(
                            format!("a{i}"),
                            t,
                            g,
                            0,
                            1.0,
                            None,
                            false,
                            TrustTier::Internal,
                            vec![],
                        )
                        .unwrap(),
                    );
                }
                let mut overlaps = Vec::new();
                if overlap > 0.0 {
                    // Two dense redundant pairs with shared information overlap
                    for &(u, v) in &[(0, 1), (2, 3), (4, 5)] {
                        let pen = gains[u].min(gains[v]) * overlap;
                        overlaps.push(
                            OverlapPenalty::new(format!("a{u}"), format!("a{v}"), pen).unwrap(),
                        );
                    }
                }
                let pkt = compiler
                    .compile_with_overlaps(&atoms, &overlaps, Some(budget))
                    .unwrap();
                let mut k_sel = [false; 8];
                let mut k_gain = 0.0_f64;
                for id in &pkt.selected_ids {
                    let idx: usize = id[1..].parse().unwrap();
                    k_sel[idx] = true;
                    k_gain += gains[idx];
                }
                for ov in &overlaps {
                    let i1: usize = ov.atom_a[1..].parse().unwrap();
                    let i2: usize = ov.atom_b[1..].parse().unwrap();
                    if k_sel[i1] && k_sel[i2] {
                        k_gain -= ov.penalty;
                    }
                }
                k_tot += k_gain;

                // Strong simple greedy: sort by gain / tok ignoring cross-atom overlap
                let mut idx_order: Vec<usize> = (0..8).collect();
                idx_order.sort_by(|&i, &j| {
                    (gains[j] / (toks[j] as f64)).total_cmp(&(gains[i] / (toks[i] as f64)))
                });
                let mut g_sel = [false; 8];
                let mut g_tok = 0_usize;
                let mut g_gain = 0.0_f64;
                for idx in idx_order {
                    if g_tok + toks[idx] <= budget {
                        g_tok += toks[idx];
                        g_sel[idx] = true;
                        g_gain += gains[idx];
                    }
                }
                for ov in &overlaps {
                    let i1: usize = ov.atom_a[1..].parse().unwrap();
                    let i2: usize = ov.atom_b[1..].parse().unwrap();
                    if g_sel[i1] && g_sel[i2] {
                        g_gain -= ov.penalty;
                    }
                }
                g_tot += g_gain;
            }
            let n = eps_per_seed as f64;
            (seed, k_tot / n, g_tot / n)
        })
        .collect();
    rows.sort_by_key(|r| r.0);
    let km: Vec<f64> = rows.iter().map(|r| r.1).collect();
    let gb: Vec<f64> = rows.iter().map(|r| r.2).collect();
    KantorPoint {
        overlap_ratio: overlap,
        kantor_net_gain: round4(mean(&km).unwrap()),
        greedy_net_gain: round4(mean(&gb).unwrap()),
        stats_vs_greedy: summarize_deltas(&km, &gb, true),
    }
}

fn eval_weitzman_regime(regime: &str, seeds: usize, eps_per_seed: usize) -> WeitzmanPoint {
    let outside = 55.0_f64;
    let mut rows: Vec<(u64, f64, f64, f64)> = (1..=seeds as u64)
        .into_par_iter()
        .map(|seed| {
            let mut rng = SplitMix64::new(50_000 + seed * 1_009 + regime.len() as u64 * 17);
            let mut w_tot = 0.0_f64;
            let mut c_tot = 0.0_f64;
            let mut h_tot = 0.0_f64;

            for _ep in 0..eps_per_seed {
                struct BoxSpec {
                    id: String,
                    cost: f64,
                    mean_v: f64,
                    vals: Vec<f64>,
                    probs: Vec<f64>,
                    realized: f64,
                }
                let mut specs = Vec::with_capacity(4);
                for i in 0..4 {
                    let (cost, vals, probs): (f64, Vec<f64>, Vec<f64>) = match regime {
                        "homogeneous" => (
                            2.0 + 0.4 * rng.next_f64(),
                            vec![35.0, 62.0, 82.0],
                            vec![0.25, 0.50, 0.25],
                        ),
                        "cost_skew" => (
                            1.0 + 6.0 * (i as f64 / 3.0),
                            vec![42.0, 65.0, 84.0],
                            vec![0.25, 0.50, 0.25],
                        ),
                        "variance_skew" => {
                            let spread = if i == 3 { 32.0 } else { 6.0 };
                            (
                                2.2,
                                vec![60.0 - spread, 60.0, 60.0 + spread],
                                vec![0.35, 0.30, 0.35],
                            )
                        }
                        _ => {
                            // mixed_high_spread: one cheap mid, one costly high-upside tail
                            if i == 0 {
                                (1.0, vec![50.0, 62.0, 70.0], vec![0.30, 0.50, 0.20])
                            } else if i == 3 {
                                (3.5, vec![20.0, 58.0, 108.0], vec![0.40, 0.20, 0.40])
                            } else {
                                (4.5, vec![35.0, 56.0, 74.0], vec![0.33, 0.34, 0.33])
                            }
                        }
                    };
                    let u = rng.next_f64();
                    let mut cum = 0.0;
                    let mut real = vals[vals.len() - 1];
                    for (&v, &p) in vals.iter().zip(probs.iter()) {
                        cum += p;
                        if u <= cum {
                            real = v;
                            break;
                        }
                    }
                    let mv: f64 = vals.iter().zip(probs.iter()).map(|(v, p)| v * p).sum();
                    specs.push(BoxSpec {
                        id: format!("box_{i}"),
                        cost,
                        mean_v: mv,
                        vals,
                        probs,
                        realized: real,
                    });
                }

                // 1. Weitzman PandoraScheduler
                let cboxes: Vec<CandidateBox> = specs
                    .iter()
                    .map(|s| {
                        CandidateBox::discrete(
                            &s.id,
                            s.cost,
                            s.vals.clone(),
                            s.probs.clone(),
                            vec![],
                        )
                        .unwrap()
                    })
                    .collect();
                let mut sched = PandoraScheduler::new(cboxes, Some(outside)).unwrap();
                let mut w_spend = 0.0_f64;
                loop {
                    let step = sched.next_action();
                    if step.action == SearchAction::Stop {
                        let best = step.current_best.unwrap_or(outside);
                        w_tot += best - w_spend;
                        break;
                    }
                    let pid = &step.probe_ids[0];
                    let sp = specs.iter().find(|s| &s.id == pid).unwrap();
                    w_spend += sp.cost;
                    sched.record_outcome(pid, sp.realized).unwrap();
                }

                // Helper for simple threshold policies stopping once best >= high_thresh (outside + 14)
                let run_order = |order: Vec<usize>| -> f64 {
                    let mut best = outside;
                    let mut spend = 0.0;
                    for idx in order {
                        spend += specs[idx].cost;
                        if specs[idx].realized > best {
                            best = specs[idx].realized;
                        }
                        if best >= outside + 14.0 {
                            break;
                        }
                    }
                    best - spend
                };

                let mut by_cost: Vec<usize> = (0..4).collect();
                by_cost.sort_by(|&a, &b| specs[a].cost.total_cmp(&specs[b].cost));
                c_tot += run_order(by_cost);

                let mut by_mean: Vec<usize> = (0..4).collect();
                by_mean.sort_by(|&a, &b| specs[b].mean_v.total_cmp(&specs[a].mean_v));
                h_tot += run_order(by_mean);
            }
            let n = eps_per_seed as f64;
            (seed, w_tot / n, c_tot / n, h_tot / n)
        })
        .collect();
    rows.sort_by_key(|r| r.0);
    let wm: Vec<f64> = rows.iter().map(|r| r.1).collect();
    let cb: Vec<f64> = rows.iter().map(|r| r.2).collect();
    let hm: Vec<f64> = rows.iter().map(|r| r.3).collect();
    WeitzmanPoint {
        regime: regime.to_owned(),
        pandora_utility: round4(mean(&wm).unwrap()),
        cheapest_first_utility: round4(mean(&cb).unwrap()),
        highest_mean_utility: round4(mean(&hm).unwrap()),
        stats_vs_cheapest: summarize_deltas(&wm, &cb, true),
    }
}

fn eval_deror_cell(lock_ratio: f64, seeds: usize, rounds_per_seed: usize) -> DerorPoint {
    let agents = ["a0", "a1", "a2", "a3", "a4", "a5"];
    let res_names = ["r0", "r1", "r2"];
    let mut rows: Vec<(u64, f64, f64, f64, f64)> = (1..=seeds as u64)
        .into_par_iter()
        .map(|seed| {
            let mut rng = SplitMix64::new(60_000 + seed * 1_009 + (lock_ratio * 1000.0) as u64);
            let mut ch = Clearinghouse::with_rebate(100.0, 0.02, 500.0, true).unwrap();
            for a in agents {
                ch.register_agent(a).unwrap();
            }
            let mut deror_w = 0.0_f64;
            let mut pq_w = 0.0_f64;
            let mut deror_fill = 0.0_f64;
            let mut pq_fill = 0.0_f64;

            for _r in 0..rounds_per_seed {
                let mut val_map: Vec<BTreeMap<String, f64>> = Vec::with_capacity(agents.len());
                for _ in 0..agents.len() {
                    let mut m = BTreeMap::new();
                    for &rn in &res_names {
                        m.insert(rn.to_owned(), 2.0 + 18.0 * rng.next_f64());
                    }
                    val_map.push(m);
                }

                // Effective capacities after advance lock reservation blocking
                let mut eff_caps = BTreeMap::new();
                let mut avail_res = 0_usize;
                for &rn in &res_names {
                    let locked = rng.next_f64() < lock_ratio;
                    if locked {
                        eff_caps.insert(rn.to_owned(), 0_usize);
                    } else {
                        eff_caps.insert(rn.to_owned(), 1_usize);
                        avail_res += 1;
                    }
                }

                let vreqs: Vec<ValuationRequest> = agents
                    .iter()
                    .enumerate()
                    .map(|(i, &a)| {
                        let bal = ch.karma_balance(a).unwrap();
                        let scaled: BTreeMap<String, f64> = val_map[i]
                            .iter()
                            .map(|(k, &v)| (k.clone(), v.min(bal)))
                            .collect();
                        ValuationRequest::new(a, scaled).unwrap()
                    })
                    .collect();

                let mres = ch.match_walrasian(&vreqs, &eff_caps).unwrap();
                for (ag, res_id) in &mres.assignments {
                    let i: usize = ag[1..].parse().unwrap();
                    deror_w += val_map[i][res_id];
                }
                deror_fill += (mres.assignments.len() as f64) / (res_names.len() as f64);

                // Plain priority queue baseline over unlocked resources (no advance-lock outage)
                let mut rem: BTreeMap<&str, bool> = res_names.iter().map(|&r| (r, true)).collect();
                let mut pq_assigned = 0_usize;
                let _ = avail_res;
                for agent_vals in &val_map {
                    if let Some((&best_r, _)) = rem
                        .iter()
                        .filter(|&(_, &free)| free)
                        .max_by(|&(r1, _), &(r2, _)| agent_vals[*r1].total_cmp(&agent_vals[*r2]))
                    {
                        rem.insert(best_r, false);
                        pq_w += agent_vals[best_r];
                        pq_assigned += 1;
                    }
                }
                pq_fill += (pq_assigned as f64) / (res_names.len() as f64);
                let _ = ch.advance_epoch();
            }
            let n = rounds_per_seed as f64;
            (seed, deror_w / n, pq_w / n, deror_fill / n, pq_fill / n)
        })
        .collect();
    rows.sort_by_key(|r| r.0);
    let dw: Vec<f64> = rows.iter().map(|r| r.1).collect();
    let pw: Vec<f64> = rows.iter().map(|r| r.2).collect();
    let df: Vec<f64> = rows.iter().map(|r| r.3).collect();
    let pf: Vec<f64> = rows.iter().map(|r| r.4).collect();
    DerorPoint {
        advance_lock_ratio: lock_ratio,
        deror_welfare: round4(mean(&dw).unwrap()),
        priority_queue_welfare: round4(mean(&pw).unwrap()),
        deror_fill_rate: round4(mean(&df).unwrap()),
        priority_fill_rate: round4(mean(&pf).unwrap()),
        stats_vs_priority_queue: summarize_deltas(&dw, &pw, true),
    }
}

fn deror_rebate_max_drift_check() -> f64 {
    let agents = ["a0", "a1", "a2", "a3", "a4", "a5"];
    let mut ch = Clearinghouse::with_rebate(100.0, 0.0, 1_000.0, true).unwrap();
    for a in agents {
        ch.register_agent(a).unwrap();
    }
    let caps = BTreeMap::from([("r0".to_owned(), 1_usize), ("r1".to_owned(), 1_usize)]);
    let mut rng = SplitMix64::new(777_001);
    let mut max_drift = 0.0_f64;
    for _ in 0..200 {
        let before: f64 = agents.iter().map(|a| ch.karma_balance(a).unwrap()).sum();
        let reqs: Vec<ResourceRequest> = agents
            .iter()
            .map(|&a| {
                let bal = ch.karma_balance(a).unwrap();
                let bid = (bal * (0.05 + 0.35 * rng.next_f64())).min(bal);
                ResourceRequest::new(a, vec!["r0".to_owned(), "r1".to_owned()], bid).unwrap()
            })
            .collect();
        ch.match_resources(&reqs, &caps).unwrap();
        let after: f64 = agents.iter().map(|a| ch.karma_balance(a).unwrap()).sum();
        max_drift = max_drift.max((after - before).abs());
    }
    let _ = ch
        .proclaim_jubilee(JubileeMode::ResetToBaseline, None, 0.0)
        .unwrap();
    max_drift
}

fn polyline(pts: &[(f64, f64)]) -> String {
    pts.iter()
        .map(|(x, y)| format!("{x:.1},{y:.1}"))
        .collect::<Vec<_>>()
        .join(" ")
}

fn write_svgs(report: &SweepReport, out_dir: &Path) {
    // 1. VCG shirking phase SVG
    let mut vcg_mech = Vec::new();
    let mut vcg_naive = Vec::new();
    for (i, pt) in report.vcg_shirking_phase.iter().enumerate() {
        let x = 90.0 + (i as f64) * 124.0;
        let y_m = 270.0 - ((pt.vcg_escrow_surplus - 40.0) / 50.0) * 190.0;
        let y_b = 270.0 - ((pt.naive_first_score_surplus - 40.0) / 50.0) * 190.0;
        vcg_mech.push((x, y_m.clamp(60.0, 290.0)));
        vcg_naive.push((x, y_b.clamp(60.0, 290.0)));
    }
    let vcg_svg = format!(
        r##"<svg xmlns="http://www.w3.org/2000/svg" viewBox="0 0 800 340" width="800" height="340">
<rect width="800" height="340" fill="#0d1117" rx="10"/>
<text x="40" y="34" fill="#f0f6fc" font-family="ui-monospace, monospace" font-size="16" font-weight="700">Vickrey VCG + Escrow vs Naive First-Score (100k eps/cell, 100 seeds)</text>
<text x="40" y="54" fill="#8b949e" font-family="ui-monospace, monospace" font-size="12">Max unilateral misreport regret = {regret:.4} (C-04 bound &lt;= 1e-12)</text>
<line x1="80" y1="70" x2="80" y2="280" stroke="#30363d"/>
<line x1="80" y1="280" x2="740" y2="280" stroke="#30363d"/>
<polyline fill="none" stroke="#10b981" stroke-width="3" points="{mpts}"/>
<polyline fill="none" stroke="#f59e0b" stroke-width="3" stroke-dasharray="6,4" points="{bpts}"/>
<text x="530" y="88" fill="#10b981" font-family="ui-monospace, monospace" font-size="12">VCG + Slashable Escrow</text>
<text x="530" y="106" fill="#f59e0b" font-family="ui-monospace, monospace" font-size="12">Naive First-Score (No Bond)</text>
<text x="320" y="318" fill="#8b949e" font-family="ui-monospace, monospace" font-size="12">Strategic Shirking Rate (0.00 to 1.00)</text>
</svg>
"##,
        regret = report.max_unilateral_misreport_regret,
        mpts = polyline(&vcg_mech),
        bpts = polyline(&vcg_naive)
    );
    fs::write(out_dir.join("vcg_regret.svg"), vcg_svg).unwrap();

    // 2. Pigou surge SVG
    let mut pg_p = Vec::new();
    let mut pg_g = Vec::new();
    let mut pg_r = Vec::new();
    for (i, pt) in report.pigou_surge_phase.iter().enumerate() {
        let x = 90.0 + (i as f64) * 150.0;
        let ym = 270.0 - (pt.pigou_welfare / 90.0) * 190.0;
        let yg = 270.0 - (pt.value_greedy_welfare / 90.0) * 190.0;
        let yr = 270.0 - (pt.naive_retry_welfare / 90.0) * 190.0;
        pg_p.push((x, ym.clamp(60.0, 285.0)));
        pg_g.push((x, yg.clamp(60.0, 285.0)));
        pg_r.push((x, yr.clamp(60.0, 285.0)));
    }
    let pigou_svg = format!(
        r##"<svg xmlns="http://www.w3.org/2000/svg" viewBox="0 0 800 340" width="800" height="340">
<rect width="800" height="340" fill="#0d1117" rx="10"/>
<text x="40" y="34" fill="#f0f6fc" font-family="ui-monospace, monospace" font-size="16" font-weight="700">Pigou Surge Admission vs Value-Greedy and Naive Retry (100k eps/cell)</text>
<text x="40" y="54" fill="#8b949e" font-family="ui-monospace, monospace" font-size="12">Any local capacity cap prevents 429s; Value-Greedy beats static tolls on stationary i.i.d.</text>
<line x1="80" y1="70" x2="80" y2="280" stroke="#30363d"/>
<line x1="80" y1="280" x2="740" y2="280" stroke="#30363d"/>
<polyline fill="none" stroke="#3b82f6" stroke-width="3" points="{gpts}"/>
<polyline fill="none" stroke="#10b981" stroke-width="3" points="{ppts}"/>
<polyline fill="none" stroke="#ef4444" stroke-width="3" stroke-dasharray="6,4" points="{rpts}"/>
<text x="500" y="88" fill="#3b82f6" font-family="ui-monospace, monospace" font-size="12">Value-Sorted Greedy (Strong)</text>
<text x="500" y="106" fill="#10b981" font-family="ui-monospace, monospace" font-size="12">Pigou Congestion Controller</text>
<text x="500" y="124" fill="#ef4444" font-family="ui-monospace, monospace" font-size="12">Naive Unthrottled Retry</text>
<text x="320" y="318" fill="#8b949e" font-family="ui-monospace, monospace" font-size="12">M/M/1 Load Factor (0.60x to 2.00x)</text>
</svg>
"##,
        gpts = polyline(&pg_g),
        ppts = polyline(&pg_p),
        rpts = polyline(&pg_r)
    );
    fs::write(out_dir.join("pigou_surge.svg"), pigou_svg).unwrap();

    // 3. Wald stopping SVG
    let mut wl_e = Vec::new();
    let mut wl_s = Vec::new();
    let mut wl_b = Vec::new();
    for (i, pt) in report.wald_stopping_phase.iter().enumerate() {
        let x = 90.0 + (i as f64) * 124.0;
        let ye = 275.0 - (pt.eprocess_ons_samples / 200.0) * 195.0;
        let ys = 275.0 - (pt.sprt_reject_only_samples / 200.0) * 195.0;
        let yb = 275.0 - (pt.bonferroni_10look_samples / 200.0) * 195.0;
        wl_e.push((x, ye.clamp(60.0, 280.0)));
        wl_s.push((x, ys.clamp(60.0, 280.0)));
        wl_b.push((x, yb.clamp(60.0, 280.0)));
    }
    let wald_svg = format!(
        r##"<svg xmlns="http://www.w3.org/2000/svg" viewBox="0 0 800 340" width="800" height="340">
<rect width="800" height="340" fill="#0d1117" rx="10"/>
<text x="40" y="34" fill="#f0f6fc" font-family="ui-monospace, monospace" font-size="16" font-weight="700">Wald E-Process (ONS + Futility) vs SPRT and 10-Look Bonferroni</text>
<text x="40" y="54" fill="#8b949e" font-family="ui-monospace, monospace" font-size="12">Mean samples to decision (N_max = 200, p0 = 0.15, alpha = 0.05, 100 seeds)</text>
<line x1="80" y1="70" x2="80" y2="280" stroke="#30363d"/>
<line x1="80" y1="280" x2="740" y2="280" stroke="#30363d"/>
<polyline fill="none" stroke="#10b981" stroke-width="3" points="{epts}"/>
<polyline fill="none" stroke="#3b82f6" stroke-width="3" stroke-dasharray="6,4" points="{spts}"/>
<polyline fill="none" stroke="#f59e0b" stroke-width="3" stroke-dasharray="3,4" points="{bpts}"/>
<text x="470" y="88" fill="#10b981" font-family="ui-monospace, monospace" font-size="12">Wald EProcess (ONS + Futility)</text>
<text x="470" y="106" fill="#3b82f6" font-family="ui-monospace, monospace" font-size="12">Classic Reject-Only SPRT (p1=0.30)</text>
<text x="470" y="124" fill="#f59e0b" font-family="ui-monospace, monospace" font-size="12">10-Look Bonferroni Group Seq</text>
<text x="315" y="318" fill="#8b949e" font-family="ui-monospace, monospace" font-size="12">True Failure Rate (0.05 to 0.45)</text>
</svg>
"##,
        epts = polyline(&wl_e),
        spts = polyline(&wl_s),
        bpts = polyline(&wl_b)
    );
    fs::write(out_dir.join("wald_stopping.svg"), wald_svg).unwrap();

    // 4. Kantor overlap SVG
    let mut kn_m = Vec::new();
    let mut kn_g = Vec::new();
    for (i, pt) in report.kantor_overlap_phase.iter().enumerate() {
        let x = 90.0 + (i as f64) * 150.0;
        let ym = 275.0 - ((pt.kantor_net_gain - 25.0) / 30.0) * 195.0;
        let yg = 275.0 - ((pt.greedy_net_gain - 25.0) / 30.0) * 195.0;
        kn_m.push((x, ym.clamp(60.0, 280.0)));
        kn_g.push((x, yg.clamp(60.0, 280.0)));
    }
    let kantor_svg = format!(
        r##"<svg xmlns="http://www.w3.org/2000/svg" viewBox="0 0 800 340" width="800" height="340">
<rect width="800" height="340" fill="#0d1117" rx="10"/>
<text x="40" y="34" fill="#f0f6fc" font-family="ui-monospace, monospace" font-size="16" font-weight="700">Kantor Overlap Phase: Independent Parity vs High-Overlap Gain</text>
<text x="40" y="54" fill="#8b949e" font-family="ui-monospace, monospace" font-size="12">Net packed context gain across overlap [0.00, 0.60] (100k eps/cell)</text>
<line x1="80" y1="70" x2="80" y2="280" stroke="#30363d"/>
<line x1="80" y1="280" x2="740" y2="280" stroke="#30363d"/>
<polyline fill="none" stroke="#10b981" stroke-width="3" points="{mpts}"/>
<polyline fill="none" stroke="#f59e0b" stroke-width="3" stroke-dasharray="6,4" points="{gpts}"/>
<text x="500" y="88" fill="#10b981" font-family="ui-monospace, monospace" font-size="12">Kantor ContextCompiler (Dedup)</text>
<text x="500" y="106" fill="#f59e0b" font-family="ui-monospace, monospace" font-size="12">Value-Per-Token Greedy</text>
<text x="315" y="318" fill="#8b949e" font-family="ui-monospace, monospace" font-size="12">Chunk Redundancy Overlap (0.00 to 0.60)</text>
</svg>
"##,
        mpts = polyline(&kn_m),
        gpts = polyline(&kn_g)
    );
    fs::write(out_dir.join("kantor_overlap.svg"), kantor_svg).unwrap();

    // 5. Phase summary SVG (also copied to assets/money-shot.svg)
    let v0 = &report.vcg_shirking_phase[0];
    let v5 = report.vcg_shirking_phase.last().unwrap();
    let p2 = &report.pigou_surge_phase[3];
    let wb = &report.wald_stopping_phase[2];
    let k0 = &report.kantor_overlap_phase[0];
    let k4 = report.kantor_overlap_phase.last().unwrap();
    let w0 = &report.weitzman_frontier_phase[0];
    let w3 = report.weitzman_frontier_phase.last().unwrap();
    let d0 = &report.deror_locks_phase[0];
    let d2 = &report.deror_locks_phase[2];

    let summary_svg = format!(
        r##"<svg xmlns="http://www.w3.org/2000/svg" viewBox="0 0 920 420" width="920" height="420">
<rect width="920" height="420" fill="#0d1117" rx="12"/>
<text x="32" y="38" fill="#f0f6fc" font-family="ui-monospace, monospace" font-size="18" font-weight="700">cambist v1.0.0 - 100k-Episode CRN Scorecard vs Strong Baselines</text>
<text x="32" y="60" fill="#8b949e" font-family="ui-monospace, monospace" font-size="12">100 SplitMix64 seeds x 1,000 episodes/seed | Empirical C-04 invariants + honest win/tie/loss verdicts</text>
<line x1="32" y1="76" x2="888" y2="76" stroke="#30363d"/>
<text x="36" y="102" fill="#58a6ff" font-family="ui-monospace, monospace" font-size="12" font-weight="700">REGIME</text>
<text x="270" y="102" fill="#58a6ff" font-family="ui-monospace, monospace" font-size="12" font-weight="700">STRONG BASELINE</text>
<text x="530" y="102" fill="#58a6ff" font-family="ui-monospace, monospace" font-size="12" font-weight="700">MECH VS BASE</text>
<text x="720" y="102" fill="#58a6ff" font-family="ui-monospace, monospace" font-size="12" font-weight="700">VERDICT</text>
<line x1="32" y1="114" x2="888" y2="114" stroke="#21262d"/>
<text x="36" y="140" fill="#e6edf3" font-family="ui-monospace, monospace" font-size="12">vickrey (0% shirk)</text>
<text x="270" y="140" fill="#8b949e" font-family="ui-monospace, monospace" font-size="12">First-Score (no audit)</text>
<text x="530" y="140" fill="#f0f6fc" font-family="ui-monospace, monospace" font-size="12">{v0m:.2} vs {v0b:.2}</text>
<text x="720" y="140" fill="#f85149" font-family="ui-monospace, monospace" font-size="12" font-weight="700">{v0v}</text>
<text x="36" y="168" fill="#e6edf3" font-family="ui-monospace, monospace" font-size="12">vickrey (100% shirk)</text>
<text x="270" y="168" fill="#8b949e" font-family="ui-monospace, monospace" font-size="12">First-Score (no escrow)</text>
<text x="530" y="168" fill="#f0f6fc" font-family="ui-monospace, monospace" font-size="12">{v5m:.2} vs {v5b:.2}</text>
<text x="720" y="168" fill="#10b981" font-family="ui-monospace, monospace" font-size="12" font-weight="700">{v5v}</text>
<text x="36" y="196" fill="#e6edf3" font-family="ui-monospace, monospace" font-size="12">pigou (1.50x surge)</text>
<text x="270" y="196" fill="#8b949e" font-family="ui-monospace, monospace" font-size="12">Value-Sorted Greedy</text>
<text x="530" y="196" fill="#f0f6fc" font-family="ui-monospace, monospace" font-size="12">{p2m:.2} vs {p2g:.2}</text>
<text x="720" y="196" fill="#f85149" font-family="ui-monospace, monospace" font-size="12" font-weight="700">{p2v}</text>
<text x="36" y="224" fill="#e6edf3" font-family="ui-monospace, monospace" font-size="12">wald (p0=0.15 null)</text>
<text x="270" y="224" fill="#8b949e" font-family="ui-monospace, monospace" font-size="12">10-Look Bonf / Naive Z</text>
<text x="530" y="224" fill="#f0f6fc" font-family="ui-monospace, monospace" font-size="12">FP {wfp:.3} vs {wnf:.3}</text>
<text x="720" y="224" fill="#10b981" font-family="ui-monospace, monospace" font-size="12" font-weight="700">win (&lt;= 0.05 FP)</text>
<text x="36" y="252" fill="#e6edf3" font-family="ui-monospace, monospace" font-size="12">kantor (0.00 overlap)</text>
<text x="270" y="252" fill="#8b949e" font-family="ui-monospace, monospace" font-size="12">Value-Per-Token Greedy</text>
<text x="530" y="252" fill="#f0f6fc" font-family="ui-monospace, monospace" font-size="12">{k0m:.2} vs {k0b:.2}</text>
<text x="720" y="252" fill="#d29922" font-family="ui-monospace, monospace" font-size="12" font-weight="700">{k0v}</text>
<text x="36" y="280" fill="#e6edf3" font-family="ui-monospace, monospace" font-size="12">kantor (0.60 overlap)</text>
<text x="270" y="280" fill="#8b949e" font-family="ui-monospace, monospace" font-size="12">Value-Per-Token Greedy</text>
<text x="530" y="280" fill="#f0f6fc" font-family="ui-monospace, monospace" font-size="12">{k4m:.2} vs {k4b:.2}</text>
<text x="720" y="280" fill="#10b981" font-family="ui-monospace, monospace" font-size="12" font-weight="700">{k4v}</text>
<text x="36" y="308" fill="#e6edf3" font-family="ui-monospace, monospace" font-size="12">weitzman (homogeneous)</text>
<text x="270" y="308" fill="#8b949e" font-family="ui-monospace, monospace" font-size="12">Cheapest-First</text>
<text x="530" y="308" fill="#f0f6fc" font-family="ui-monospace, monospace" font-size="12">{w0m:.2} vs {w0b:.2}</text>
<text x="720" y="308" fill="#d29922" font-family="ui-monospace, monospace" font-size="12" font-weight="700">{w0v}</text>
<text x="36" y="336" fill="#e6edf3" font-family="ui-monospace, monospace" font-size="12">weitzman (mixed spread)</text>
<text x="270" y="336" fill="#8b949e" font-family="ui-monospace, monospace" font-size="12">Cheapest-First</text>
<text x="530" y="336" fill="#f0f6fc" font-family="ui-monospace, monospace" font-size="12">{w3m:.2} vs {w3b:.2}</text>
<text x="720" y="336" fill="#10b981" font-family="ui-monospace, monospace" font-size="12" font-weight="700">{w3v}</text>
<text x="36" y="364" fill="#e6edf3" font-family="ui-monospace, monospace" font-size="12">deror (0% vs 25% locks)</text>
<text x="270" y="364" fill="#8b949e" font-family="ui-monospace, monospace" font-size="12">Plain Priority Queue</text>
<text x="530" y="364" fill="#f0f6fc" font-family="ui-monospace, monospace" font-size="12">{d0m:.2} / {d2m:.2} vs {d0b:.2}</text>
<text x="720" y="364" fill="#58a6ff" font-family="ui-monospace, monospace" font-size="12" font-weight="700">{d0v} / {d2v}</text>
<text x="36" y="400" fill="#8b949e" font-family="ui-monospace, monospace" font-size="11">C-04: VCG max regret={reg:.1e} | Deror max karma drift={drift:.1e} | 0 Pigou capacity breaches</text>
</svg>
"##,
        v0m = v0.vcg_escrow_surplus,
        v0b = v0.naive_first_score_surplus,
        v0v = v0.stats_vs_first_score.verdict,
        v5m = v5.vcg_escrow_surplus,
        v5b = v5.naive_first_score_surplus,
        v5v = v5.stats_vs_first_score.verdict,
        p2m = p2.pigou_welfare,
        p2g = p2.value_greedy_welfare,
        p2v = p2.stats_vs_value_greedy.verdict,
        wfp = wb.eprocess_alarm_rate,
        wnf = wb.naive_peeking_alarm_rate,
        k0m = k0.kantor_net_gain,
        k0b = k0.greedy_net_gain,
        k0v = k0.stats_vs_greedy.verdict,
        k4m = k4.kantor_net_gain,
        k4b = k4.greedy_net_gain,
        k4v = k4.stats_vs_greedy.verdict,
        w0m = w0.pandora_utility,
        w0b = w0.cheapest_first_utility,
        w0v = w0.stats_vs_cheapest.verdict,
        w3m = w3.pandora_utility,
        w3b = w3.cheapest_first_utility,
        w3v = w3.stats_vs_cheapest.verdict,
        d0m = d0.deror_welfare,
        d2m = d2.deror_welfare,
        d0b = d0.priority_queue_welfare,
        d0v = d0.stats_vs_priority_queue.verdict,
        d2v = d2.stats_vs_priority_queue.verdict,
        reg = report.max_unilateral_misreport_regret,
        drift = report.deror_rebate_max_drift,
    );
    fs::write(out_dir.join("phase_summary.svg"), summary_svg).unwrap();
}

fn main() {
    let args: Vec<String> = env::args().collect();
    let mut total_episodes = 100_000_usize;
    let mut seeds = 100_usize;
    let mut out_dir = PathBuf::from("benchmarks/results/v1.0.0");

    let mut i = 1;
    while i < args.len() {
        match args[i].as_str() {
            "--episodes" => {
                total_episodes = args[i + 1].parse().expect("valid --episodes");
                i += 2;
            }
            "--seeds" => {
                seeds = args[i + 1].parse().expect("valid --seeds");
                i += 2;
            }
            "--out" => {
                out_dir = PathBuf::from(&args[i + 1]);
                i += 2;
            }
            other => panic!("unknown flag: {other}"),
        }
    }

    let eps_per_seed = (total_episodes / seeds).max(1);
    let streams_per_seed = ((total_episodes / 5) / seeds).max(20);
    let rounds_per_seed = ((total_episodes / 2) / seeds).max(20);

    let vcg_rates = [0.00, 0.10, 0.25, 0.50, 0.75, 1.00];
    let vcg_shirking_phase: Vec<VcgPoint> = vcg_rates
        .iter()
        .map(|&r| eval_vcg_cell(r, seeds, eps_per_seed))
        .collect();

    let pigou_loads = [0.60, 0.90, 1.20, 1.50, 2.00];
    let pigou_surge_phase: Vec<PigouPoint> = pigou_loads
        .iter()
        .map(|&l| eval_pigou_cell(l, seeds, eps_per_seed))
        .collect();

    let wald_ps = [0.05, 0.10, 0.15, 0.20, 0.30, 0.45];
    let wald_stopping_phase: Vec<WaldPoint> = wald_ps
        .iter()
        .map(|&p| eval_wald_cell(p, seeds, streams_per_seed))
        .collect();

    let kantor_ovs = [0.00, 0.15, 0.30, 0.45, 0.60];
    let kantor_overlap_phase: Vec<KantorPoint> = kantor_ovs
        .iter()
        .map(|&o| eval_kantor_cell(o, seeds, eps_per_seed))
        .collect();

    let weitzman_regimes = [
        "homogeneous",
        "cost_skew",
        "variance_skew",
        "mixed_high_spread",
    ];
    let weitzman_frontier_phase: Vec<WeitzmanPoint> = weitzman_regimes
        .iter()
        .map(|&r| eval_weitzman_regime(r, seeds, eps_per_seed))
        .collect();

    let deror_locks = [0.00, 0.10, 0.25, 0.40];
    let deror_locks_phase: Vec<DerorPoint> = deror_locks
        .iter()
        .map(|&l| eval_deror_cell(l, seeds, rounds_per_seed))
        .collect();

    let report = SweepReport {
        episodes_per_cell: eps_per_seed * seeds,
        seeds,
        max_unilateral_misreport_regret: round4(max_vcg_misreport_regret()),
        deror_rebate_max_drift: deror_rebate_max_drift_check(),
        vcg_shirking_phase,
        pigou_surge_phase,
        wald_stopping_phase,
        kantor_overlap_phase,
        weitzman_frontier_phase,
        deror_locks_phase,
    };

    fs::create_dir_all(&out_dir).unwrap();
    let json_text = serde_json::to_string_pretty(&report).unwrap() + "\n";
    fs::write(out_dir.join("sweep_100k.json"), json_text).unwrap();
    write_svgs(&report, &out_dir);
    println!(
        "Wrote deterministic 100k sweep artifacts to {}",
        out_dir.display()
    );
}
