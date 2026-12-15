//! Thin PyO3 0.30.1 ABI3 (`py310`) boundary for `cambist`.
//!
//! Confines all PyO3 macro-generated `unsafe` FFI strictly inside `cambist-py`
//! while delegating all computation to `#![forbid(unsafe_code)]` Rust cores.

use std::collections::BTreeMap;

use cambist::{
    ClearingFloor, ClearingFloorConfig, ClearingFloorStep, ClearingFloorTask, brierbook, chow,
    deror, harsanyi, kamenica, kantor, pigou, scalepan, vickrey, wald, walras, weitzman,
};
use pyo3::exceptions::PyValueError;
use pyo3::prelude::*;

fn to_py_err<E: std::fmt::Display>(err: E) -> PyErr {
    PyValueError::new_err(err.to_string())
}

// ============================================================================
// ClearingFloor composed pipeline
// ============================================================================

#[pyclass(name = "ClearingFloorConfig", from_py_object)]
#[derive(Clone)]
struct PyClearingFloorConfig {
    inner: ClearingFloorConfig,
}

#[pymethods]
impl PyClearingFloorConfig {
    #[new]
    #[pyo3(signature = (token_capacity=40_000.0, target_utilization=0.75, context_budget=2_000, wald_null_rate=0.15, wald_alpha=0.05, upside=65.0, loss=320.0))]
    fn new(
        token_capacity: f64,
        target_utilization: f64,
        context_budget: usize,
        wald_null_rate: f64,
        wald_alpha: f64,
        upside: f64,
        loss: f64,
    ) -> Self {
        Self {
            inner: ClearingFloorConfig {
                token_capacity,
                target_utilization,
                context_budget,
                wald_null_rate,
                wald_alpha,
                upside,
                loss,
            },
        }
    }

    #[getter]
    fn token_capacity(&self) -> f64 {
        self.inner.token_capacity
    }

    #[getter]
    fn context_budget(&self) -> usize {
        self.inner.context_budget
    }
}

#[pyclass(name = "ClearingFloorStep")]
struct PyClearingFloorStep {
    inner: ClearingFloorStep,
}

#[pymethods]
impl PyClearingFloorStep {
    #[getter]
    fn task_id(&self) -> &str {
        &self.inner.task_id
    }
    #[getter]
    fn packed_atom_ids(&self) -> Vec<String> {
        self.inner.packed_atom_ids.clone()
    }
    #[getter]
    fn packed_tokens(&self) -> usize {
        self.inner.packed_tokens
    }
    #[getter]
    fn admitted(&self) -> bool {
        self.inner.admitted
    }
    #[getter]
    fn shadow_token_price(&self) -> f64 {
        self.inner.shadow_token_price
    }
    #[getter]
    fn winner_id(&self) -> Option<String> {
        self.inner.winner_id.clone()
    }
    #[getter]
    fn clearing_payment(&self) -> f64 {
        self.inner.clearing_payment
    }
    #[getter]
    fn consensus_prob(&self) -> f64 {
        self.inner.consensus_prob
    }
    #[getter]
    fn effective_judges(&self) -> f64 {
        self.inner.effective_judges
    }
    #[getter]
    fn verification_regime(&self) -> &str {
        &self.inner.verification_regime
    }
    #[getter]
    fn verification_tier(&self) -> Option<String> {
        self.inner.verification_tier.clone()
    }
    #[getter]
    fn wald_e_value(&self) -> f64 {
        self.inner.wald_e_value
    }
    #[getter]
    fn wald_alarm(&self) -> bool {
        self.inner.wald_alarm
    }
}

#[pyclass(name = "ClearingFloor")]
struct PyClearingFloor {
    inner: ClearingFloor,
    cfg: ClearingFloorConfig,
}

#[pymethods]
impl PyClearingFloor {
    #[new]
    #[pyo3(signature = (config=None))]
    fn new(config: Option<PyClearingFloorConfig>) -> PyResult<Self> {
        let cfg = config.map(|c| c.inner).unwrap_or_default();
        let inner = ClearingFloor::new(&cfg).map_err(to_py_err)?;
        Ok(Self { inner, cfg })
    }

    #[pyo3(signature = (task_id, value, atoms, bids, prior_valid_prob, judge_scores, realized_failure=false, rng_seed=42))]
    #[allow(clippy::too_many_arguments)]
    fn step(
        &mut self,
        task_id: String,
        value: f64,
        atoms: Vec<PyContextAtom>,
        bids: Vec<PyAttributeBid>,
        prior_valid_prob: f64,
        judge_scores: BTreeMap<String, f64>,
        realized_failure: bool,
        rng_seed: u64,
    ) -> PyResult<PyClearingFloorStep> {
        let task = ClearingFloorTask {
            task_id,
            value,
            atoms: atoms.into_iter().map(|a| a.inner).collect(),
            bids: bids.into_iter().map(|b| b.inner).collect(),
            prior_valid_prob,
            judge_scores,
            realized_failure,
            rng_seed,
        };
        let step = self.inner.step(&task, &self.cfg).map_err(to_py_err)?;
        Ok(PyClearingFloorStep { inner: step })
    }
}

