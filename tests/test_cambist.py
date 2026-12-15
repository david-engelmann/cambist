"""Comprehensive parity test suite for all 12 cambist Python submodules, ClearingFloor, and wald_cli."""

from pathlib import Path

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
import cambist.wald_cli
import cambist.walras
import cambist.weitzman


def test_version() -> None:
    assert cambist.__version__ == "1.0.0"


def test_vickrey_parity() -> None:
    auc = cambist.vickrey.ScoreAuction(min_quality=0.7)
    assert auc.evaluate_valuation(0.9, 1.0) > 0.0
    res = auc.clear([cambist.vickrey.AttributeBid("a", 0.95, 1.5, 14.0), cambist.vickrey.AttributeBid("b", 0.88, 2.0, 12.0)])
    assert res.winner_id == "a"
    vcg = cambist.vickrey.procure_vcg(["t1", "t2"], [cambist.vickrey.PackageBid("a", "p1", ["t1", "t2"], 10.0)], 20.0)
    assert vcg.winning_package_ids == ["p1"]
    esc = cambist.vickrey.design_escrow(12.0, 6.0, 18.0, 0.35, 0.02, 0.05)
    assert esc.audit_fail_slash > 0.0


def test_pigou_parity() -> None:
    ctrl = cambist.pigou.CongestionController([cambist.pigou.ResourceDimension("tpm", 100.0, initial_price=0.1)])
    ctrl.set_tenant_budget("t0", 20.0)
    clr = ctrl.clear_epoch([cambist.pigou.AdmissionRequest("r1", 10.0, {"tpm": 10.0}, 0.0, "t0")])
    assert clr.admitted_ids == ["r1"]
    assert ctrl.prices()["tpm"] >= 0.0
    assert cambist.pigou.max_stable_step_size(1.0) > 0.0


def test_walras_parity() -> None:
    fm = cambist.walras.FisherMarket({"g": 10.0, "t": 10.0})
    eq = fm.clear_ces([cambist.walras.CesAgentDemand("a", 50.0, {"g": 2.0, "t": 1.0}, -1.0), cambist.walras.CesAgentDemand("b", 50.0, {"g": 1.0, "t": 2.0}, -1.0)])
    assert eq.converged and eq.envy_free and eq.walras_law_residual < 1e-8
    ad = cambist.walras.clear_arrow_debreu([
        cambist.walras.ExchangeAgent("a", {"g": 5.0, "t": 1.0}, {"g": 1.0, "t": 4.0}),
        cambist.walras.ExchangeAgent("b", {"g": 1.0, "t": 5.0}, {"g": 4.0, "t": 1.0}),
    ])
    assert ad.converged


def test_harsanyi_parity() -> None:
    eng = cambist.harsanyi.AttributionEngine([cambist.harsanyi.AgentNode("p", 1.0), cambist.harsanyi.AgentNode("r", 2.0, ["p"])])
    rep = eng.attribute_and_prune([
        cambist.harsanyi.CoalitionObservation([], 0.0),
        cambist.harsanyi.CoalitionObservation(["p"], 5.0),
        cambist.harsanyi.CoalitionObservation(["p", "r"], 25.0),
    ])
    assert rep.optimal_coalition == ["p", "r"]
    assert isinstance(rep.interactions, list)


def test_wald_parity_and_cli(tmp_path: Path) -> None:
    lazy = cambist.wald.LazyEProcess(0.15, 0.05)
    lazy.update_batch([1.0, 0.0, 1.0, 1.0, 0.0, 1.0, 1.0, 0.0, 1.0])
    assert lazy.status().rejected
    det = cambist.wald.ResettingEProcess(0.15, 20.0)
    assert det.update(1.0).e_value >= 1.0
    sr = cambist.wald.ShiryaevRobertsDetector(0.15, 50.0)
    assert sr.update(0.0).e_value >= 0.0
    ts = cambist.wald.TwoSampleEProcess(0.0, 0.05)
    assert ts.update(0.0, 1.0).n == 1
    assert cambist.wald.merge_e_values([2.0, 4.0], "average") == 3.0
    f = tmp_path / "hist.jsonl"
    f.write_text('{"pass": false}\n' * 20, encoding="utf-8")
    assert cambist.wald_cli.main(["--null-rate", "0.15", str(f)]) == 2


def test_chow_parity() -> None:
    pol = cambist.chow.LadderPolicy([
        cambist.chow.VerificationTier("det", 0.8, 0.22, 0.02),
        cambist.chow.VerificationTier("llm", 4.0, 0.07, 0.015),
    ], 65.0, 320.0)
    assert pol.decide_cascade(0.75).expected_value > 0.0
    cal = cambist.chow.TierCalibrator(0.95)
    cal.record_outcome("det", True, False)
    _ = cal.apply_to(pol)
    solver = cambist.chow.CapacitySolver(pol, {"llm": 0.4})
    _, sur = solver.solve([0.3, 0.6, 0.85, 0.95])
    assert isinstance(sur, dict)


