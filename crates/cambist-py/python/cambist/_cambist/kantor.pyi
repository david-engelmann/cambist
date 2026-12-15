from typing import Optional
from cambist._cambist import ContextAtom as ContextAtom
class CompiledPacket:
    selected_ids: list[str]
    raw_tokens: int
    effective_tokens: float
class ContextCompiler:
    def __init__(self, shadow_price: float = ..., cache_discount: float = ..., untrusted_surcharge: float = ..., rot_threshold: Optional[int] = ..., rot_rate: float = ...) -> None: ...
    def compile(self, atoms: list[ContextAtom], budget_tokens: Optional[int] = ...) -> CompiledPacket: ...
