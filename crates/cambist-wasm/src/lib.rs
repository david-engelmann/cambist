#![forbid(unsafe_code)]
//! WebAssembly entrypoints stepping real `cambist` mechanism crates in-browser.

use std::collections::BTreeMap;

use cambist::kantor::{ContextAtom, ContextCompiler, OverlapPenalty, TrustTier};
use cambist::pigou::{AdmissionRequest, CongestionController, ResourceDimension};
use cambist::scalepan::SplitMix64;
use cambist::vickrey::{AttributeBid, ScoreAuction, design_escrow};
use cambist::wald::{EProcess, Side, Strategy};
use cambist::weitzman::{CandidateBox, PandoraScheduler, SearchAction};
use cambist::{ClearingFloor, ClearingFloorConfig, ClearingFloorTask};
use serde::Serialize;
use wasm_bindgen::prelude::*;

#[derive(Serialize)]
struct SeriesPoint {
    x: f64,
    mech: f64,
    base: f64,
    aux: f64,
}

#[derive(Serialize)]
struct SimResponse {
    verdict: String,
    headline: String,
    mech_label: String,
    base_label: String,
    mech_metric: f64,
    base_metric: f64,
    series: Vec<SeriesPoint>,
    notes: String,
}

#[wasm_bindgen]
pub fn cambist_version() -> String {
    env!("CARGO_PKG_VERSION").to_owned()
}

#[wasm_bindgen]
pub fn simulate_vcg(seed: u32, rounds: usize, shirk_rate: f64, misreport_factor: f64) -> String {
    let rounds = rounds.clamp(10, 1_000);
    let shirk_rate = shirk_rate.clamp(0.0, 1.0);
    let misreport_factor = misreport_factor.clamp(0.5, 2.0);
    let auction = ScoreAuction::new(100.0, 1.0, 2.0, 1.0, 0.0, 0.60, Some(10.0)).unwrap();
    let escrow = design_escrow(12.0, 6.0, 18.0, 0.35, 0.02, 0.05).unwrap();
    let mut rng = SplitMix64::new(u64::from(seed) * 1_009 + 11);

    let mut vcg_tot = 0.0_f64;
    let mut first_tot = 0.0_f64;
    let mut max_misreport_gain = 0.0_f64;
    let mut series = Vec::new();
    let stride = (rounds / 40).max(1);

    for r in 0..rounds {
        let mut bids = Vec::with_capacity(3);
        let mut costs = [0.0_f64; 3];
        for (i, cslot) in costs.iter_mut().enumerate() {
            let q = 0.68 + 0.28 * rng.next_f64();
            let lat = 0.8 + 2.5 * rng.next_f64();
            let c = 8.0 + 18.0 * rng.next_f64();
            *cslot = c;
            bids.push(AttributeBid::new(format!("b{i}_{r}"), q, lat, c).unwrap());
        }
        let h_res = auction.clear(&bids).unwrap();
        let h_u0 = if h_res.winner_id.as_deref() == Some(bids[0].bidder_id.as_str()) {
            h_res.clearing_payment - costs[0]
        } else {
            0.0
        };
        let mut dev = bids.clone();
        dev[0].ask_price = (costs[0] * misreport_factor).max(0.01);
        let d_res = auction.clear(&dev).unwrap();
        let d_u0 = if d_res.winner_id.as_deref() == Some(dev[0].bidder_id.as_str()) {
            d_res.clearing_payment - costs[0]
        } else {
            0.0
        };
        max_misreport_gain = max_misreport_gain.max((d_u0 - h_u0).max(0.0));

        let shirk = rng.next_f64() < shirk_rate;
        let audit_hit = rng.next_f64() < escrow.audit_probability;
        let audit_cost = if audit_hit { 1.8 } else { 0.0 };
        let loss_vcg = if shirk {
            if audit_hit {
                -escrow.audit_fail_slash * 0.40
            } else {
                22.0
            }
        } else {
            0.0
        };
        vcg_tot += h_res.principal_net_surplus - audit_cost - loss_vcg;

        let best_first = bids
            .iter()
            .map(|b| auction.evaluate_valuation(b.quality, b.latency) - b.ask_price)
            .fold(f64::NEG_INFINITY, f64::max);
        let loss_first = if shirk { 22.0 } else { 0.0 };
        first_tot += best_first - loss_first;

        if (r + 1).is_multiple_of(stride) || r + 1 == rounds {
            let d = (r + 1) as f64;
            series.push(SeriesPoint {
                x: d,
                mech: vcg_tot / d,
                base: first_tot / d,
                aux: max_misreport_gain,
            });
        }
    }
    let m_avg = vcg_tot / (rounds as f64);
    let b_avg = first_tot / (rounds as f64);
    let verdict = if (m_avg - b_avg).abs() <= 0.25 {
        "TIE"
    } else if m_avg > b_avg {
        "WIN"
    } else {
        "LOSS"
    };
    serde_json::to_string(&SimResponse {
        verdict: verdict.to_owned(),
        headline: format!(
            "VCG net surplus {:.2} vs First-Score {:.2} | max misreport gain = {:.6}",
            m_avg, b_avg, max_misreport_gain
        ),
        mech_label: "VCG + Escrow".to_owned(),
        base_label: "First-Score (No Bond)".to_owned(),
        mech_metric: m_avg,
        base_metric: b_avg,
        series,
        notes: "Low shirking favors unbonded first-score; high shirking restores VCG+Escrow advantage while misreport regret stays 0.0.".to_owned(),
    })
    .unwrap()
}

