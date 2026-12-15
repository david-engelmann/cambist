"""cambist: Unified agent-economics and mechanism-design suite."""

from . import (
    brierbook,
    chow,
    deror,
    harsanyi,
    kamenica,
    kantor,
    pigou,
    scalepan,
    vickrey,
    wald,
    walras,
    weitzman,
)
from ._cambist import (
    AttributeBid,
    ClearingFloor,
    ClearingFloorConfig,
    ClearingFloorStep,
    ContextAtom,
)

__version__ = "1.0.0"

__all__ = [
    "AttributeBid",
    "ClearingFloor",
    "ClearingFloorConfig",
    "ClearingFloorStep",
    "ContextAtom",
    "__version__",
    "brierbook",
    "chow",
    "deror",
    "harsanyi",
    "kamenica",
    "kantor",
    "pigou",
    "scalepan",
    "vickrey",
    "wald",
    "walras",
    "weitzman",
]
