//! Composed six-stage mechanism pipeline (`ClearingFloor`).
//!
//! Chains `kantor` context packing -> `pigou` congestion admission ->
//! `vickrey` second-score auction -> `chow` verification ladder ->
//! `brierbook` correlation-discounted judge aggregation -> `wald` anytime
//! regression monitor into one stateful step.

use std::collections::BTreeMap;

use brierbook::{BrierbookError, Market, ScoringRule};
use chow::{ChowError, LadderPolicy, Regime, VerificationTier};
use kantor::{ContextAtom, ContextCompiler, KantorError};
use pigou::{AdmissionRequest, CongestionController, PigouError, ResourceDimension};
use serde::{Deserialize, Serialize};
use thiserror::Error;
use vickrey::{AttributeBid, ScoreAuction, VickreyError};
use wald::{EProcess, Side, Strategy, WaldError};

/// Errors produced by [`ClearingFloor`].
#[derive(Debug, Error)]
pub enum ClearingFloorError {
    /// Context packing failed validation.
    #[error("kantor error: {0}")]
    Kantor(#[from] KantorError),
    /// Congestion pricing failed validation.
    #[error("pigou error: {0}")]
    Pigou(#[from] PigouError),
    /// Auction clearing failed validation.
    #[error("vickrey error: {0}")]
    Vickrey(#[from] VickreyError),
    /// Verification policy failed validation.
    #[error("chow error: {0}")]
    Chow(#[from] ChowError),
    /// Judge market aggregation failed validation.
    #[error("brierbook error: {0}")]
    Brierbook(#[from] BrierbookError),
    /// Sequential e-process failed validation.
    #[error("wald error: {0}")]
    Wald(#[from] WaldError),
}

/// Configuration parameters for a [`ClearingFloor`] instance.
#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct ClearingFloorConfig {
    /// Max token capacity per epoch for `pigou`.
    pub token_capacity: f64,
    /// Target utilization ratio in `(0, 1)` for `pigou`.
    pub target_utilization: f64,
    /// Context token budget for `kantor`.
    pub context_budget: usize,
    /// Prior failure probability null `p0` for `wald`.
    pub wald_null_rate: f64,
    /// Type-I error budget `alpha` for `wald`.
    pub wald_alpha: f64,
    /// Task upside value when executed cleanly.
    pub upside: f64,
    /// Task failure loss if defective work slips through.
    pub loss: f64,
}

impl Default for ClearingFloorConfig {
    fn default() -> Self {
        Self {
            token_capacity: 40_000.0,
            target_utilization: 0.75,
            context_budget: 2_000,
            wald_null_rate: 0.15,
            wald_alpha: 0.05,
            upside: 65.0,
            loss: 320.0,
        }
    }
}

/// Single task submitted into [`ClearingFloor::step`].
#[derive(Debug, Clone)]
pub struct ClearingFloorTask {
    /// Unique task identifier.
    pub task_id: String,
    /// Economic value of completing the task.
    pub value: f64,
    /// Candidate context atoms available to pack for the task.
    pub atoms: Vec<ContextAtom>,
    /// Bidding execution agents (`AttributeBid`).
    pub bids: Vec<AttributeBid>,
    /// Prior belief `[0, 1]` that a candidate output is valid.
    pub prior_valid_prob: f64,
    /// Multi-judge probability estimates (`judge_id -> p_valid`).
    pub judge_scores: BTreeMap<String, f64>,
    /// Realized binary failure (`true` = regressed / failed).
    pub realized_failure: bool,
    /// Deterministic RNG seed for `chow` randomized spot audits.
    pub rng_seed: u64,
}

/// Telemetry emitted after processing one task through [`ClearingFloor::step`].
#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct ClearingFloorStep {
    /// Task identifier.
    pub task_id: String,
    /// Atoms packed into prompt context by `kantor`.
    pub packed_atom_ids: Vec<String>,
    /// Raw tokens used after context compilation.
    pub packed_tokens: usize,
    /// Whether `pigou` admitted the task within dynamic shadow tolls and capacity.
    pub admitted: bool,
    /// Shadow token price quoted by `pigou` after observing usage.
    pub shadow_token_price: f64,
    /// Winning bidder chosen by `vickrey` second-score auction.
    pub winner_id: Option<String>,
    /// Clearing payment transferred to the winning bidder.
    pub clearing_payment: f64,
    /// Pooled judge consensus probability computed by `brierbook`.
    pub consensus_prob: f64,
    /// Effective independent judge count reported by `brierbook`.
    pub effective_judges: f64,
    /// Verification regime chosen by `chow`.
    pub verification_regime: String,
    /// Optional verification tier selected by `chow`.
    pub verification_tier: Option<String>,
    /// Current `wald` anytime e-value after settling this task.
    pub wald_e_value: f64,
    /// Whether `wald` has triggered a sequential regression alarm.
    pub wald_alarm: bool,
}

/// Unified six-stage orchestration pipeline composing the core `cambist` mechanisms.
#[derive(Debug)]
pub struct ClearingFloor {
    compiler: ContextCompiler,
    congestion: CongestionController,
    auction: ScoreAuction,
    ladder: LadderPolicy,
    judges: Market,
    monitor: EProcess,
}

impl ClearingFloor {
    /// Construct a new [`ClearingFloor`] pipeline from [`ClearingFloorConfig`].
    pub fn new(cfg: &ClearingFloorConfig) -> Result<Self, ClearingFloorError> {
        let compiler = ContextCompiler::new(0.01, 0.1, 1.5, Some(3_000), 1.2)?;
        let dims = vec![ResourceDimension::new(
            "tokens",
            cfg.token_capacity,
            cfg.target_utilization,
            1e-5,
            1.0,
            0.125,
            Some(0.0005),
        )?];
        let congestion = CongestionController::new(dims, 0.0001)?;
        let auction = ScoreAuction::new(100.0, 1.0, 2.0, 1.0, 0.0, 0.65, Some(15.0))?;
        let tiers = vec![
            VerificationTier {
                id: "det_check".to_owned(),
                cost: 0.80,
                fn_rate: 0.22,
                fp_rate: 0.02,
            },
            VerificationTier {
                id: "llm_judge".to_owned(),
                cost: 4.00,
                fn_rate: 0.07,
                fp_rate: 0.015,
            },
        ];
        let ladder = LadderPolicy::new(tiers, cfg.upside, cfg.loss, 0.0, 0.11, 0.02, 0.35)?;
        let judge_ids = vec![
            "llm_a".to_owned(),
            "llm_b".to_owned(),
            "det_check".to_owned(),
        ];
        let judges = Market::new(
            judge_ids,
            100.0,
            50.0,
            0.25,
            1.0,
            4.0,
            1.0,
            ScoringRule::Brier,
        )?;
        let monitor = EProcess::new(
            cfg.wald_null_rate,
            cfg.wald_alpha,
            Side::Greater,
            Strategy::Ons,
            200,
        )?;
        Ok(Self {
            compiler,
            congestion,
            auction,
            ladder,
            judges,
            monitor,
        })
    }

    /// Execute one task end-to-end across all six mechanism stages.
    pub fn step(
        &mut self,
        task: &ClearingFloorTask,
        cfg: &ClearingFloorConfig,
    ) -> Result<ClearingFloorStep, ClearingFloorError> {
        let packet = self
            .compiler
            .compile(&task.atoms, Some(cfg.context_budget))?;
        let demand = BTreeMap::from([("tokens".to_owned(), packet.raw_tokens.max(1) as f64)]);
        let req = AdmissionRequest::new(&task.task_id, task.value, demand.clone(), 0.0)?;
        let clear = self.congestion.clear_epoch(&[req], true)?;
        let admitted = !clear.admitted_ids.is_empty();
        let used = if admitted {
            demand
        } else {
            BTreeMap::from([("tokens".to_owned(), 0.0)])
        };
        let quote_cong = self.congestion.observe_epoch(&used)?;
        let shadow_token_price = quote_cong
            .resource_prices
            .get("tokens")
            .copied()
            .unwrap_or(0.0);

        let auc = self.auction.clear(&task.bids)?;
        let consensus = self.judges.quote(&task.task_id, &task.judge_scores)?;
        let blended_prior = 0.5 * task.prior_valid_prob + 0.5 * consensus.p_market;
        let decision = self
            .ladder
            .decide(blended_prior.clamp(0.0, 1.0), task.rng_seed)?;

        let outcome_valid = u8::from(!task.realized_failure);
        let _ = self.judges.settle(&task.task_id, outcome_valid)?;
        let wald_status = self
            .monitor
            .update(if task.realized_failure { 1.0 } else { 0.0 })?;

        let regime_str = match decision.regime {
            Regime::Abstain => "abstain",
            Regime::Verify => "verify",
            Regime::SpotAudit => "spot_audit",
            Regime::Trust => "trust",
        }
        .to_owned();

        Ok(ClearingFloorStep {
            task_id: task.task_id.clone(),
            packed_atom_ids: packet.selected_ids,
            packed_tokens: packet.raw_tokens,
            admitted,
            shadow_token_price,
            winner_id: auc.winner_id,
            clearing_payment: auc.clearing_payment,
            consensus_prob: consensus.p_market,
            effective_judges: consensus.effective_n,
            verification_regime: regime_str,
            verification_tier: decision.tier_id,
            wald_e_value: wald_status.e_value,
            wald_alarm: wald_status.rejected,
        })
    }
}