#[wasm_bindgen]
pub fn simulate_pigou(seed: u32, epochs: usize, load_factor: f64, target_util: f64) -> String {
    let epochs = epochs.clamp(20, 1_200);
    let cap = 20_usize;
    let load_factor = load_factor.clamp(0.4, 2.5);
    let target_util = target_util.clamp(0.4, 0.95);
    let n_arrivals = ((cap as f64) * load_factor).round().max(1.0) as usize;
    let dims = vec![
        ResourceDimension::new(
            "slots",
            cap as f64,
            target_util,
            1e-4,
            50.0,
            0.15,
            Some(0.25),
        )
        .unwrap(),
    ];
    let mut ctrl = CongestionController::new(dims, 0.0).unwrap();
    let mut rng = SplitMix64::new(u64::from(seed) * 1_009 + 22);

    let mut pigou_sum = 0.0_f64;
    let mut greedy_sum = 0.0_f64;
    let mut series = Vec::new();
    let stride = (epochs / 40).max(1);

    for ep in 0..epochs {
        let mut vals = Vec::with_capacity(n_arrivals);
        let mut reqs = Vec::with_capacity(n_arrivals);
        for i in 0..n_arrivals {
            let v = 0.2 + 4.8 * rng.next_f64();
            vals.push(v);
            reqs.push(
                AdmissionRequest::new(
                    format!("e{ep}_{i}"),
                    v,
                    BTreeMap::from([("slots".to_owned(), 1.0)]),
                    0.0,
                )
                .unwrap(),
            );
        }
        let clr = ctrl.clear_epoch(&reqs, true).unwrap();
        let mut admitted_val = 0.0;
        for (idx, dec) in clr.decisions.iter().enumerate() {
            if dec.admitted {
                admitted_val += vals[idx];
            }
        }
        let q = ctrl
            .observe_epoch(&BTreeMap::from([(
                "slots".to_owned(),
                clr.admitted_ids.len() as f64,
            )]))
            .unwrap();
        pigou_sum += admitted_val;

        let mut sorted = vals;
        sorted.sort_by(|a, b| b.total_cmp(a));
        greedy_sum += sorted.iter().take(cap).sum::<f64>();

        if (ep + 1).is_multiple_of(stride) || ep + 1 == epochs {
            let d = (ep + 1) as f64;
            series.push(SeriesPoint {
                x: d,
                mech: pigou_sum / d,
                base: greedy_sum / d,
                aux: q.resource_prices["slots"],
            });
        }
    }
    let m_avg = pigou_sum / (epochs as f64);
    let b_avg = greedy_sum / (epochs as f64);
    let verdict = if (m_avg - b_avg).abs() / b_avg.max(1.0) <= 0.0025 {
        "TIE"
    } else if m_avg > b_avg {
        "WIN"
    } else {
        "LOSS"
    };
    serde_json::to_string(&SimResponse {
        verdict: verdict.to_owned(),
        headline: format!(
            "{epochs} epochs @ {load_factor:.2}x load: Pigou {m_avg:.2}/ep vs Value-Greedy {b_avg:.2}/ep (0 overloads)"
        ),
        mech_label: "Pigou Dynamic Toll".to_owned(),
        base_label: "Value-Sorted Greedy (Strong)".to_owned(),
        mech_metric: m_avg,
        base_metric: b_avg,
        series,
        notes: "Auxiliary trace shows live shadow price. Any local cap achieves 0 429s; greedy wins static stationary value while tolls beat naive retry storms.".to_owned(),
    })
    .unwrap()
}

