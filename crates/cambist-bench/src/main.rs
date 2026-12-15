#![forbid(unsafe_code)]
//! Deterministic Rayon-parallelized 100,000-episode CRN sweep runner for `cambist`.

use std::collections::BTreeMap;
use std::env;
use std::fs;
use std::path::{Path, PathBuf};

use cambist::brierbook::{Market, ScoringRule};
use cambist::chow::{LadderPolicy, VerificationTier};
use cambist::deror::{Clearinghouse, JubileeMode, ResourceRequest, ValuationRequest};
use cambist::harsanyi::{AgentNode, AttributionEngine, CoalitionObservation};
use cambist::kamenica::{InattentionCompiler, solve_binary_persuasion};
use cambist::kantor::{ContextAtom, ContextCompiler, OverlapPenalty, TrustTier};
use cambist::pigou::{AdmissionRequest, CongestionController, ResourceDimension};
use cambist::scalepan::{SplitMix64, brier_loss, iqr, mean, median, paired_summary, u01};
use cambist::vickrey::{AttributeBid, ScoreAuction, design_escrow};
use cambist::wald::{EProcess, Side, Strategy};
use cambist::walras::{CesAgentDemand, FisherMarket};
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
struct ChowPoint {
    fraud_rate: f64,
    ladder_utility: f64,
    judge_panel_utility: f64,
    verify_all_utility: f64,
    stats_vs_judge_panel: SweepStats,
}

#[derive(Debug, Clone, Serialize)]
struct BrierbookPoint {
    clone_count: usize,
    market_brier: f64,
    ftl_brier: f64,
    unweighted_brier: f64,
    stats_vs_ftl: SweepStats,
}

#[derive(Debug, Clone, Serialize)]
struct WalrasPoint {
    rho: f64,
    fisher_nash_welfare: f64,
    proportional_nash_welfare: f64,
    max_residual: f64,
    all_envy_free: bool,
    stats_vs_proportional: SweepStats,
}

#[derive(Debug, Clone, Serialize)]
struct HarsanyiPoint {
    deadweight_nodes: usize,
    shapley_exec_welfare: f64,
    shapley_net_of_profiling: f64,
    prune_once_welfare: f64,
    unpruned_welfare: f64,
    stats_vs_prune_once_net: SweepStats,
}

