use std::collections::BTreeMap;

use cambist::deror::{Clearinghouse, JubileeMode, ResourceRequest};
use cambist::kantor::{ContextAtom, TrustTier};
use cambist::pigou::{AdmissionRequest, CongestionController, ResourceDimension};
use cambist::scalepan::{SplitMix64, u01};
use cambist::vickrey::{AttributeBid, ScoreAuction};
use cambist::wald::{EProcess, Side, Strategy};
use cambist::{ClearingFloor, ClearingFloorConfig, ClearingFloorTask};

#[test]
fn vickrey_empirical_unilateral_misreport_regret_is_zero() {
    let auction = ScoreAuction::new(100.0, 1.0, 2.0, 1.0, 0.0, 0.50, Some(10.0)).unwrap();
    let mut rng = SplitMix64::new(2026_1215);
    let mut max_regret = 0.0_f64;

    for _trial in 0..10_000 {
        let mut honest_bids = Vec::with_capacity(4);
        let mut true_costs = [0.0_f64; 4];
        for (i, cost_slot) in true_costs.iter_mut().enumerate() {
            let q = 0.55 + 0.43 * rng.next_f64();
            let lat = 0.5 + 4.0 * rng.next_f64();
            let c = 5.0 + 30.0 * rng.next_f64();
            *cost_slot = c;
            honest_bids.push(AttributeBid::new(format!("b{i}"), q, lat, c).unwrap());
        }
        let honest_res = auction.clear(&honest_bids).unwrap();

        for focus in 0..4 {
            let honest_pay =
                if honest_res.winner_id.as_deref() == Some(honest_bids[focus].bidder_id.as_str()) {
                    honest_res.clearing_payment - true_costs[focus]
                } else {
                    0.0
                };
            // Test systematic underbid and overbid deviations holding quality/latency fixed.
            for factor in [0.5_f64, 0.85, 1.15, 1.5] {
                let mut dev = honest_bids.clone();
                dev[focus].ask_price = (true_costs[focus] * factor).max(0.01);
                let dev_res = auction.clear(&dev).unwrap();
                let dev_pay = if dev_res.winner_id.as_deref() == Some(dev[focus].bidder_id.as_str())
                {
                    dev_res.clearing_payment - true_costs[focus]
                } else {
                    0.0
                };
                let gain = dev_pay - honest_pay;
                if gain > max_regret {
                    max_regret = gain;
                }
            }
        }
    }

    assert!(
        max_regret <= 1e-12,
        "empirical unilateral misreport regret {max_regret:.3e} exceeded 1e-12"
    );
}

#[test]
fn wald_empirical_anytime_type_i_error_bounded() {
    let p0 = 0.15_f64;
    let alpha = 0.05_f64;
    let n_streams = 2_000_usize;
    let horizon = 200_usize;
    let mut false_alarms = 0_usize;

    for s in 0..n_streams {
        let mut ep = EProcess::new(p0, alpha, Side::Greater, Strategy::Ons, 0).unwrap();
        let mut alarmed = false;
        for t in 0..horizon {
            let x = if u01(90_000_000 + (s as u64) * 512 + (t as u64)) < p0 {
                1.0
            } else {
                0.0
            };
            let st = ep.update(x).unwrap();
            if st.rejected {
                alarmed = true;
                break;
            }
        }
        if alarmed {
            false_alarms += 1;
        }
    }

    let empirical_fp = (false_alarms as f64) / (n_streams as f64);
    let mc_se = (alpha * (1.0 - alpha) / (n_streams as f64)).sqrt();
    let upper = alpha + 3.0 * mc_se;
    assert!(
        empirical_fp <= upper,
        "empirical anytime FP {empirical_fp:.4} > alpha + 3*SE ({upper:.4})"
    );
}

