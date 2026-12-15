from typing import Optional
class VerificationTier:
    def __init__(self, id: str, cost: float, fn_rate: float, fp_rate: float) -> None: ...
class Decision:
    regime: str
    tier_id: Optional[str]
    expected_value: float
class LadderPolicy:
    def __init__(self, tiers: list[VerificationTier], upside: float, loss: float, abstain_value: float = ..., asr_prior: float = ..., min_audit_rate: float = ..., max_audit_rate: float = ...) -> None: ...
    def decide(self, posterior: float, rng_seed: int = ...) -> Decision: ...