def test_weitzman_parity() -> None:
    sched = cambist.weitzman.PandoraScheduler([
        cambist.weitzman.CandidateBox.normal("n0", 1.5, 70.0, 12.0),
        cambist.weitzman.CandidateBox.discrete("d0", 6.0, [20.0, 99.0], [0.4, 0.6]),
    ], 40.0)
    assert len(sched.reservations()) == 2
    st = sched.next_action()
    sched.record_outcome(st.probe_ids[0], 99.0)
    assert sched.next_action().action == "stop"


def test_kantor_parity() -> None:
    comp = cambist.kantor.ContextCompiler()
    pkt = comp.compile_with_overlaps(
        [cambist.kantor.ContextAtom("a", 100, 8.0), cambist.kantor.ContextAtom("b", 100, 7.0)],
        [cambist.kantor.OverlapPenalty("a", "b", 6.5)],
        150,
    )
    assert len(pkt.selected_ids) == 1
    assert isinstance(comp.should_write(100, 5.0, 2.0, 0.1).approved, bool)
    plan = comp.compact_memory([cambist.kantor.MemoryEntry("m1", 200, 4.0, 2.0, 0.1)], 500)
    assert plan.retained_ids == ["m1"]


def test_brierbook_parity() -> None:
    cm = cambist.brierbook.CategoricalMarket(["j1", "j2"], 3)
    cq = cm.quote("m0", {"j1": [0.7, 0.2, 0.1], "j2": [0.6, 0.3, 0.1]})
    assert abs(sum(cq.probs) - 1.0) < 1e-6
    cm.settle("m0", 0)
    assert cambist.brierbook.lmsr_cost(10.0, 10.0, 50.0) > 0.0
    assert cambist.brierbook.score_rbts([0, 0, 1], [[0.9, 0.1], [0.9, 0.1], [0.6, 0.4]]) in (0, 1)


def test_kamenica_parity() -> None:
    rep = cambist.kamenica.audit_disclosure(
        [[40, 0], [30, 30]],
        [[1.0, 0.0], [0.0, 1.0]],
        [[1.0, 1.0], [0.0, 0.0]],
    )
    assert rep.mutual_information_nats >= 0.0


def test_deror_parity() -> None:
    ch = cambist.deror.Clearinghouse(100.0, 0.05, 500.0, True)
    ch.register_agent("a1")
    ch.register_agent("a2")
    lid = ch.reserve_lock("a1", "r0", 1, 2)
    ch.cancel_lock(lid)
    wr = ch.match_walrasian([cambist.deror.ValuationRequest("a1", {"r0": 15.0})], {"r0": 1})
    assert wr.assignments["a1"] == "r0"
    br = ch.match_bundles([cambist.deror.BundleRequest("a2", ["r0", "r1"], 10.0)], {"r0": 1, "r1": 1})
    assert br.granted_bundles["a2"] == ["r0", "r1"]
    assert ch.net_deadlocks({"a1": "r0", "a2": "r1"}, {"a1": "r1", "a2": "r0"}) == 2
    assert ch.proclaim_jubilee("reset_to_baseline").total_karma_after == 200.0


def test_scalepan_parity() -> None:
    rng = cambist.scalepan.SplitMix64(123)
    assert 0.0 <= rng.next_f64() < 1.0
    assert cambist.scalepan.mean([1.0, 3.0]) == 2.0
    assert cambist.scalepan.median([1.0, 2.0, 9.0]) == 2.0
    assert cambist.scalepan.iqr([1.0, 2.0, 3.0, 4.0]) >= 0.0
    assert cambist.scalepan.log_loss([0.9, 0.1], [1.0, 0.0], 1e-6) < 0.2
    assert cambist.scalepan.expected_calibration_error([0.9, 0.1], [1.0, 0.0], 5) >= 0.0
    assert cambist.scalepan.paired_summary([2.0, 3.0], [1.0, 1.0]).win_share == 1.0


def test_clearing_floor() -> None:
    fl = cambist.ClearingFloor()
    st = fl.step(
        "t0", 45.0,
        [cambist.ContextAtom("s", 200, 5.0)],
        [cambist.AttributeBid("b", 0.94, 1.4, 12.0)],
        0.9, {"llm_a": 0.9, "llm_b": 0.88, "det_check": 0.92},
    )
    assert st.admitted and st.winner_id == "b"
