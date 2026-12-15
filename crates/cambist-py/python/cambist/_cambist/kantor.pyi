from typing import Optional
from cambist._cambist import ContextAtom as ContextAtom
class OverlapPenalty:
    def __init__(self, atom_a: str, atom_b: str, penalty: float) -> None: ...
class MemoryEntry:
    def __init__(self, id: str, tokens: int, expected_reads: float, gain_per_read: float, decay_rate: float) -> None: ...
class CompiledPacket:
    selected_ids: list[str]
    raw_tokens: int
    effective_tokens: float
class WriteDecision:
    approved: bool
    pv_reads: float
    write_cost: float
    net_value: float
class CompactionPlan:
    retained_ids: list[str]
    evicted_ids: list[str]
    used_tokens: int
    total_net_value: float
class ContextCompiler:
    def __init__(self, shadow_price: float = ..., cache_discount: float = ..., untrusted_surcharge: float = ..., rot_threshold: Optional[int] = ..., rot_rate: float = ...) -> None: ...
    def compile(self, atoms: list[ContextAtom], budget_tokens: Optional[int] = ...) -> CompiledPacket: ...
    def compile_with_overlaps(self, atoms: list[ContextAtom], overlaps: list[OverlapPenalty], budget_tokens: Optional[int] = ...) -> CompiledPacket: ...
    def should_write(self, write_tokens: int, expected_reads: float, gain_per_read: float, decay_rate: float) -> WriteDecision: ...
    def compact_memory(self, entries: list[MemoryEntry], capacity_tokens: Optional[int] = ...) -> CompactionPlan: ...
