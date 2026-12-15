"""End-to-end tests for all 12 cambist Python submodules and ClearingFloor."""

import cambist
import cambist.brierbook
import cambist.chow
import cambist.deror
import cambist.harsanyi
import cambist.kamenica
import cambist.kantor
import cambist.pigou
import cambist.scalepan
import cambist.vickrey
import cambist.wald
import cambist.walras
import cambist.weitzman


def test_version_and_submodules() -> None:
    assert cambist.__version__ == "1.0.0"

    # 1. vickrey
    auc = cambist.vickrey.ScoreAuction(min_quality=0.7)
    res = auc.clear([
        cambist.vickrey.AttributeBid("fast", 0.95, 1.5, 14.0),
        cambist.vickrey.AttributeBid("mid", 0.88, 2.0, 12.0),
    ])
    assert res.winner_id == "fast"
    base, bonus, slash = cambist.vickrey.design_escrow(12.0, 6.0, 18.0, 0.35, 0.02, 0.05)
    assert slash > 0.0 and base >= 0.0 and bonus >= 0.0

    # 2. pigou
    ctrl = cambist.pigou.CongestionController([cambist.pigou.ResourceDimension("tpm", 1000.0, initial_price=0.01)])
    clr = ctrl.clear_epoch([cambist.pigou.AdmissionRequest("r1", 50.0, {"tpm": 100.0})])
    assert clr.admitted_ids == ["r1"]
    assert ctrl.observe_epoch({"tpm": 100.0})["tpm"] >= 0.0

    # 3. walras
    fm = cambist.walras.FisherMarket({"gpu": 10.0, "tok": 100.0})
    eq = fm.clear_leontief([
        cambist.walras.AgentDemand("a", 50.0, {"gpu": 1.0, "tok": 10.0}),
        cambist.walras.AgentDemand("b", 50.0, {"gpu": 2.0, "tok": 5.0}),
    ])
    assert eq.converged and eq.envy_free

    # 4. harsanyi
    eng = cambist.harsanyi.AttributionEngine([
        cambist.harsanyi.AgentNode("p", 1.0),
        cambist.harsanyi.AgentNode("r", 2.0, ["p"]),
    ])
    rep = eng.attribute_and_prune([
        cambist.harsanyi.CoalitionObservation([], 0.0),
        cambist.harsanyi.CoalitionObservation(["p"], 5.0),
        cambist.harsanyi.CoalitionObservation(["p", "r"], 25.0),
    ])
    assert rep.optimal_coalition == ["p", "r"]

    # 5. wald
    ep = cambist.wald.EProcess(null_mean=0.15, alpha=0.05)
    st = ep.update_batch([1.0, 0.0, 1.0, 1.0, 0.0, 1.0, 1.0, 0.0, 1.0])
    assert st.n == 9 and st.rejected
    assert cambist.wald.ebh_discoveries([100.0, 50.0, 0.5], 0.05) == [0, 1]

    # 6. chow
    pol = cambist.chow.LadderPolicy([
        cambist.chow.VerificationTier("det", 0.8, 0.22, 0.02),
        cambist.chow.VerificationTier("llm", 4.0, 0.07, 0.015),
    ], 65.0, 320.0)
    dec = pol.decide(0.78, 42)
    assert dec.regime in ("verify", "trust", "spot_audit", "abstain")

    # 7. weitzman
    sched = cambist.weitzman.PandoraScheduler([
        cambist.weitzman.CandidateBox.beta("b1", 0.5, 5.0, 3.0),
        cambist.weitzman.CandidateBox.discrete("b2", 6.0, [20.0, 75.0, 99.0], [0.1, 0.35, 0.55]),
    ], 40.0)
    step = sched.next_action()
    assert step.action == "probe"
    sched.record_outcome(step.probe_ids[0], 98.0)
    assert sched.next_action().action == "stop"

    # 8. kantor
    comp = cambist.kantor.ContextCompiler()
    pkt = comp.compile([cambist.kantor.ContextAtom("a", 100, 8.0)], 500)
    assert pkt.selected_ids == ["a"]

    # 9. brierbook
    mkt = cambist.brierbook.Market(["j1", "j2"])
    q = mkt.quote("m0", {"j1": 0.8, "j2": 0.2})
    assert 0.0 < q.p_market < 1.0
    assert mkt.settle("m0", 1) >= 0.0

    # 10. kamenica
    ch = cambist.kamenica.InattentionCompiler([0.5, 0.5], [[10.0, -5.0], [1.0, 8.0]]).compile()
    assert len(ch.active_actions) >= 1
    pers, hon = cambist.kamenica.solve_binary_persuasion(0.3, 0.5)
    assert pers > hon

    # 11. deror
    house = cambist.deror.Clearinghouse()
    house.register_agent("u1")
    house.register_agent("u2")
    mr = house.match_resources([cambist.deror.ResourceRequest("u1", ["r0"], 20.0)], {"r0": 1})
    assert mr.assignments["u1"] == "r0"

    # 12. scalepan
    assert 0.0 <= cambist.scalepan.u01(2026_1129) < 1.0
    phi = cambist.scalepan.exact_shapley([0.0, 3.0, 3.0, 10.0], 2)
    assert abs(phi[0] - 5.0) < 1e-12

    # 13. ClearingFloor composed pipeline
    floor = cambist.ClearingFloor(cambist.ClearingFloorConfig())
    out = floor.step(
        "t0",
        40.0,
        [cambist.ContextAtom("sys", 200, 5.0)],
        [cambist.AttributeBid("a1", 0.94, 1.5, 12.0)],
        0.90,
        {"llm_a": 0.90, "llm_b": 0.88, "det_check": 0.92},
    )
    assert out.admitted and out.winner_id == "a1" and not out.wald_alarm