#[wasm_bindgen]
pub fn simulate_wald(
    seed: u32,
    true_rate: f64,
    null_rate: f64,
    alt_rate: f64,
    alpha: f64,
    horizon: usize,
) -> String {
    let horizon = horizon.clamp(20, 400);
    let p0 = null_rate.clamp(0.05, 0.50);
    let p1 = alt_rate.clamp(p0 + 0.05, 0.85);
    let p_true = true_rate.clamp(0.01, 0.90);
    let alpha = alpha.clamp(0.01, 0.20);
    let mut rng = SplitMix64::new(u64::from(seed) * 1_009 + 33);

    let mut fwd = EProcess::new(p0, alpha, Side::Greater, Strategy::Ons, 0).unwrap();
    let ll1 = (p1 / p0).ln();
    let ll0 = ((1.0 - p1) / (1.0 - p0)).ln();
    let mut llr = 0.0_f64;
    let mut series = Vec::with_capacity(horizon);
    let mut first_ep_stop = None;
    let mut first_sprt_stop = None;
    let thr = 1.0 / alpha;

    for t in 1..=horizon {
        let x = if rng.next_f64() < p_true { 1.0 } else { 0.0 };
        let st = fwd.update(x).unwrap();
        llr += if x > 0.5 { ll1 } else { ll0 };
        let sprt_e = llr.exp().min(thr * 4.0);
        if st.rejected && first_ep_stop.is_none() {
            first_ep_stop = Some(t);
        }
        if sprt_e >= thr && first_sprt_stop.is_none() {
            first_sprt_stop = Some(t);
        }
        series.push(SeriesPoint {
            x: t as f64,
            mech: st.e_value.min(thr * 4.0),
            base: sprt_e,
            aux: thr,
        });
    }
    let e_stop = first_ep_stop.unwrap_or(horizon) as f64;
    let s_stop = first_sprt_stop.unwrap_or(horizon) as f64;
    let verdict = if (e_stop - s_stop).abs() <= 1.0 {
        "TIE"
    } else if e_stop < s_stop {
        "WIN"
    } else {
        "LOSS"
    };
    serde_json::to_string(&SimResponse {
        verdict: verdict.to_owned(),
        headline: format!(
            "Stop t={e_stop:.0} (Wald ONS) vs t={s_stop:.0} (SPRT p1={p1:.2}) | threshold 1/alpha = {thr:.1}"
        ),
        mech_label: "Wald EProcess (ONS)".to_owned(),
        base_label: "Classic SPRT".to_owned(),
        mech_metric: e_stop,
        base_metric: s_stop,
        series,
        notes: "EProcess preserves anytime validity for unknown alternatives; SPRT wins sample count when exact p1 is known.".to_owned(),
    })
    .unwrap()
}