// ============================================================================
// 1. vickrey
// ============================================================================

#[pyclass(name = "AttributeBid", from_py_object)]
#[derive(Clone)]
struct PyAttributeBid {
    inner: vickrey::AttributeBid,
}

#[pymethods]
impl PyAttributeBid {
    #[new]
    fn new(bidder_id: String, quality: f64, latency: f64, ask_price: f64) -> PyResult<Self> {
        Ok(Self {
            inner: vickrey::AttributeBid::new(bidder_id, quality, latency, ask_price)
                .map_err(to_py_err)?,
        })
    }
    #[getter]
    fn bidder_id(&self) -> &str {
        &self.inner.bidder_id
    }
    #[getter]
    fn ask_price(&self) -> f64 {
        self.inner.ask_price
    }
}

#[pyclass(name = "ScoreAuctionResult")]
struct PyScoreAuctionResult {
    inner: vickrey::ScoreAuctionResult,
}

#[pymethods]
impl PyScoreAuctionResult {
    #[getter]
    fn winner_id(&self) -> Option<String> {
        self.inner.winner_id.clone()
    }
    #[getter]
    fn clearing_payment(&self) -> f64 {
        self.inner.clearing_payment
    }
    #[getter]
    fn principal_net_surplus(&self) -> f64 {
        self.inner.principal_net_surplus
    }
}

#[pyclass(name = "ScoreAuction")]
struct PyScoreAuction {
    inner: vickrey::ScoreAuction,
}

#[pymethods]
impl PyScoreAuction {
    #[new]
    #[pyo3(signature = (quality_weight=100.0, quality_exponent=1.0, latency_weight=2.0, latency_exponent=1.0, reserve_score=0.0, min_quality=0.0, max_latency=None))]
    fn new(
        quality_weight: f64,
        quality_exponent: f64,
        latency_weight: f64,
        latency_exponent: f64,
        reserve_score: f64,
        min_quality: f64,
        max_latency: Option<f64>,
    ) -> PyResult<Self> {
        Ok(Self {
            inner: vickrey::ScoreAuction::new(
                quality_weight,
                quality_exponent,
                latency_weight,
                latency_exponent,
                reserve_score,
                min_quality,
                max_latency,
            )
            .map_err(to_py_err)?,
        })
    }

    fn clear(&self, bids: Vec<PyAttributeBid>) -> PyResult<PyScoreAuctionResult> {
        let raw: Vec<vickrey::AttributeBid> = bids.into_iter().map(|b| b.inner).collect();
        Ok(PyScoreAuctionResult {
            inner: self.inner.clear(&raw).map_err(to_py_err)?,
        })
    }
}

#[pyfunction]
fn py_design_escrow(
    honest_cost: f64,
    shirk_cost: f64,
    max_slash_bond: f64,
    audit_probability: f64,
    fp_rate: f64,
    fn_rate: f64,
) -> PyResult<(f64, f64, f64)> {
    let e = vickrey::design_escrow(
        honest_cost,
        shirk_cost,
        max_slash_bond,
        audit_probability,
        fp_rate,
        fn_rate,
    )
    .map_err(to_py_err)?;
    Ok((e.base_payment, e.audit_pass_bonus, e.audit_fail_slash))
}

// ============================================================================
// 2. pigou
// ============================================================================

#[pyclass(name = "ResourceDimension", from_py_object)]
#[derive(Clone)]
struct PyResourceDimension {
    inner: pigou::ResourceDimension,
}

#[pymethods]
impl PyResourceDimension {
    #[new]
    #[pyo3(signature = (id, capacity, target_utilization=0.75, min_price=1e-6, max_price=10.0, step_size=0.125, initial_price=None))]
    fn new(
        id: String,
        capacity: f64,
        target_utilization: f64,
        min_price: f64,
        max_price: f64,
        step_size: f64,
        initial_price: Option<f64>,
    ) -> PyResult<Self> {
        Ok(Self {
            inner: pigou::ResourceDimension::new(
                id,
                capacity,
                target_utilization,
                min_price,
                max_price,
                step_size,
                initial_price,
            )
            .map_err(to_py_err)?,
        })
    }
}

#[pyclass(name = "AdmissionRequest", from_py_object)]
#[derive(Clone)]
struct PyAdmissionRequest {
    inner: pigou::AdmissionRequest,
}

#[pymethods]
impl PyAdmissionRequest {
    #[new]
    #[pyo3(signature = (id, value, demands, priority_tip=0.0))]
    fn new(
        id: String,
        value: f64,
        demands: BTreeMap<String, f64>,
        priority_tip: f64,
    ) -> PyResult<Self> {
        Ok(Self {
            inner: pigou::AdmissionRequest::new(id, value, demands, priority_tip)
                .map_err(to_py_err)?,
        })
    }
}

