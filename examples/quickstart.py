"""Quickstart covering cambist Rust-backed Python submodules and ClearingFloor."""

import cambist
import cambist.brierbook
import cambist.kantor
import cambist.pigou
import cambist.scalepan
import cambist.vickrey
import cambist.wald


def main() -> None:
    auction = cambist.vickrey.ScoreAuction(min_quality=0.70)
    res = auction.clear(
        [
            cambist.vickrey.AttributeBid("agent_a", 0.95, 1.5, 14.0),
            cambist.vickrey.AttributeBid("agent_b", 0.88, 2.2, 11.0),
        ]
    )
    assert res.winner_id == "agent_a"

    mon = cambist.wald.EProcess(0.15, 0.05, "greater", "ons", 200)
    st = mon.update_batch([1.0, 0.0, 1.0, 1.0, 0.0, 1.0, 1.0, 0.0, 1.0])
    assert st.rejected

    comp = cambist.kantor.ContextCompiler()
    pkt = comp.compile_with_overlaps(
        [
            cambist.kantor.ContextAtom("a", 120, 8.0),
            cambist.kantor.ContextAtom("b", 120, 7.5),
        ],
        [cambist.kantor.OverlapPenalty("a", "b", 6.5)],
        160,
    )
    assert len(pkt.selected_ids) == 1

    floor = cambist.ClearingFloor()
    step = floor.step(
        "task_1",
        45.0,
        [cambist.ContextAtom("sys", 320, 6.0)],
        [cambist.AttributeBid("agent_a", 0.93, 1.4, 12.0)],
        0.90,
        {"llm_a": 0.90, "llm_b": 0.88, "det_check": 0.92},
    )
    assert step.admitted and step.winner_id == "agent_a"
    print(
        f"cambist v{cambist.__version__}: winner={step.winner_id} "
        f"regime={step.verification_regime} e={step.wald_e_value:.3f}"
    )


if __name__ == "__main__":
    main()