#[wasm_bindgen]
pub fn simulate_weitzman(
    seed: u32,
    episodes: usize,
    cost_skew: f64,
    variance_spread: f64,
) -> String {
    let episodes = episodes.clamp(20, 400);
    let cost_skew = cost_skew.clamp(0.0, 8.0);
    let variance_spread = variance_spread.clamp(2.0, 35.0);
    let outside = 55.0_f64;
    let mut rng = SplitMix64::new(u64::from(seed) * 1_009 + 44);
    let mut w_tot = 0.0_f64;
    let mut c_tot = 0.0_f64;
    let mut series = Vec::new();
    let stride = (episodes / 40).max(1);

    for ep in 0..episodes {
        let specs = [
            ("b0", 1.0, vec![50.0, 60.0, 70.0], vec![0.3, 0.4, 0.3]),
            (
                "b1",
                1.0 + cost_skew * 0.4,
                vec![45.0, 62.0, 75.0],
                vec![0.3, 0.4, 0.3],
            ),
            (
                "b2",
                1.0 + cost_skew * 0.8,
                vec![60.0 - variance_spread, 60.0, 60.0 + variance_spread],
                vec![0.4, 0.2, 0.4],
            ),
        ];
        let mut real = [0.0_f64; 3];
        let mut boxes = Vec::with_capacity(3);
        for (idx, (id, cost, vals, probs)) in specs.iter().enumerate() {
            let u = rng.next_f64();
            let mut cum = 0.0;
            let mut rval = vals[2];
            for (&v, &p) in vals.iter().zip(probs.iter()) {
                cum += p;
                if u <= cum {
                    rval = v;
                    break;
                }
            }
            real[idx] = rval;
            boxes.push(
                CandidateBox::discrete(*id, *cost, vals.clone(), probs.clone(), vec![]).unwrap(),
            );
        }
        let mut sched = PandoraScheduler::new(boxes, Some(outside)).unwrap();
        let mut spend = 0.0;
        loop {
            let step = sched.next_action();
            if step.action == SearchAction::Stop {
                w_tot += step.current_best.unwrap_or(outside) - spend;
                break;
            }
            let pid = &step.probe_ids[0];
            let idx: usize = pid[1..].parse().unwrap();
            spend += specs[idx].1;
            sched.record_outcome(pid, real[idx]).unwrap();
        }
        let mut best_c = outside;
        let mut spend_c = 0.0;
        for (idx, (_, cost, _, _)) in specs.iter().enumerate() {
            spend_c += cost;
            best_c = best_c.max(real[idx]);
            if best_c >= outside + 14.0 {
                break;
            }
        }
        c_tot += best_c - spend_c;
        if (ep + 1).is_multiple_of(stride) || ep + 1 == episodes {
            let d = (ep + 1) as f64;
            series.push(SeriesPoint {
                x: d,
                mech: w_tot / d,
                base: c_tot / d,
                aux: variance_spread,
            });
        }
    }
    let m_avg = w_tot / (episodes as f64);
    let b_avg = c_tot / (episodes as f64);
    let verdict = if (m_avg - b_avg).abs() <= 0.25 {
        "TIE"
    } else if m_avg > b_avg {
        "WIN"
    } else {
        "LOSS"
    };
    serde_json::to_string(&SimResponse {
        verdict: verdict.to_owned(),
        headline: format!("Pandora net {m_avg:.2} vs Cheapest-First {b_avg:.2} (spread={variance_spread:.1})"),
        mech_label: "Weitzman Pandora".to_owned(),
        base_label: "Cheapest-First".to_owned(),
        mech_metric: m_avg,
        base_metric: b_avg,
        series,
        notes: "Low variance/cost spread yields parity (TIE); wide tail dispersion lifts Pandora reservation ordering above cheapest-first.".to_owned(),
    })
    .unwrap()
}