#[pyclass(name = "EpochClearResult")]
struct PyEpochClearResult {
    inner: pigou::EpochClearResult,
}

#[pymethods]
impl PyEpochClearResult {
    #[getter]
    fn admitted_ids(&self) -> Vec<String> {
        self.inner.admitted_ids.clone()
    }
    #[getter]
    fn rejected_below_fee(&self) -> usize {
        self.inner.rejected_below_fee
    }
    #[getter]
    fn rejected_capacity(&self) -> usize {
        self.inner.rejected_capacity
    }
}

#[pyclass(name = "CongestionController")]
struct PyCongestionController {
    inner: pigou::CongestionController,
}

#[pymethods]
impl PyCongestionController {
    #[new]
    #[pyo3(signature = (dimensions, base_token_price=0.0))]
    fn new(dimensions: Vec<PyResourceDimension>, base_token_price: f64) -> PyResult<Self> {
        let raw: Vec<pigou::ResourceDimension> = dimensions.into_iter().map(|d| d.inner).collect();
        Ok(Self {
            inner: pigou::CongestionController::new(raw, base_token_price).map_err(to_py_err)?,
        })
    }

    #[pyo3(signature = (requests, enforce_hard_caps=true))]
    fn clear_epoch(
        &mut self,
        requests: Vec<PyAdmissionRequest>,
        enforce_hard_caps: bool,
    ) -> PyResult<PyEpochClearResult> {
        let raw: Vec<pigou::AdmissionRequest> = requests.into_iter().map(|r| r.inner).collect();
        Ok(PyEpochClearResult {
            inner: self
                .inner
                .clear_epoch(&raw, enforce_hard_caps)
                .map_err(to_py_err)?,
        })
    }

    fn observe_epoch(&mut self, usage: BTreeMap<String, f64>) -> PyResult<BTreeMap<String, f64>> {
        let q = self.inner.observe_epoch(&usage).map_err(to_py_err)?;
        Ok(q.resource_prices)
    }
}

// ============================================================================
// 3. walras
// ============================================================================

#[pyclass(name = "AgentDemand", from_py_object)]
#[derive(Clone)]
struct PyAgentDemand {
    inner: walras::AgentDemand,
}

#[pymethods]
impl PyAgentDemand {
    #[new]
    fn new(agent_id: String, budget: f64, weights: BTreeMap<String, f64>) -> PyResult<Self> {
        Ok(Self {
            inner: walras::AgentDemand::new(agent_id, budget, weights).map_err(to_py_err)?,
        })
    }
}

#[pyclass(name = "MarketEquilibrium")]
struct PyMarketEquilibrium {
    inner: walras::MarketEquilibrium,
}

#[pymethods]
impl PyMarketEquilibrium {
    #[getter]
    fn converged(&self) -> bool {
        self.inner.converged
    }
    #[getter]
    fn envy_free(&self) -> bool {
        self.inner.envy_free
    }
    #[getter]
    fn walras_law_residual(&self) -> f64 {
        self.inner.walras_law_residual
    }
    #[getter]
    fn prices(&self) -> BTreeMap<String, f64> {
        self.inner.prices.clone()
    }
}

#[pyclass(name = "FisherMarket")]
struct PyFisherMarket {
    inner: walras::FisherMarket,
}

#[pymethods]
impl PyFisherMarket {
    #[new]
    #[pyo3(signature = (supplies, max_iterations=1_000, tol=1e-10))]
    fn new(supplies: BTreeMap<String, f64>, max_iterations: usize, tol: f64) -> PyResult<Self> {
        Ok(Self {
            inner: walras::FisherMarket::new(supplies, max_iterations, tol).map_err(to_py_err)?,
        })
    }

    fn clear_leontief(&self, buyers: Vec<PyAgentDemand>) -> PyResult<PyMarketEquilibrium> {
        let raw: Vec<walras::AgentDemand> = buyers.into_iter().map(|b| b.inner).collect();
        Ok(PyMarketEquilibrium {
            inner: self.inner.clear_leontief(&raw).map_err(to_py_err)?,
        })
    }

    fn clear_linear(&self, buyers: Vec<PyAgentDemand>) -> PyResult<PyMarketEquilibrium> {
        let raw: Vec<walras::AgentDemand> = buyers.into_iter().map(|b| b.inner).collect();
        Ok(PyMarketEquilibrium {
            inner: self.inner.clear_linear(&raw).map_err(to_py_err)?,
        })
    }
}

// ============================================================================
// 4. harsanyi
// ============================================================================

#[pyclass(name = "AgentNode", from_py_object)]
#[derive(Clone)]
struct PyAgentNode {
    inner: harsanyi::AgentNode,
}

#[pymethods]
impl PyAgentNode {
    #[new]
    #[pyo3(signature = (id, cost, dependencies=vec![]))]
    fn new(id: String, cost: f64, dependencies: Vec<String>) -> Self {
        Self {
            inner: harsanyi::AgentNode {
                id,
                cost,
                dependencies,
            },
        }
    }
}

