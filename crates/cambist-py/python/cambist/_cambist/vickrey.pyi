from typing import Optional
from cambist._cambist import AttributeBid as AttributeBid
class ScoreAuctionResult:
    winner_id: Optional[str]
    clearing_payment: float
    winning_ask: float
    information_rent: float
    principal_net_surplus: float
class ScoreAuction:
    def __init__(self, quality_weight: float = ..., quality_exponent: float = ..., latency_weight: float = ..., latency_exponent: float = ..., reserve_score: float = ..., min_quality: float = ..., max_latency: Optional[float] = ...) -> None: ...
    def evaluate_valuation(self, quality: float, latency: float) -> float: ...
    def clear(self, bids: list[AttributeBid]) -> ScoreAuctionResult: ...
class PackageBid:
    def __init__(self, bidder_id: str, package_id: str, tasks: list[str], ask_cost: float) -> None: ...
class VcgProcurementResult:
    winning_package_ids: list[str]
    winning_bidders: dict[str, str]
    vcg_payments: dict[str, float]
    fallback_tasks: list[str]
    total_vcg_spend: float
    total_social_cost: float
class MoralHazardEscrow:
    base_payment: float
    audit_pass_bonus: float
    audit_fail_slash: float
    audit_probability: float
def py_procure_vcg(tasks: list[str], bids: list[PackageBid], reserve_cost_per_task: float) -> VcgProcurementResult: ...
def py_design_escrow(honest_cost: float, shirk_cost: float, max_slash_bond: float, audit_probability: float, fp_rate: float, fn_rate: float) -> MoralHazardEscrow: ...
def py_optimize_escrow_schedule(honest_cost: float, shirk_cost: float, max_slash_bond: float, audit_cost: float, fp_rate: float, fn_rate: float) -> MoralHazardEscrow: ...
