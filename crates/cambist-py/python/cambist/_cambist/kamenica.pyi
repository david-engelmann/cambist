from typing import Optional
class OptimalChannel:
    active_actions: list[int]
    mutual_information_nats: float
    net_attentional_welfare: float
class InattentionCompiler:
    def __init__(self, prior: list[float], payoffs: list[list[float]], info_cost_per_nat: float = ..., max_iterations: int = ..., tol: float = ...) -> None: ...
    def compile(self) -> OptimalChannel: ...
class DisclosureAuditReport:
    mutual_information_nats: float
    sender_persuasion_gain: float
    receiver_information_loss: float
def py_solve_binary_persuasion(prior: float, receiver_threshold: float) -> tuple[float, float]: ...
def py_audit_disclosure(counts: list[list[int]], receiver_payoffs: list[list[float]], sender_payoffs: list[list[float]], reference_prior: Optional[list[float]] = ...) -> DisclosureAuditReport: ...