#[pyclass(name = "CoalitionObservation", from_py_object)]
#[derive(Clone)]
struct PyCoalitionObservation {
    inner: harsanyi::CoalitionObservation,
}

#[pymethods]
impl PyCoalitionObservation {
    #[new]
    fn new(members: Vec<String>, value: f64) -> PyResult<Self> {
        Ok(Self {
            inner: harsanyi::CoalitionObservation::new(members, value).map_err(to_py_err)?,
        })
    }
}

#[pyclass(name = "AttributionReport")]
struct PyAttributionReport {
    inner: harsanyi::AttributionReport,
}

#[pymethods]
impl PyAttributionReport {
    #[getter]
    fn optimal_coalition(&self) -> Vec<String> {
        self.inner.optimal_coalition.clone()
    }
    #[getter]
    fn marginal_deadweight_ids(&self) -> Vec<String> {
        self.inner.marginal_deadweight_ids.clone()
    }
    #[getter]
    fn shapley_values(&self) -> BTreeMap<String, f64> {
        self.inner.shapley_values.clone()
    }
}

#[pyclass(name = "AttributionEngine")]
struct PyAttributionEngine {
    inner: harsanyi::AttributionEngine,
}

#[pymethods]
impl PyAttributionEngine {
    #[new]
    fn new(nodes: Vec<PyAgentNode>) -> PyResult<Self> {
        let raw: Vec<harsanyi::AgentNode> = nodes.into_iter().map(|n| n.inner).collect();
        Ok(Self {
            inner: harsanyi::AttributionEngine::new(raw).map_err(to_py_err)?,
        })
    }

    fn attribute_and_prune(
        &self,
        observations: Vec<PyCoalitionObservation>,
    ) -> PyResult<PyAttributionReport> {
        let raw: Vec<harsanyi::CoalitionObservation> =
            observations.into_iter().map(|o| o.inner).collect();
        Ok(PyAttributionReport {
            inner: self.inner.attribute_and_prune(&raw).map_err(to_py_err)?,
        })
    }
}

// ============================================================================
// 5. wald
// ============================================================================

#[pyclass(name = "AuditStatus")]
struct PyAuditStatus {
    inner: wald::AuditStatus,
}

#[pymethods]
impl PyAuditStatus {
    #[getter]
    fn n(&self) -> usize {
        self.inner.n
    }
    #[getter]
    fn e_value(&self) -> f64 {
        self.inner.e_value
    }
    #[getter]
    fn rejected(&self) -> bool {
        self.inner.rejected
    }
    #[getter]
    fn ci_low(&self) -> f64 {
        self.inner.ci_low
    }
    #[getter]
    fn ci_high(&self) -> f64 {
        self.inner.ci_high
    }
}

#[pyclass(name = "EProcess")]
struct PyEProcess {
    inner: wald::EProcess,
}

#[pymethods]
impl PyEProcess {
    #[new]
    #[pyo3(signature = (null_mean=0.15, alpha=0.05, side="greater", strategy="ons", cs_grid_size=200))]
    fn new(
        null_mean: f64,
        alpha: f64,
        side: &str,
        strategy: &str,
        cs_grid_size: usize,
    ) -> PyResult<Self> {
        let s = match side {
            "greater" => wald::Side::Greater,
            "less" => wald::Side::Less,
            "two_sided" => wald::Side::TwoSided,
            _ => return Err(PyValueError::new_err("unknown side")),
        };
        let st = match strategy {
            "ons" => wald::Strategy::Ons,
            "kelly" => wald::Strategy::Kelly,
            "mixture" => wald::Strategy::Mixture,
            _ => return Err(PyValueError::new_err("unknown strategy")),
        };
        Ok(Self {
            inner: wald::EProcess::new(null_mean, alpha, s, st, cs_grid_size).map_err(to_py_err)?,
        })
    }

    fn update(&mut self, x: f64) -> PyResult<PyAuditStatus> {
        Ok(PyAuditStatus {
            inner: self.inner.update(x).map_err(to_py_err)?,
        })
    }

    fn update_batch(&mut self, xs: Vec<f64>) -> PyResult<PyAuditStatus> {
        Ok(PyAuditStatus {
            inner: self.inner.update_batch(&xs).map_err(to_py_err)?,
        })
    }
}

#[pyfunction]
fn py_ebh_discoveries(e_values: Vec<f64>, alpha: f64) -> PyResult<Vec<usize>> {
    wald::ebh_discoveries(&e_values, alpha).map_err(to_py_err)
}

// ============================================================================
// 6. chow
// ============================================================================

#[pyclass(name = "VerificationTier", from_py_object)]
#[derive(Clone)]
struct PyVerificationTier {
    inner: chow::VerificationTier,
}

