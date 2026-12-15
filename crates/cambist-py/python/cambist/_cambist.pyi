from typing import Optional

class AttributeBid:
    bidder_id: str
    ask_price: float
    def __init__(self, bidder_id: str, quality: float, latency: float, ask_price: float) -> None: ...

class ContextAtom:
    def __init__(
        self,
        id: str,
        tokens: int,
        expected_gain: float,
        hop_depth: int = 0,
        branching_factor: float = 1.0,
        cache_prefix_group: Optional[str] = None,
        is_cached_prefix: bool = False,
        trust_tier: str = "internal",
        dependencies: list[str] = ...,
    ) -> None: ...

class ClearingFloorConfig:
    token_capacity: float
    context_budget: int
    def __init__(
        self,
        token_capacity: float = 40000.0,
        target_utilization: float = 0.75,
        context_budget: int = 2000,
        wald_null_rate: float = 0.15,
        wald_alpha: float = 0.05,
        upside: float = 65.0,
        loss: float = 320.0,
    ) -> None: ...

class ClearingFloorStep:
    task_id: str
    packed_atom_ids: list[str]
    packed_tokens: int
    admitted: bool
    shadow_token_price: float
    winner_id: Optional[str]
    clearing_payment: float
    consensus_prob: float
    effective_judges: float
    verification_regime: str
    verification_tier: Optional[str]
    wald_e_value: float
    wald_alarm: bool

class ClearingFloor:
    def __init__(self, config: Optional[ClearingFloorConfig] = None) -> None: ...
    def step(
        self,
        task_id: str,
        value: float,
        atoms: list[ContextAtom],
        bids: list[AttributeBid],
        prior_valid_prob: float,
        judge_scores: dict[str, float],
        realized_failure: bool = False,
        rng_seed: int = 42,
    ) -> ClearingFloorStep: ...