#[test]
fn deror_karma_conservation_with_demurrage_and_jubilee() {
    let agents = ["a0", "a1", "a2", "a3", "a4", "a5"];
    // Under rebate_debits = true, when >=1 agent goes unmatched, clearing debits are rebated 100%.
    let mut ch = Clearinghouse::with_rebate(100.0, 0.05, 1_000.0, true).unwrap();
    for a in agents {
        ch.register_agent(a).unwrap();
    }
    let caps = BTreeMap::from([("r0".to_owned(), 1_usize), ("r1".to_owned(), 1_usize)]);
    let mut rng = SplitMix64::new(777_001);

    let sum_karma =
        |c: &Clearinghouse| -> f64 { agents.iter().map(|a| c.karma_balance(a).unwrap()).sum() };

    for _round in 0..200 {
        let before = sum_karma(&ch);
        let reqs: Vec<ResourceRequest> = agents
            .iter()
            .map(|&a| {
                let bal = ch.karma_balance(a).unwrap();
                let bid = (bal * (0.05 + 0.35 * rng.next_f64())).min(bal);
                ResourceRequest::new(a, vec!["r0".to_owned(), "r1".to_owned()], bid).unwrap()
            })
            .collect();
        let _res = ch.match_resources(&reqs, &caps).unwrap();
        let after = sum_karma(&ch);
        assert!(
            (after - before).abs() <= 1e-9,
            "rebate karma drift: before={before:.9}, after={after:.9}"
        );

        let before_dem = sum_karma(&ch);
        ch.advance_epoch();
        let after_dem = sum_karma(&ch);
        let expected_dem = before_dem * 0.95;
        assert!(
            (after_dem - expected_dem).abs() <= 1e-9,
            "demurrage mismatch: got {after_dem:.9}, expected {expected_dem:.9}"
        );
    }

    let rep = ch
        .proclaim_jubilee(JubileeMode::ResetToBaseline, None, 0.0)
        .unwrap();
    assert!((rep.total_karma_after - 600.0).abs() <= 1e-9);
    assert!((sum_karma(&ch) - rep.total_karma_after).abs() <= 1e-9);
}

#[test]
fn pigou_non_negative_prices_and_bounded_backlog_under_mm1_surge() {
    let cap = 20.0_f64;
    let dims =
        vec![ResourceDimension::new("slots", cap, 0.75, 1e-4, 100.0, 0.15, Some(0.05)).unwrap()];
    let mut ctrl = CongestionController::new(dims, 0.001).unwrap();
    let mut rng = SplitMix64::new(42_999);
    let mut backlog = 0_usize;
    let mut max_backlog = 0_usize;

    for epoch in 0..2_000 {
        // Surge arrivals (35 requests/epoch > 20 capacity)
        let n_arrivals = 35_usize;
        let mut reqs = Vec::with_capacity(n_arrivals);
        for i in 0..n_arrivals {
            let val = 0.05 + 3.0 * rng.next_f64();
            let d = BTreeMap::from([("slots".to_owned(), 1.0)]);
            reqs.push(AdmissionRequest::new(format!("e{epoch}_r{i}"), val, d, 0.0).unwrap());
        }
        let clear = ctrl.clear_epoch(&reqs, true).unwrap();
        assert!(clear.admitted_ids.len() as f64 <= cap + 1e-9);

        let quote = ctrl
            .observe_epoch(&BTreeMap::from([(
                "slots".to_owned(),
                clear.admitted_ids.len() as f64,
            )]))
            .unwrap();
        let price = quote.resource_prices["slots"];
        assert!(price.is_finite() && price >= 0.0);

        // Unadmitted overflow is shed/dropped cleanly; server drains up to cap per epoch.
        backlog = (backlog + clear.admitted_ids.len()).saturating_sub(cap as usize);
        if backlog > max_backlog {
            max_backlog = backlog;
        }
    }

    assert!(
        max_backlog <= cap as usize,
        "bounded backlog exceeded capacity: {max_backlog}"
    );
}

#[test]
fn clearing_floor_end_to_end_pipeline() {
    let cfg = ClearingFloorConfig::default();
    let mut floor = ClearingFloor::new(&cfg).unwrap();
    let atoms = vec![
        ContextAtom::new(
            "sys",
            400,
            5.0,
            0,
            1.0,
            Some("sys".into()),
            true,
            TrustTier::Trusted,
            vec![],
        )
        .unwrap(),
        ContextAtom::new(
            "doc",
            300,
            8.0,
            1,
            1.0,
            None,
            false,
            TrustTier::Internal,
            vec!["sys".into()],
        )
        .unwrap(),
    ];
    let bids = vec![
        AttributeBid::new("fast", 0.94, 1.5, 12.0).unwrap(),
        AttributeBid::new("alt", 0.85, 2.5, 9.0).unwrap(),
    ];
    let judge_scores = BTreeMap::from([
        ("llm_a".to_owned(), 0.90),
        ("llm_b".to_owned(), 0.88),
        ("det_check".to_owned(), 0.92),
    ]);

    let task = ClearingFloorTask {
        task_id: "t0".to_owned(),
        value: 40.0,
        atoms,
        bids,
        prior_valid_prob: 0.90,
        judge_scores,
        realized_failure: false,
        rng_seed: 123,
    };
    let step = floor.step(&task, &cfg).unwrap();
    assert!(step.admitted);
    assert_eq!(step.winner_id.as_deref(), Some("fast"));
    assert!(!step.wald_alarm);
}