#[pymethods]
impl PyVerificationTier {
    #[new]
    fn new(id: String, cost: f64, fn_rate: f64, fp_rate: f64) -> Self {
        Self {
            inner: chow::VerificationTier {
                id,
                cost,
                fn_rate,
                fp_rate,
            },
        }
    }
}

#[pyclass(name = "Decision")]
struct PyDecision {
    inner: chow::Decision,
}

#[pymethods]
impl PyDecision {
    #[getter]
    fn regime(&self) -> &'static str {
        self.inner.regime.as_str()
    }
    #[getter]
    fn tier_id(&self) -> Option<String> {
        self.inner.tier_id.clone()
    }
    #[getter]
    fn expected_value(&self) -> f64 {
        self.inner.expected_value
    }
}

#[pyclass(name = "LadderPolicy")]
struct PyLadderPolicy {
    inner: chow::LadderPolicy,
}

#[pymethods]
impl PyLadderPolicy {
    #[new]
    #[pyo3(signature = (tiers, upside, loss, abstain_value=0.0, asr_prior=0.11, min_audit_rate=0.02, max_audit_rate=0.35))]
    fn new(
        tiers: Vec<PyVerificationTier>,
        upside: f64,
        loss: f64,
        abstain_value: f64,
        asr_prior: f64,
        min_audit_rate: f64,
        max_audit_rate: f64,
    ) -> PyResult<Self> {
        let raw: Vec<chow::VerificationTier> = tiers.into_iter().map(|t| t.inner).collect();
        Ok(Self {
            inner: chow::LadderPolicy::new(
                raw,
                upside,
                loss,
                abstain_value,
                asr_prior,
                min_audit_rate,
                max_audit_rate,
            )
            .map_err(to_py_err)?,
        })
    }

    #[pyo3(signature = (posterior, rng_seed=42))]
    fn decide(&self, posterior: f64, rng_seed: u64) -> PyResult<PyDecision> {
        Ok(PyDecision {
            inner: self.inner.decide(posterior, rng_seed).map_err(to_py_err)?,
        })
    }
}

// ============================================================================
// 7. weitzman
// ============================================================================

#[pyclass(name = "CandidateBox", from_py_object)]
#[derive(Clone)]
struct PyCandidateBox {
    inner: weitzman::CandidateBox,
}

#[pymethods]
impl PyCandidateBox {
    #[staticmethod]
    #[pyo3(signature = (id, cost, alpha, beta, scale=100.0, shift=0.0, prerequisite_ids=vec![]))]
    fn beta(
        id: String,
        cost: f64,
        alpha: f64,
        beta: f64,
        scale: f64,
        shift: f64,
        prerequisite_ids: Vec<String>,
    ) -> PyResult<Self> {
        Ok(Self {
            inner: weitzman::CandidateBox::beta(
                id,
                cost,
                alpha,
                beta,
                scale,
                shift,
                prerequisite_ids,
            )
            .map_err(to_py_err)?,
        })
    }

    #[staticmethod]
    #[pyo3(signature = (id, cost, values, probs, prerequisite_ids=vec![]))]
    fn discrete(
        id: String,
        cost: f64,
        values: Vec<f64>,
        probs: Vec<f64>,
        prerequisite_ids: Vec<String>,
    ) -> PyResult<Self> {
        Ok(Self {
            inner: weitzman::CandidateBox::discrete(id, cost, values, probs, prerequisite_ids)
                .map_err(to_py_err)?,
        })
    }
}

#[pyclass(name = "SearchStep")]
struct PySearchStep {
    inner: weitzman::SearchStep,
}

#[pymethods]
impl PySearchStep {
    #[getter]
    fn action(&self) -> &'static str {
        self.inner.action.as_str()
    }
    #[getter]
    fn probe_ids(&self) -> Vec<String> {
        self.inner.probe_ids.clone()
    }
    #[getter]
    fn current_best(&self) -> Option<f64> {
        self.inner.current_best
    }
}

#[pyclass(name = "PandoraScheduler")]
struct PyPandoraScheduler {
    inner: weitzman::PandoraScheduler,
}

#[pymethods]
impl PyPandoraScheduler {
    #[new]
    #[pyo3(signature = (boxes, outside_option=None))]
    fn new(boxes: Vec<PyCandidateBox>, outside_option: Option<f64>) -> PyResult<Self> {
        let raw: Vec<weitzman::CandidateBox> = boxes.into_iter().map(|b| b.inner).collect();
        Ok(Self {
            inner: weitzman::PandoraScheduler::new(raw, outside_option).map_err(to_py_err)?,
        })
    }

    fn next_action(&self) -> PySearchStep {
        PySearchStep {
            inner: self.inner.next_action(),
        }
    }

    fn record_outcome(&mut self, box_id: String, realized_value: f64) -> PyResult<()> {
        self.inner
            .record_outcome(&box_id, realized_value)
            .map_err(to_py_err)
    }
}

// ============================================================================
// 8. kantor
// ============================================================================

#[pyclass(name = "ContextAtom", from_py_object)]
#[derive(Clone)]
struct PyContextAtom {
    inner: kantor::ContextAtom,
}