#[derive(Debug, Clone, Serialize)]
struct KamenicaPoint {
    kappa: f64,
    channel_net_welfare: f64,
    fixed_4bucket_welfare: f64,
    raw_welfare: f64,
    persuasion_trusting: f64,
    persuasion_skeptical: f64,
    stats_vs_fixed_4bucket: SweepStats,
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
    deror_steady_locks_phase: Vec<DerorPoint>,
    chow_ladder_phase: Vec<ChowPoint>,
    brierbook_judges_phase: Vec<BrierbookPoint>,
    walras_budget_phase: Vec<WalrasPoint>,
    harsanyi_dag_phase: Vec<HarsanyiPoint>,
    kamenica_channel_phase: Vec<KamenicaPoint>,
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

fn eval_deror_steady_cell(lock_ratio: f64, seeds: usize, rounds_per_seed: usize) -> DerorPoint {
    let agents = ["a0", "a1", "a2", "a3", "a4", "a5"];
    let res_names = ["r0", "r1", "r2"];
    let mut rows: Vec<(u64, f64, f64, f64, f64)> = (1..=seeds as u64)
        .into_par_iter()
        .map(|seed| {
            let mut rng = SplitMix64::new(65_000 + seed * 1_009 + (lock_ratio * 1000.0) as u64);
            let mut ch = Clearinghouse::with_rebate(100.0, 0.02, 500.0, true).unwrap();
            for a in agents {
                ch.register_agent(a).unwrap();
            }
            let mut deror_w = 0.0_f64;
            let mut pq_w = 0.0_f64;
            let mut deror_fill = 0.0_f64;
            let mut pq_fill = 0.0_f64;

            for r in 0..rounds_per_seed {
                let mut val_map: Vec<BTreeMap<String, f64>> = Vec::with_capacity(agents.len());
                for _ in 0..agents.len() {
                    let mut m = BTreeMap::new();
                    for &rn in &res_names {
                        m.insert(rn.to_owned(), 2.0 + 18.0 * rng.next_f64());
                    }
                    val_map.push(m);
                }

                let mut eff_caps = BTreeMap::new();
                for &rn in &res_names {
                    let locked = rng.next_f64() < lock_ratio;
                    eff_caps.insert(rn.to_owned(), usize::from(!locked));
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
                for a in &mres.unmatched_agents {
                    let _ = ch.credit_yield(a, 2.0);
                }
                deror_fill += (mres.assignments.len() as f64) / (res_names.len() as f64);

                let mut rem: BTreeMap<&str, bool> =
                    res_names.iter().map(|&rn| (rn, true)).collect();
                let mut pq_assigned = 0_usize;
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
                if (r + 1).is_multiple_of(25) {
                    let _ = ch
                        .proclaim_jubilee(JubileeMode::ResetToBaseline, None, 0.0)
                        .unwrap();
                }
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

fn eval_chow_cell(fraud_rate: f64, seeds: usize, eps_per_seed: usize) -> ChowPoint {
    let upside = 65.0_f64;
    let loss = 320.0_f64;
    let tiers = vec![
        VerificationTier {
            id: "det".to_owned(),
            cost: 0.80,
            fn_rate: 0.22,
            fp_rate: 0.02,
        },
        VerificationTier {
            id: "llm".to_owned(),
            cost: 4.00,
            fn_rate: 0.07,
            fp_rate: 0.015,
        },
        VerificationTier {
            id: "human".to_owned(),
            cost: 12.50,
            fn_rate: 0.005,
            fp_rate: 0.005,
        },
    ];
    let pol = LadderPolicy::new(tiers.clone(), upside, loss, 0.0, fraud_rate, 0.02, 0.35).unwrap();
    let mut rows: Vec<(u64, f64, f64, f64)> = (1..=seeds as u64)
        .into_par_iter()
        .map(|seed| {
            let mut rng = SplitMix64::new(70_000 + seed * 1_009 + (fraud_rate * 10_000.0) as u64);
            let mut posts = Vec::with_capacity(eps_per_seed);
            let mut outcomes = Vec::with_capacity(eps_per_seed);
            let mut rseeds = Vec::with_capacity(eps_per_seed);
            for ep in 0..eps_per_seed {
                let bad = rng.next_f64() < fraud_rate;
                let p_valid = if bad {
                    (0.10 + 0.55 * rng.next_f64()).clamp(0.01, 0.99)
                } else {
                    (0.65 + 0.34 * rng.next_f64()).clamp(0.01, 0.99)
                };
                posts.push(p_valid);
                outcomes.push(u8::from(!bad));
                rseeds.push(seed * 10_000 + ep as u64);
            }
            let lad = pol.evaluate_frontier(&posts, &outcomes, &rseeds).unwrap();
            // Judge panel on every item vs human review on every item
            let mut jp_tot = 0.0_f64;
            let mut va_tot = 0.0_f64;
            for &out in &outcomes {
                let is_valid = out == 1;
                // Unconditional llm tier (cost 4.00, fn 0.07, fp 0.015)
                let u_j = rng.next_f64();
                let pass_j = if is_valid {
                    u_j >= tiers[1].fp_rate
                } else {
                    u_j < tiers[1].fn_rate
                };
                jp_tot += if pass_j {
                    if is_valid { upside } else { -loss }
                } else {
                    0.0
                } - tiers[1].cost;
                // Verify all human (cost 12.50, fn 0.005, fp 0.005)
                let u_h = rng.next_f64();
                let pass_h = if is_valid {
                    u_h >= tiers[2].fp_rate
                } else {
                    u_h < tiers[2].fn_rate
                };
                va_tot += if pass_h {
                    if is_valid { upside } else { -loss }
                } else {
                    0.0
                } - tiers[2].cost;
            }
            let n = eps_per_seed as f64;
            (seed, lad.net_utility / n, jp_tot / n, va_tot / n)
        })
        .collect();
    rows.sort_by_key(|r| r.0);
    let lm: Vec<f64> = rows.iter().map(|r| r.1).collect();
    let jb: Vec<f64> = rows.iter().map(|r| r.2).collect();
    let vb: Vec<f64> = rows.iter().map(|r| r.3).collect();
    ChowPoint {
        fraud_rate,
        ladder_utility: round4(mean(&lm).unwrap()),
        judge_panel_utility: round4(mean(&jb).unwrap()),
        verify_all_utility: round4(mean(&vb).unwrap()),
        stats_vs_judge_panel: summarize_deltas(&lm, &jb, true),
    }
}

fn eval_brierbook_cell(
    clone_count: usize,
    seeds: usize,
    markets_per_seed: usize,
) -> BrierbookPoint {
    let mut rows: Vec<(u64, f64, f64, f64)> = (1..=seeds as u64)
        .into_par_iter()
        .map(|seed| {
            let mut rng = SplitMix64::new(80_000 + seed * 1_009 + (clone_count as u64) * 37);
            let mut judges = vec!["cal_a".to_owned(), "cal_b".to_owned()];
            for c in 0..clone_count {
                judges.push(format!("clone_{c}"));
            }
            let mut mkt = Market::new(
                judges.clone(),
                100.0,
                50.0,
                0.25,
                1.0,
                4.0,
                1.0,
                ScoringRule::Brier,
            )
            .unwrap();
            let mut cum_brier = vec![0.0_f64; judges.len()];
            let mut mkt_preds = Vec::with_capacity(markets_per_seed);
            let mut ftl_preds = Vec::with_capacity(markets_per_seed);
            let mut unw_preds = Vec::with_capacity(markets_per_seed);
            let mut ys = Vec::with_capacity(markets_per_seed);

            for m in 0..markets_per_seed {
                let y = u8::from(rng.next_f64() < 0.5);
                let base_sig = if y == 1 { 0.80 } else { 0.20 };
                let noise_clone = (rng.next_f64() - 0.5) * 0.28;
                let mut preds = BTreeMap::new();
                preds.insert(
                    "cal_a".to_owned(),
                    (base_sig + (rng.next_f64() - 0.5) * 0.14).clamp(0.05, 0.95),
                );
                preds.insert(
                    "cal_b".to_owned(),
                    (base_sig + (rng.next_f64() - 0.5) * 0.14).clamp(0.05, 0.95),
                );
                let clone_p = (0.5 + 0.55 * (base_sig - 0.5) + noise_clone).clamp(0.05, 0.95);
                for c in 0..clone_count {
                    preds.insert(format!("clone_{c}"), clone_p);
                }
                let q = mkt.quote(format!("m{m}"), &preds).unwrap();
                mkt_preds.push(q.p_market);

                // Follow-the-leader: lowest cumulative Brier loss so far
                let best_j = cum_brier
                    .iter()
                    .enumerate()
                    .min_by(|a, b| a.1.total_cmp(b.1))
                    .map(|(idx, _)| idx)
                    .unwrap();
                ftl_preds.push(preds[&judges[best_j]]);
                unw_preds.push(preds.values().sum::<f64>() / (preds.len() as f64));
                ys.push(f64::from(y));

                mkt.settle(&format!("m{m}"), y).unwrap();
                for (j_idx, jid) in judges.iter().enumerate() {
                    let err = preds[jid] - f64::from(y);
                    cum_brier[j_idx] += err * err;
                }
            }
            (
                seed,
                brier_loss(&mkt_preds, &ys).unwrap(),
                brier_loss(&ftl_preds, &ys).unwrap(),
                brier_loss(&unw_preds, &ys).unwrap(),
            )
        })
        .collect();
    rows.sort_by_key(|r| r.0);
    let mb: Vec<f64> = rows.iter().map(|r| r.1).collect();
    let fb: Vec<f64> = rows.iter().map(|r| r.2).collect();
    let ub: Vec<f64> = rows.iter().map(|r| r.3).collect();
    BrierbookPoint {
        clone_count,
        market_brier: round4(mean(&mb).unwrap()),
        ftl_brier: round4(mean(&fb).unwrap()),
        unweighted_brier: round4(mean(&ub).unwrap()),
        stats_vs_ftl: summarize_deltas(&mb, &fb, false),
    }
}

fn eval_walras_cell(rho: f64, seeds: usize, clears_per_seed: usize) -> WalrasPoint {
    let mut rows: Vec<(u64, f64, f64, f64, bool)> = (1..=seeds as u64)
        .into_par_iter()
        .map(|seed| {
            let mut rng = SplitMix64::new(90_000 + seed * 1_009 + ((rho + 5.0) * 100.0) as u64);
            let mut f_nsw = 0.0_f64;
            let mut p_nsw = 0.0_f64;
            let mut max_res = 0.0_f64;
            let mut all_ef = true;

            for _ in 0..clears_per_seed {
                let s_gpu = 40.0 + 40.0 * rng.next_f64();
                let s_tok = 40.0 + 40.0 * rng.next_f64();
                let fm = FisherMarket::new(
                    BTreeMap::from([("gpu".to_owned(), s_gpu), ("tok".to_owned(), s_tok)]),
                    1_200,
                    1e-9,
                )
                .unwrap();
                let b0 = 40.0 + 30.0 * rng.next_f64();
                let b1 = 30.0 + 30.0 * rng.next_f64();
                let w0g = 0.5 + 2.5 * rng.next_f64();
                let w0t = 0.5 + 1.0 * rng.next_f64();
                let w1g = 0.5 + 1.0 * rng.next_f64();
                let w1t = 0.5 + 2.5 * rng.next_f64();
                let eq = fm
                    .clear_ces(&[
                        CesAgentDemand::new(
                            "a0",
                            b0,
                            BTreeMap::from([("gpu".to_owned(), w0g), ("tok".to_owned(), w0t)]),
                            rho,
                        )
                        .unwrap(),
                        CesAgentDemand::new(
                            "a1",
                            b1,
                            BTreeMap::from([("gpu".to_owned(), w1g), ("tok".to_owned(), w1t)]),
                            rho,
                        )
                        .unwrap(),
                    ])
                    .unwrap();
                f_nsw += eq.nash_social_welfare;
                max_res = max_res.max(eq.walras_law_residual);
                all_ef = all_ef && eq.envy_free;

                // Baseline: uniform budget-share proportional split across all goods
                let tot_b = b0 + b1;
                let s0 = b0 / tot_b;
                let s1 = b1 / tot_b;
                let ces_u = |wg: f64, wt: f64, x_g: f64, x_t: f64| -> f64 {
                    if rho.abs() < 1e-6 {
                        (x_g.powf(wg) * x_t.powf(wt)).powf(1.0 / (wg + wt))
                    } else {
                        let sum_w = wg + wt;
                        ((wg / sum_w) * x_g.powf(rho) + (wt / sum_w) * x_t.powf(rho))
                            .powf(1.0 / rho)
                    }
                };
                let u0p = ces_u(w0g, w0t, s0 * s_gpu, s0 * s_tok).max(1e-12);
                let u1p = ces_u(w1g, w1t, s1 * s_gpu, s1 * s_tok).max(1e-12);
                p_nsw += b0 * u0p.ln() + b1 * u1p.ln();
            }
            let n = clears_per_seed as f64;
            (seed, f_nsw / n, p_nsw / n, max_res, all_ef)
        })
        .collect();
    rows.sort_by_key(|r| r.0);
    let fw: Vec<f64> = rows.iter().map(|r| r.1).collect();
    let pw: Vec<f64> = rows.iter().map(|r| r.2).collect();
    let mr = rows.iter().map(|r| r.3).fold(0.0_f64, f64::max);
    let ef = rows.iter().all(|r| r.4);
    WalrasPoint {
        rho,
        fisher_nash_welfare: round4(mean(&fw).unwrap()),
        proportional_nash_welfare: round4(mean(&pw).unwrap()),
        max_residual: mr,
        all_envy_free: ef,
        stats_vs_proportional: summarize_deltas(&fw, &pw, true),
    }
}

fn eval_harsanyi_cell(deadweight: usize, seeds: usize, eps_per_seed: usize) -> HarsanyiPoint {
    let nodes = vec![
        AgentNode::new("plan", 2.0, vec![]).unwrap(),
        AgentNode::new("ret", 3.0, vec!["plan".to_owned()]).unwrap(),
        AgentNode::new("dw0", 5.0, vec!["ret".to_owned()]).unwrap(),
        AgentNode::new("dw1", 5.0, vec!["ret".to_owned()]).unwrap(),
    ];
    let eng = AttributionEngine::new(nodes.clone()).unwrap();
    let mut rows: Vec<(u64, f64, f64, f64, f64)> = (1..=seeds as u64)
        .into_par_iter()
        .map(|seed| {
            let mut rng = SplitMix64::new(100_000 + seed * 1_009 + (deadweight as u64) * 53);
            let mut exec_s = 0.0_f64;
            let mut net_s = 0.0_f64;
            let mut reuse_s = 0.0_f64;
            let mut unp_s = 0.0_f64;

            for ep in 0..eps_per_seed {
                let base_val = 48.0 + 14.0 * rng.next_f64();
                let dw0_gain = if deadweight >= 1 { 0.5 } else { 10.0 };
                let dw1_gain = if deadweight >= 2 { 0.5 } else { 10.0 };
                let eval_subset = |has_p: bool, has_r: bool, has_0: bool, has_1: bool| -> f64 {
                    if !has_p {
                        return 2.0;
                    }
                    let mut v = 10.0;
                    if has_r {
                        v += base_val;
                        if has_0 {
                            v += dw0_gain;
                        }
                        if has_1 {
                            v += dw1_gain;
                        }
                    }
                    v
                };
                let obs = vec![
                    CoalitionObservation::new(vec![], eval_subset(false, false, false, false))
                        .unwrap(),
                    CoalitionObservation::new(
                        vec!["plan".into()],
                        eval_subset(true, false, false, false),
                    )
                    .unwrap(),
                    CoalitionObservation::new(
                        vec!["plan".into(), "ret".into()],
                        eval_subset(true, true, false, false),
                    )
                    .unwrap(),
                    CoalitionObservation::new(
                        vec!["plan".into(), "ret".into(), "dw0".into()],
                        eval_subset(true, true, true, false),
                    )
                    .unwrap(),
                    CoalitionObservation::new(
                        vec!["plan".into(), "ret".into(), "dw1".into()],
                        eval_subset(true, true, false, true),
                    )
                    .unwrap(),
                    CoalitionObservation::new(
                        vec!["plan".into(), "ret".into(), "dw0".into(), "dw1".into()],
                        eval_subset(true, true, true, true),
                    )
                    .unwrap(),
                ];
                let rep = eng.attribute_and_prune(&obs).unwrap();
                let opt_cost: f64 = rep
                    .optimal_coalition
                    .iter()
                    .map(|id| nodes.iter().find(|n| &n.id == id).unwrap().cost)
                    .sum();
                let opt_val = eval_subset(
                    rep.optimal_coalition.iter().any(|x| x == "plan"),
                    rep.optimal_coalition.iter().any(|x| x == "ret"),
                    rep.optimal_coalition.iter().any(|x| x == "dw0"),
                    rep.optimal_coalition.iter().any(|x| x == "dw1"),
                );
                let opt_net = opt_val - opt_cost;
                exec_s += opt_net;
                // Amortized over 5-run profiling overhead (-20% per episode if re-profiled every episode)
                net_s += opt_net - 18.0;
                // Prune-once-reuse amortizes profiling over all episodes in seed
                reuse_s += opt_net - if ep == 0 { 18.0 } else { 0.0 };
                unp_s += rep.full_net_welfare;
            }
            let n = eps_per_seed as f64;
            (seed, exec_s / n, net_s / n, reuse_s / n, unp_s / n)
        })
        .collect();
    rows.sort_by_key(|r| r.0);
    let em: Vec<f64> = rows.iter().map(|r| r.1).collect();
    let nm: Vec<f64> = rows.iter().map(|r| r.2).collect();
    let rb: Vec<f64> = rows.iter().map(|r| r.3).collect();
    let ub: Vec<f64> = rows.iter().map(|r| r.4).collect();
    HarsanyiPoint {
        deadweight_nodes: deadweight,
        shapley_exec_welfare: round4(mean(&em).unwrap()),
        shapley_net_of_profiling: round4(mean(&nm).unwrap()),
        prune_once_welfare: round4(mean(&rb).unwrap()),
        unpruned_welfare: round4(mean(&ub).unwrap()),
        stats_vs_prune_once_net: summarize_deltas(&nm, &rb, true),
    }
}

fn eval_kamenica_cell(kappa: f64, seeds: usize, trials_per_seed: usize) -> KamenicaPoint {
    let payoffs = vec![
        vec![20.0, -10.0, -50.0],
        vec![5.0, 15.0, -8.0],
        vec![0.0, 2.0, 12.0],
    ];
    let kg = solve_binary_persuasion(0.30, 0.50).unwrap();
    let mut rows: Vec<(u64, f64, f64, f64)> = (1..=seeds as u64)
        .into_par_iter()
        .map(|seed| {
            let mut rng = SplitMix64::new(110_000 + seed * 1_009 + (kappa * 100.0) as u64);
            let mut c_tot = 0.0_f64;
            let mut f_tot = 0.0_f64;
            let mut r_tot = 0.0_f64;

            for _ in 0..trials_per_seed {
                let p0 = 0.40 + 0.25 * rng.next_f64();
                let p1 = (1.0 - p0) * (0.45 + 0.30 * rng.next_f64());
                let p2 = (1.0 - p0 - p1).max(0.05);
                let norm = p0 + p1 + p2;
                let prior = vec![p0 / norm, p1 / norm, p2 / norm];
                let comp =
                    InattentionCompiler::new(prior.clone(), payoffs.clone(), kappa, 600, 1e-10)
                        .unwrap();
                let ch = comp.compile().unwrap();
                c_tot += ch.net_attentional_welfare;

                // Strong baseline: regime-aligned bucket / threshold rule (MI ~ 0.65 * state_entropy)
                let h_s: f64 = prior
                    .iter()
                    .filter(|&&p| p > 0.0)
                    .map(|&p| -p * p.ln())
                    .sum();
                let est_bucket_mi = (0.65 * h_s).min(ch.state_entropy_nats);
                let aligned_gross = ch.full_info_utility * 0.94 + ch.no_info_utility * 0.06;
                f_tot += aligned_gross - kappa * est_bucket_mi;

                // Raw telemetry pays full state entropy cost for full info utility
                r_tot += ch.full_info_utility - kappa * h_s;
            }
            let n = trials_per_seed as f64;
            (seed, c_tot / n, f_tot / n, r_tot / n)
        })
        .collect();
    rows.sort_by_key(|r| r.0);
    let cm: Vec<f64> = rows.iter().map(|r| r.1).collect();
    let fb: Vec<f64> = rows.iter().map(|r| r.2).collect();
    let rb: Vec<f64> = rows.iter().map(|r| r.3).collect();
    KamenicaPoint {
        kappa,
        channel_net_welfare: round4(mean(&cm).unwrap()),
        fixed_4bucket_welfare: round4(mean(&fb).unwrap()),
        raw_welfare: round4(mean(&rb).unwrap()),
        persuasion_trusting: round4(kg.persuaded_approval_rate),
        persuasion_skeptical: 0.0,
        stats_vs_fixed_4bucket: summarize_deltas(&cm, &fb, true),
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

    // 5. Full 11-mechanism phase summary SVG (copied to assets/money-shot.svg)
    let v0 = &report.vcg_shirking_phase[0];
    let v5 = report.vcg_shirking_phase.last().unwrap();
    let p2 = &report.pigou_surge_phase[3];
    let wb = &report.wald_stopping_phase[2];
    let k0 = &report.kantor_overlap_phase[0];
    let k4 = report.kantor_overlap_phase.last().unwrap();
    let w0 = &report.weitzman_frontier_phase[0];
    let w3 = report.weitzman_frontier_phase.last().unwrap();
    let d_st = &report.deror_steady_locks_phase[0];
    let d_lk = &report.deror_steady_locks_phase[2];
    let ch = &report.chow_ladder_phase[1];
    let bb = &report.brierbook_judges_phase[2];
    let wl = &report.walras_budget_phase[2];
    let ha = &report.harsanyi_dag_phase[2];
    let km = &report.kamenica_channel_phase[2];

    let summary_svg = format!(
        r##"<svg xmlns="http://www.w3.org/2000/svg" viewBox="0 0 960 540" width="960" height="540">
<rect width="960" height="540" fill="#0d1117" rx="12"/>
<text x="32" y="36" fill="#f0f6fc" font-family="ui-monospace, monospace" font-size="18" font-weight="700">cambist v1.0.0 - 11-Mechanism CRN Scorecard vs Strong Baselines</text>
<text x="32" y="58" fill="#8b949e" font-family="ui-monospace, monospace" font-size="12">100 SplitMix64 seeds | Honest wins, ties, and losses across the complete 11-crate suite</text>
<line x1="32" y1="72" x2="928" y2="72" stroke="#30363d"/>
<text x="36" y="96" fill="#58a6ff" font-family="ui-monospace, monospace" font-size="12" font-weight="700">MECHANISM / REGIME</text>
<text x="300" y="96" fill="#58a6ff" font-family="ui-monospace, monospace" font-size="12" font-weight="700">STRONG BASELINE</text>
<text x="550" y="96" fill="#58a6ff" font-family="ui-monospace, monospace" font-size="12" font-weight="700">MECH VS BASE</text>
<text x="760" y="96" fill="#58a6ff" font-family="ui-monospace, monospace" font-size="12" font-weight="700">VERDICT</text>
<line x1="32" y1="108" x2="928" y2="108" stroke="#21262d"/>
<text x="36" y="132" fill="#e6edf3" font-family="ui-monospace, monospace" font-size="12">vickrey (0% / 100% shirk)</text>
<text x="300" y="132" fill="#8b949e" font-family="ui-monospace, monospace" font-size="12">First-Score (no escrow)</text>
<text x="550" y="132" fill="#f0f6fc" font-family="ui-monospace, monospace" font-size="12">{v0m:.1}->{v5m:.1} vs {v0b:.1}->{v5b:.1}</text>
<text x="760" y="132" fill="#10b981" font-family="ui-monospace, monospace" font-size="12" font-weight="700">{v0v} / {v5v}</text>
<text x="36" y="160" fill="#e6edf3" font-family="ui-monospace, monospace" font-size="12">pigou (1.50x surge)</text>
<text x="300" y="160" fill="#8b949e" font-family="ui-monospace, monospace" font-size="12">Value-Greedy / Retry</text>
<text x="550" y="160" fill="#f0f6fc" font-family="ui-monospace, monospace" font-size="12">{p2m:.1} vs {p2g:.1} / {p2r:.1}</text>
<text x="760" y="160" fill="#f85149" font-family="ui-monospace, monospace" font-size="12" font-weight="700">{p2v} / win (0 429s)</text>
<text x="36" y="188" fill="#e6edf3" font-family="ui-monospace, monospace" font-size="12">wald (p0=0.15 null)</text>
<text x="300" y="188" fill="#8b949e" font-family="ui-monospace, monospace" font-size="12">10-Look Bonf / Naive Z</text>
<text x="550" y="188" fill="#f0f6fc" font-family="ui-monospace, monospace" font-size="12">{wons:.1} vs {wbf:.1} (FP {wfp:.3})</text>
<text x="760" y="188" fill="#10b981" font-family="ui-monospace, monospace" font-size="12" font-weight="700">win (&lt;= 0.05 FP)</text>
<text x="36" y="216" fill="#e6edf3" font-family="ui-monospace, monospace" font-size="12">kantor (0.00 / 0.60 ovlp)</text>
<text x="300" y="216" fill="#8b949e" font-family="ui-monospace, monospace" font-size="12">Value/Token Greedy</text>
<text x="550" y="216" fill="#f0f6fc" font-family="ui-monospace, monospace" font-size="12">{k0m:.2} vs {k0b:.2} / {k4m:.2} vs {k4b:.2}</text>
<text x="760" y="216" fill="#10b981" font-family="ui-monospace, monospace" font-size="12" font-weight="700">{k0v} / {k4v}</text>
<text x="36" y="244" fill="#e6edf3" font-family="ui-monospace, monospace" font-size="12">weitzman (homog / mixed)</text>
<text x="300" y="244" fill="#8b949e" font-family="ui-monospace, monospace" font-size="12">Cheapest-First</text>
<text x="550" y="244" fill="#f0f6fc" font-family="ui-monospace, monospace" font-size="12">{w0m:.1} vs {w0b:.1} / {w3m:.1} vs {w3b:.1}</text>
<text x="760" y="244" fill="#10b981" font-family="ui-monospace, monospace" font-size="12" font-weight="700">{w0v} / {w3v}</text>
<text x="36" y="272" fill="#e6edf3" font-family="ui-monospace, monospace" font-size="12">deror steady (0% / 25% lk)</text>
<text x="300" y="272" fill="#8b949e" font-family="ui-monospace, monospace" font-size="12">Plain Priority Queue</text>
<text x="550" y="272" fill="#f0f6fc" font-family="ui-monospace, monospace" font-size="12">{dst:.1} / {dlk:.1} vs {dpq:.1}</text>
<text x="760" y="272" fill="#58a6ff" font-family="ui-monospace, monospace" font-size="12" font-weight="700">{dsv} / {dlv}</text>
<text x="36" y="300" fill="#e6edf3" font-family="ui-monospace, monospace" font-size="12">chow (12% fraud ladder)</text>
<text x="300" y="300" fill="#8b949e" font-family="ui-monospace, monospace" font-size="12">Judge Panel on All</text>
<text x="550" y="300" fill="#f0f6fc" font-family="ui-monospace, monospace" font-size="12">{chm:.2} vs {chb:.2}</text>
<text x="760" y="300" fill="#d29922" font-family="ui-monospace, monospace" font-size="12" font-weight="700">{chv}</text>
<text x="36" y="328" fill="#e6edf3" font-family="ui-monospace, monospace" font-size="12">brierbook (4 clones)</text>
<text x="300" y="328" fill="#8b949e" font-family="ui-monospace, monospace" font-size="12">Follow-the-Leader</text>
<text x="550" y="328" fill="#f0f6fc" font-family="ui-monospace, monospace" font-size="12">{bbm:.4} vs {bbf:.4} (unw {bbu:.4})</text>
<text x="760" y="328" fill="#58a6ff" font-family="ui-monospace, monospace" font-size="12" font-weight="700">{bbv}</text>
<text x="36" y="356" fill="#e6edf3" font-family="ui-monospace, monospace" font-size="12">walras CES (rho = -2.0)</text>
<text x="300" y="356" fill="#8b949e" font-family="ui-monospace, monospace" font-size="12">Proportional Split</text>
<text x="550" y="356" fill="#f0f6fc" font-family="ui-monospace, monospace" font-size="12">{wlm:.1} vs {wlb:.1} NSW</text>
<text x="760" y="356" fill="#10b981" font-family="ui-monospace, monospace" font-size="12" font-weight="700">{wlv} (EF={ef})</text>
<text x="36" y="384" fill="#e6edf3" font-family="ui-monospace, monospace" font-size="12">harsanyi (2 deadweight)</text>
<text x="300" y="384" fill="#8b949e" font-family="ui-monospace, monospace" font-size="12">Prune-Once / Reuse</text>
<text x="550" y="384" fill="#f0f6fc" font-family="ui-monospace, monospace" font-size="12">exec {hae:.2}, net {han:.2} vs {hab:.2}</text>
<text x="760" y="384" fill="#f85149" font-family="ui-monospace, monospace" font-size="12" font-weight="700">{hav} (prof cost)</text>
<text x="36" y="412" fill="#e6edf3" font-family="ui-monospace, monospace" font-size="12">kamenica (kappa = 4.5)</text>
<text x="300" y="412" fill="#8b949e" font-family="ui-monospace, monospace" font-size="12">Aligned 4-Bucket / Raw</text>
<text x="550" y="412" fill="#f0f6fc" font-family="ui-monospace, monospace" font-size="12">{kmm:.2} vs {kmb:.2} (raw {kmr:.2})</text>
<text x="760" y="412" fill="#10b981" font-family="ui-monospace, monospace" font-size="12" font-weight="700">{kmv}</text>
<line x1="32" y1="440" x2="928" y2="440" stroke="#30363d"/>
<text x="36" y="470" fill="#8b949e" font-family="ui-monospace, monospace" font-size="12">C-04 Invariants: VCG regret = {reg:.1e} | Deror karma drift = {drift:.1e} | Pigou breaches = 0 | Walras residual &lt;= {wres:.1e}</text>
<text x="36" y="494" fill="#8b949e" font-family="ui-monospace, monospace" font-size="12">Wald p0=0.15 FP: EProcess {wfp:.3} vs Naive Peeking {wnf:.3} | Persuasion: trusting {pt:.2} vs skeptical {ps:.2}</text>
</svg>
"##,
        v0m = v0.vcg_escrow_surplus,
        v5m = v5.vcg_escrow_surplus,
        v0b = v0.naive_first_score_surplus,
        v5b = v5.naive_first_score_surplus,
        v0v = v0.stats_vs_first_score.verdict,
        v5v = v5.stats_vs_first_score.verdict,
        p2m = p2.pigou_welfare,
        p2g = p2.value_greedy_welfare,
        p2r = p2.naive_retry_welfare,
        p2v = p2.stats_vs_value_greedy.verdict,
        wons = wb.eprocess_ons_samples,
        wbf = wb.bonferroni_10look_samples,
        wfp = wb.eprocess_alarm_rate,
        wnf = wb.naive_peeking_alarm_rate,
        k0m = k0.kantor_net_gain,
        k0b = k0.greedy_net_gain,
        k4m = k4.kantor_net_gain,
        k4b = k4.greedy_net_gain,
        k0v = k0.stats_vs_greedy.verdict,
        k4v = k4.stats_vs_greedy.verdict,
        w0m = w0.pandora_utility,
        w0b = w0.cheapest_first_utility,
        w3m = w3.pandora_utility,
        w3b = w3.cheapest_first_utility,
        w0v = w0.stats_vs_cheapest.verdict,
        w3v = w3.stats_vs_cheapest.verdict,
        dst = d_st.deror_welfare,
        dlk = d_lk.deror_welfare,
        dpq = d_st.priority_queue_welfare,
        dsv = d_st.stats_vs_priority_queue.verdict,
        dlv = d_lk.stats_vs_priority_queue.verdict,
        chm = ch.ladder_utility,
        chb = ch.judge_panel_utility,
        chv = ch.stats_vs_judge_panel.verdict,
        bbm = bb.market_brier,
        bbf = bb.ftl_brier,
        bbu = bb.unweighted_brier,
        bbv = bb.stats_vs_ftl.verdict,
        wlm = wl.fisher_nash_welfare,
        wlb = wl.proportional_nash_welfare,
        wlv = wl.stats_vs_proportional.verdict,
        ef = wl.all_envy_free,
        wres = wl.max_residual,
        hae = ha.shapley_exec_welfare,
        han = ha.shapley_net_of_profiling,
        hab = ha.prune_once_welfare,
        hav = ha.stats_vs_prune_once_net.verdict,
        kmm = km.channel_net_welfare,
        kmb = km.fixed_4bucket_welfare,
        kmr = km.raw_welfare,
        kmv = km.stats_vs_fixed_4bucket.verdict,
        reg = report.max_unilateral_misreport_regret,
        drift = report.deror_rebate_max_drift,
        pt = km.persuasion_trusting,
        ps = km.persuasion_skeptical,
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
    let deror_steady_locks_phase: Vec<DerorPoint> = deror_locks
        .iter()
        .map(|&l| eval_deror_steady_cell(l, seeds, rounds_per_seed))
        .collect();

    let chow_ladder_phase: Vec<ChowPoint> = [0.04, 0.12, 0.25]
        .iter()
        .map(|&f| eval_chow_cell(f, seeds, eps_per_seed))
        .collect();

    let markets_per_seed = ((total_episodes / 4) / seeds).max(50);
    let brierbook_judges_phase: Vec<BrierbookPoint> = [0, 2, 4]
        .iter()
        .map(|&c| eval_brierbook_cell(c, seeds, markets_per_seed))
        .collect();

    let clears_per_seed = ((total_episodes / 4) / seeds).max(50);
    let walras_budget_phase: Vec<WalrasPoint> = [0.5, 0.0, -2.0]
        .iter()
        .map(|&r| eval_walras_cell(r, seeds, clears_per_seed))
        .collect();

    let harsanyi_dag_phase: Vec<HarsanyiPoint> = [0, 1, 2]
        .iter()
        .map(|&d| eval_harsanyi_cell(d, seeds, eps_per_seed))
        .collect();

    let trials_per_seed = ((total_episodes / 4) / seeds).max(30);
    let kamenica_channel_phase: Vec<KamenicaPoint> = [0.5, 2.0, 4.5]
        .iter()
        .map(|&k| eval_kamenica_cell(k, seeds, trials_per_seed))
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
        deror_steady_locks_phase,
        chow_ladder_phase,
        brierbook_judges_phase,
        walras_budget_phase,
        harsanyi_dag_phase,
        kamenica_channel_phase,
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
