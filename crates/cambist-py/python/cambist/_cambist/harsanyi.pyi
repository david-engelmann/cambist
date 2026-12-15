class AgentNode:
    def __init__(self, id: str, cost: float, dependencies: list[str] = ...) -> None: ...
class CoalitionObservation:
    def __init__(self, members: list[str], value: float) -> None: ...
class PairwiseInteraction:
    agent_a: str
    agent_b: str
    interaction: float
class AttributionReport:
    optimal_coalition: list[str]
    marginal_deadweight_ids: list[str]
    shapley_values: dict[str, float]
    full_net_welfare: float
    interactions: list[PairwiseInteraction]
class AttributionEngine:
    def __init__(self, nodes: list[AgentNode]) -> None: ...
    def attribute_and_prune(self, observations: list[CoalitionObservation]) -> AttributionReport: ...