#[pymethods]
impl PyContextAtom {
    #[new]
    #[pyo3(signature = (id, tokens, expected_gain, hop_depth=0, branching_factor=1.0, cache_prefix_group=None, is_cached_prefix=false, trust_tier="internal", dependencies=vec![]))]
    #[allow(clippy::too_many_arguments)]
    fn new(
        id: String,
        tokens: usize,
        expected_gain: f64,
        hop_depth: u32,
        branching_factor: f64,
        cache_prefix_group: Option<String>,
        is_cached_prefix: bool,
        trust_tier: &str,
        dependencies: Vec<String>,
    ) -> PyResult<Self> {
        let tier = match trust_tier {
            "trusted" => kantor::TrustTier::Trusted,
            "internal" => kantor::TrustTier::Internal,
            "external_untrusted" => kantor::TrustTier::ExternalUntrusted,
            _ => return Err(PyValueError::new_err("unknown trust_tier")),
        };
        Ok(Self {
            inner: kantor::ContextAtom::new(
                id,
                tokens,
                expected_gain,
                hop_depth,
                branching_factor,
                cache_prefix_group,
                is_cached_prefix,
                tier,
                dependencies,
            )
            .map_err(to_py_err)?,
        })
    }
}

#[pyclass(name = "CompiledPacket")]
struct PyCompiledPacket {
    inner: kantor::CompiledPacket,
}

#[pymethods]
impl PyCompiledPacket {
    #[getter]
    fn selected_ids(&self) -> Vec<String> {
        self.inner.selected_ids.clone()
    }
    #[getter]
    fn raw_tokens(&self) -> usize {
        self.inner.raw_tokens
    }
    #[getter]
    fn effective_tokens(&self) -> f64 {
        self.inner.effective_tokens
    }
}

#[pyclass(name = "ContextCompiler")]
struct PyContextCompiler {
    inner: kantor::ContextCompiler,
}

#[pymethods]
impl PyContextCompiler {
    #[new]
    #[pyo3(signature = (shadow_price=0.01, cache_discount=0.1, untrusted_surcharge=1.5, rot_threshold=Some(3_000), rot_rate=1.2))]
    fn new(
        shadow_price: f64,
        cache_discount: f64,
        untrusted_surcharge: f64,
        rot_threshold: Option<usize>,
        rot_rate: f64,
    ) -> PyResult<Self> {
        Ok(Self {
            inner: kantor::ContextCompiler::new(
                shadow_price,
                cache_discount,
                untrusted_surcharge,
                rot_threshold,
                rot_rate,
            )
            .map_err(to_py_err)?,
        })
    }

    #[pyo3(signature = (atoms, budget_tokens=None))]
    fn compile(
        &self,
        atoms: Vec<PyContextAtom>,
        budget_tokens: Option<usize>,
    ) -> PyResult<PyCompiledPacket> {
        let raw: Vec<kantor::ContextAtom> = atoms.into_iter().map(|a| a.inner).collect();
        Ok(PyCompiledPacket {
            inner: self.inner.compile(&raw, budget_tokens).map_err(to_py_err)?,
        })
    }
}

// ============================================================================
// 9. brierbook
// ============================================================================

#[pyclass(name = "Consensus")]
struct PyConsensus {
    inner: brierbook::Consensus,
}

#[pymethods]
impl PyConsensus {
    #[getter]
    fn p_market(&self) -> f64 {
        self.inner.p_market
    }
    #[getter]
    fn effective_n(&self) -> f64 {
        self.inner.effective_n
    }
}

#[pyclass(name = "Market")]
struct PyMarket {
    inner: brierbook::Market,
}

#[pymethods]
impl PyMarket {
    #[new]
    #[pyo3(signature = (judges, initial_bankroll=100.0, liquidity_b=50.0, kelly_fraction=0.25, corr_penalty=1.0, shrinkage_k=4.0, bankroll_floor=1.0))]
    fn new(
        judges: Vec<String>,
        initial_bankroll: f64,
        liquidity_b: f64,
        kelly_fraction: f64,
        corr_penalty: f64,
        shrinkage_k: f64,
        bankroll_floor: f64,
    ) -> PyResult<Self> {
        Ok(Self {
            inner: brierbook::Market::new(
                judges,
                initial_bankroll,
                liquidity_b,
                kelly_fraction,
                corr_penalty,
                shrinkage_k,
                bankroll_floor,
                brierbook::ScoringRule::Brier,
            )
            .map_err(to_py_err)?,
        })
    }

    fn quote(
        &mut self,
        market_id: String,
        predictions: BTreeMap<String, f64>,
    ) -> PyResult<PyConsensus> {
        Ok(PyConsensus {
            inner: self
                .inner
                .quote(&market_id, &predictions)
                .map_err(to_py_err)?,
        })
    }

