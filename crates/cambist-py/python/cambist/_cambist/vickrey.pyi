from typing import Optional
from cambist._cambist import AttributeBid as AttributeBid
class ScoreAuctionResult:
    winner_id: Optional[str]
    clearing_payment: float
    principal_net_surplus: float
class ScoreAuction:
    def __init__(self, quality_weight: float = ..., quality_exponent: float = ..., latency_weight: float = ..., latency_exponent: float = ..., reserve_score: float = ..., min_quality: float = ..., max_latency: Optional[float] = ...) -> None: ...
    def clear(self, bids: list[AttributeBid]) -> ScoreAuctionResult: ...
def py_design_escrow(honest_cost: float, shirk_cost: float, max_slash_bond: float, audit_probability: float, fp_rate: float, fn_rate: float) -> tuple[float, float, float]: ...
