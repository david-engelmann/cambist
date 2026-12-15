//! End-to-end Rust example stepping `ClearingFloor` through healthy and degraded tasks.

use std::collections::BTreeMap;

use cambist::kantor::{ContextAtom, TrustTier};
use cambist::vickrey::AttributeBid;
use cambist::{ClearingFloor, ClearingFloorConfig, ClearingFloorTask};

fn main() -> Result<(), Box<dyn std::error::Error>> {
    let cfg = ClearingFloorConfig::default();
    let mut floor = ClearingFloor::new(&cfg)?;

    for idx in 0..8 {
        let degraded = idx >= 4;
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
            )?,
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
            )?,
        ];
        let bids = vec![
            AttributeBid::new("agent_a", 0.94, 1.4, 12.0)?,
            AttributeBid::new("agent_b", 0.87, 2.0, 10.5)?,
        ];
        let judge_scores = BTreeMap::from([
            ("llm_a".to_owned(), if degraded { 0.30 } else { 0.92 }),
            ("llm_b".to_owned(), if degraded { 0.32 } else { 0.90 }),
            ("det_check".to_owned(), if degraded { 0.12 } else { 0.95 }),
        ]);

        let out = floor.step(
            &ClearingFloorTask {
                task_id: format!("task_{idx}"),
                value: 45.0,
                atoms,
                bids,
                prior_valid_prob: if degraded { 0.35 } else { 0.90 },
                judge_scores,
                realized_failure: degraded,
                rng_seed: 100 + idx as u64,
            },
            &cfg,
        )?;

        println!(
            "{}: admitted={} winner={:?} regime={} consensus={:.3} e_value={:.3} alarm={}",
            out.task_id,
            out.admitted,
            out.winner_id,
            out.verification_regime,
            out.consensus_prob,
            out.wald_e_value,
            out.wald_alarm
        );
    }

    Ok(())
}