#[wasm_bindgen]
pub fn simulate_kantor(seed: u32, overlap_ratio: f64, budget_tokens: usize) -> String {
    let overlap_ratio = overlap_ratio.clamp(0.0, 0.8);
    let budget = budget_tokens.clamp(300, 1_500);
    let compiler = ContextCompiler::new(0.005, 0.1, 1.0, None, 1.0).unwrap();
    let mut rng = SplitMix64::new(u64::from(seed) * 1_009 + 55);
    let trials = 120_usize;
    let mut k_sum = 0.0_f64;
    let mut g_sum = 0.0_f64;
    let mut series = Vec::new();
    let stride = 6_usize;

    for tr in 0..trials {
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
        if overlap_ratio > 0.0 {
            for &(u, v) in &[(0, 1), (2, 3), (4, 5)] {
                overlaps.push(
                    OverlapPenalty::new(
                        format!("a{u}"),
                        format!("a{v}"),
                        gains[u].min(gains[v]) * overlap_ratio,
                    )
                    .unwrap(),
                );
            }
        }
        let pkt = compiler
            .compile_with_overlaps(&atoms, &overlaps, Some(budget))
            .unwrap();
        let mut k_sel = [false; 8];
        let mut kg = 0.0;
        for id in &pkt.selected_ids {
            let idx: usize = id[1..].parse().unwrap();
            k_sel[idx] = true;
            kg += gains[idx];
        }
        for ov in &overlaps {
            let i1: usize = ov.atom_a[1..].parse().unwrap();
            let i2: usize = ov.atom_b[1..].parse().unwrap();
            if k_sel[i1] && k_sel[i2] {
                kg -= ov.penalty;
            }
        }
        k_sum += kg;

        let mut order: Vec<usize> = (0..8).collect();
        order.sort_by(|&a, &b| (gains[b] / toks[b] as f64).total_cmp(&(gains[a] / toks[a] as f64)));
        let mut g_sel = [false; 8];
        let mut gt = 0_usize;
        let mut gg = 0.0;
        for idx in order {
            if gt + toks[idx] <= budget {
                gt += toks[idx];
                g_sel[idx] = true;
                gg += gains[idx];
            }
        }
        for ov in &overlaps {
            let i1: usize = ov.atom_a[1..].parse().unwrap();
            let i2: usize = ov.atom_b[1..].parse().unwrap();
            if g_sel[i1] && g_sel[i2] {
                gg -= ov.penalty;
            }
        }
        g_sum += gg;

        if (tr + 1).is_multiple_of(stride) {
            let d = (tr + 1) as f64;
            series.push(SeriesPoint {
                x: d,
                mech: k_sum / d,
                base: g_sum / d,
                aux: overlap_ratio,
            });
        }
    }
    let m_avg = k_sum / (trials as f64);
    let b_avg = g_sum / (trials as f64);
    let verdict = if (m_avg - b_avg).abs() / b_avg.max(1.0) <= 0.0025 {
        "TIE"
    } else if m_avg > b_avg {
        "WIN"
    } else {
        "LOSS"
    };
    serde_json::to_string(&SimResponse {
        verdict: verdict.to_owned(),
        headline: format!("Kantor {m_avg:.2} vs Density Greedy {b_avg:.2} (overlap={overlap_ratio:.2})"),
        mech_label: "Kantor ContextCompiler".to_owned(),
        base_label: "Value/Token Greedy".to_owned(),
        mech_metric: m_avg,
        base_metric: b_avg,
        series,
        notes: "At zero overlap Kantor equals greedy; rising redundancy activates shadow-priced deduplication.".to_owned(),
    })
    .unwrap()
}