    fn settle(&mut self, market_id: String, outcome: u8) -> PyResult<f64> {
        let rep = self.inner.settle(&market_id, outcome).map_err(to_py_err)?;
        Ok(rep.market_brier_loss)
    }
}

#[pyfunction]
fn py_score_bts(votes: Vec<usize>, predictions: Vec<Vec<f64>>) -> PyResult<usize> {
    let res = brierbook::score_bts(&votes, &predictions).map_err(to_py_err)?;
    Ok(res.winning_option)
}

// ============================================================================
// 10. kamenica
// ============================================================================

#[pyclass(name = "OptimalChannel")]
struct PyOptimalChannel {
    inner: kamenica::OptimalChannel,
}

#[pymethods]
impl PyOptimalChannel {
    #[getter]
    fn active_actions(&self) -> Vec<usize> {
        self.inner.active_actions.clone()
    }
    #[getter]
    fn mutual_information_nats(&self) -> f64 {
        self.inner.mutual_information_nats
    }
}

#[pyclass(name = "InattentionCompiler")]
struct PyInattentionCompiler {
    inner: kamenica::InattentionCompiler,
}

#[pymethods]
impl PyInattentionCompiler {
    #[new]
    #[pyo3(signature = (prior, payoffs, info_cost_per_nat=0.25, max_iterations=600, tol=1e-12))]
    fn new(
        prior: Vec<f64>,
        payoffs: Vec<Vec<f64>>,
        info_cost_per_nat: f64,
        max_iterations: usize,
        tol: f64,
    ) -> PyResult<Self> {
        Ok(Self {
            inner: kamenica::InattentionCompiler::new(
                prior,
                payoffs,
                info_cost_per_nat,
                max_iterations,
                tol,
            )
            .map_err(to_py_err)?,
        })
    }

    fn compile(&self) -> PyResult<PyOptimalChannel> {
        Ok(PyOptimalChannel {
            inner: self.inner.compile().map_err(to_py_err)?,
        })
    }
}

#[pyfunction]
fn py_solve_binary_persuasion(prior: f64, receiver_threshold: f64) -> PyResult<(f64, f64)> {
    let res = kamenica::solve_binary_persuasion(prior, receiver_threshold).map_err(to_py_err)?;
    Ok((res.persuaded_approval_rate, res.honest_approval_rate))
}

// ============================================================================
// 11. deror
// ============================================================================

#[pyclass(name = "ResourceRequest", from_py_object)]
#[derive(Clone)]
struct PyResourceRequest {
    inner: deror::ResourceRequest,
}

#[pymethods]
impl PyResourceRequest {
    #[new]
    fn new(agent_id: String, preferences: Vec<String>, bid: f64) -> PyResult<Self> {
        Ok(Self {
            inner: deror::ResourceRequest::new(agent_id, preferences, bid).map_err(to_py_err)?,
        })
    }
}

#[pyclass(name = "MatchResult")]
struct PyMatchResult {
    inner: deror::MatchResult,
}

#[pymethods]
impl PyMatchResult {
    #[getter]
    fn assignments(&self) -> BTreeMap<String, String> {
        self.inner.assignments.clone()
    }
    #[getter]
    fn clearing_prices(&self) -> BTreeMap<String, f64> {
        self.inner.clearing_prices.clone()
    }
}

#[pyclass(name = "Clearinghouse")]
struct PyClearinghouse {
    inner: deror::Clearinghouse,
}

#[pymethods]
impl PyClearinghouse {
    #[new]
    #[pyo3(signature = (initial_karma=100.0, demurrage_rate=0.05, max_karma=500.0, rebate_debits=true))]
    fn new(
        initial_karma: f64,
        demurrage_rate: f64,
        max_karma: f64,
        rebate_debits: bool,
    ) -> PyResult<Self> {
        Ok(Self {
            inner: deror::Clearinghouse::with_rebate(
                initial_karma,
                demurrage_rate,
                max_karma,
                rebate_debits,
            )
            .map_err(to_py_err)?,
        })
    }

    fn register_agent(&mut self, agent_id: String) -> PyResult<()> {
        self.inner.register_agent(agent_id).map_err(to_py_err)
    }

    fn karma_balance(&self, agent_id: String) -> PyResult<f64> {
        self.inner.karma_balance(&agent_id).map_err(to_py_err)
    }

    fn match_resources(
        &mut self,
        requests: Vec<PyResourceRequest>,
        capacities: BTreeMap<String, usize>,
    ) -> PyResult<PyMatchResult> {
        let raw: Vec<deror::ResourceRequest> = requests.into_iter().map(|r| r.inner).collect();
        Ok(PyMatchResult {
            inner: self
                .inner
                .match_resources(&raw, &capacities)
                .map_err(to_py_err)?,
        })
    }
}

// ============================================================================
// 12. scalepan
// ============================================================================

#[pyfunction]
fn py_u01(seed: u64) -> f64 {
    scalepan::u01(seed)
}

#[pyfunction]
fn py_brier_loss(preds: Vec<f64>, outcomes: Vec<f64>) -> PyResult<f64> {
    scalepan::brier_loss(&preds, &outcomes).map_err(to_py_err)
}

#[pyfunction]
fn py_exact_shapley(coalition_values: Vec<f64>, n_players: usize) -> PyResult<Vec<f64>> {
    scalepan::exact_shapley(&coalition_values, n_players).map_err(to_py_err)
}

#[pyfunction]
fn py_paired_mean_delta(mech: Vec<f64>, base: Vec<f64>) -> PyResult<f64> {
    let sum = scalepan::paired_summary(&mech, &base).map_err(to_py_err)?;
    Ok(sum.mean_delta)
}

fn register_sub(
    py: Python<'_>,
    parent: &Bound<'_, PyModule>,
    name: &str,
    build: impl FnOnce(&Bound<'_, PyModule>) -> PyResult<()>,
) -> PyResult<()> {
    let sub = PyModule::new(py, name)?;
    build(&sub)?;
    parent.add_submodule(&sub)?;
    let sys_modules = py.import("sys")?.getattr("modules")?;
    sys_modules.set_item(format!("cambist._cambist.{name}"), &sub)?;
    Ok(())
}

#[pymodule]
fn _cambist(py: Python<'_>, m: &Bound<'_, PyModule>) -> PyResult<()> {
    m.add_class::<PyClearingFloorConfig>()?;
    m.add_class::<PyClearingFloorStep>()?;
    m.add_class::<PyClearingFloor>()?;
    m.add_class::<PyAttributeBid>()?;
    m.add_class::<PyContextAtom>()?;

    register_sub(py, m, "vickrey", |s| {
        s.add_class::<PyAttributeBid>()?;
        s.add_class::<PyScoreAuctionResult>()?;
        s.add_class::<PyScoreAuction>()?;
        s.add_function(wrap_pyfunction!(py_design_escrow, s)?)?;
        Ok(())
    })?;
    register_sub(py, m, "pigou", |s| {
        s.add_class::<PyResourceDimension>()?;
        s.add_class::<PyAdmissionRequest>()?;
        s.add_class::<PyEpochClearResult>()?;
        s.add_class::<PyCongestionController>()?;
        Ok(())
    })?;
    register_sub(py, m, "walras", |s| {
        s.add_class::<PyAgentDemand>()?;
        s.add_class::<PyMarketEquilibrium>()?;
        s.add_class::<PyFisherMarket>()?;
        Ok(())
    })?;
    register_sub(py, m, "harsanyi", |s| {
        s.add_class::<PyAgentNode>()?;
        s.add_class::<PyCoalitionObservation>()?;
        s.add_class::<PyAttributionReport>()?;
        s.add_class::<PyAttributionEngine>()?;
        Ok(())
    })?;
    register_sub(py, m, "wald", |s| {
        s.add_class::<PyAuditStatus>()?;
        s.add_class::<PyEProcess>()?;
        s.add_function(wrap_pyfunction!(py_ebh_discoveries, s)?)?;
        Ok(())
    })?;
    register_sub(py, m, "chow", |s| {
        s.add_class::<PyVerificationTier>()?;
        s.add_class::<PyDecision>()?;
        s.add_class::<PyLadderPolicy>()?;
        Ok(())
    })?;
    register_sub(py, m, "weitzman", |s| {
        s.add_class::<PyCandidateBox>()?;
        s.add_class::<PySearchStep>()?;
        s.add_class::<PyPandoraScheduler>()?;
        Ok(())
    })?;
    register_sub(py, m, "kantor", |s| {
        s.add_class::<PyContextAtom>()?;
        s.add_class::<PyCompiledPacket>()?;
        s.add_class::<PyContextCompiler>()?;
        Ok(())
    })?;
    register_sub(py, m, "brierbook", |s| {
        s.add_class::<PyConsensus>()?;
        s.add_class::<PyMarket>()?;
        s.add_function(wrap_pyfunction!(py_score_bts, s)?)?;
        Ok(())
    })?;
    register_sub(py, m, "kamenica", |s| {
        s.add_class::<PyOptimalChannel>()?;
        s.add_class::<PyInattentionCompiler>()?;
        s.add_function(wrap_pyfunction!(py_solve_binary_persuasion, s)?)?;
        Ok(())
    })?;
    register_sub(py, m, "deror", |s| {
        s.add_class::<PyResourceRequest>()?;
        s.add_class::<PyMatchResult>()?;
        s.add_class::<PyClearinghouse>()?;
        Ok(())
    })?;
    register_sub(py, m, "scalepan", |s| {
        s.add_function(wrap_pyfunction!(py_u01, s)?)?;
        s.add_function(wrap_pyfunction!(py_brier_loss, s)?)?;
        s.add_function(wrap_pyfunction!(py_exact_shapley, s)?)?;
        s.add_function(wrap_pyfunction!(py_paired_mean_delta, s)?)?;
        Ok(())
    })?;
    Ok(())
}