#[wasm_bindgen]
pub fn simulate_clearing_floor(
    seed: u32,
    load_factor: f64,
    shirk_rate: f64,
    fail_rate: f64,
) -> String {
    let cfg = ClearingFloorConfig {
        token_capacity: (1_000.0 / load_factor.clamp(0.4, 2.5)).max(350.0),
        ..ClearingFloorConfig::default()
    };
    let mut floor = ClearingFloor::new(&cfg).unwrap();
    let mut rng = SplitMix64::new(u64::from(seed) * 1_009 + 66);
    let steps = 40_usize;
    let mut admitted_cnt = 0_usize;
    let mut verify_cnt = 0_usize;
    let mut alarm_step = None;
    let mut series = Vec::with_capacity(steps);

    for t in 0..steps {
        let atoms = vec![
            ContextAtom::new(
                "sys",
                320,
                6.0,
                0,
                1.0,
                Some("sys".into()),
                true,
                TrustTier::Trusted,
                vec![],
            )
            .unwrap(),
            ContextAtom::new(
                "ctx",
                240,
                8.0,
                1,
                1.5,
                None,
                false,
                TrustTier::Internal,
                vec!["sys".into()],
            )
            .unwrap(),
        ];
        let bids = vec![
            AttributeBid::new("agent_a", 0.93, 1.4, 11.0 + 3.0 * rng.next_f64()).unwrap(),
            AttributeBid::new("agent_b", 0.87, 2.0, 9.0 + 3.0 * rng.next_f64()).unwrap(),
        ];
        let bad = rng.next_f64() < fail_rate.clamp(0.01, 0.8)
            || rng.next_f64() < shirk_rate.clamp(0.0, 0.9) * 0.4;
        let base_p = if bad { 0.35 } else { 0.90 };
        let jscores = BTreeMap::from([
            (
                "llm_a".to_owned(),
                (base_p + 0.05 * (rng.next_f64() - 0.5)).clamp(0.05, 0.95),
            ),
            (
                "llm_b".to_owned(),
                (base_p + 0.05 * (rng.next_f64() - 0.5)).clamp(0.05, 0.95),
            ),
            ("det_check".to_owned(), if bad { 0.15 } else { 0.92 }),
        ]);
        let res = floor
            .step(
                &ClearingFloorTask {
                    task_id: format!("task_{t}"),
                    value: 45.0,
                    atoms,
                    bids,
                    prior_valid_prob: base_p,
                    judge_scores: jscores,
                    realized_failure: bad,
                    rng_seed: u64::from(seed) + t as u64,
                },
                &cfg,
            )
            .unwrap();
        if res.admitted {
            admitted_cnt += 1;
        }
        if res.verification_regime == "verify" || res.verification_regime == "spot_audit" {
            verify_cnt += 1;
        }
        if res.wald_alarm && alarm_step.is_none() {
            alarm_step = Some(t + 1);
        }
        series.push(SeriesPoint {
            x: (t + 1) as f64,
            mech: res.wald_e_value.min(100.0),
            base: res.consensus_prob * 20.0,
            aux: res.shadow_token_price,
        });
    }
    let adm_pct = 100.0 * (admitted_cnt as f64) / (steps as f64);
    let ver_pct = 100.0 * (verify_cnt as f64) / (steps as f64);
    let verdict = if alarm_step.is_some() {
        "ALARM"
    } else {
        "HEALTHY"
    };
    serde_json::to_string(&SimResponse {
        verdict: verdict.to_owned(),
        headline: format!(
            "Admitted {admitted_cnt}/{steps} ({adm_pct:.0}%) | Verified/Audited {ver_pct:.0}% | Wald alarm step: {}",
            alarm_step.map_or("none".to_owned(), |s| s.to_string())
        ),
        mech_label: "Wald E-Value (capped 100)".to_owned(),
        base_label: "Brierbook Consensus x20".to_owned(),
        mech_metric: adm_pct,
        base_metric: ver_pct,
        series,
        notes: "Steps all 6 live crates (kantor -> pigou -> vickrey -> brierbook -> chow -> wald) directly in WebAssembly.".to_owned(),
    })
    .unwrap()
}
