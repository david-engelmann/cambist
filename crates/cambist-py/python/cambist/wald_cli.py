"""Python entrypoint (`wald` CLI) delegating to the stable `wald` EProcess API."""

from __future__ import annotations

import argparse
import json
import math
import sys
from typing import TextIO

from .wald import EProcess


def _inv_normal_upper(p: float) -> float:
    p = min(0.5, max(1e-12, p))
    t = math.sqrt(-2.0 * math.log(p))
    c0, c1, c2 = 2.515517, 0.802853, 0.010328
    d1, d2, d3 = 1.432788, 0.189269, 0.001308
    return t - (c0 + c1 * t + c2 * t * t) / (1.0 + d1 * t + d2 * t * t + d3 * t * t * t)


def _value_to_obs(val: object, key: str, higher_is_failure: bool | None, line_no: int) -> float:
    if isinstance(val, bool):
        pass_style = key in ("pass", "passed", "ok", "success")
        fail_is_one = (not pass_style) if higher_is_failure is None else higher_is_failure
        if fail_is_one:
            return 1.0 if val else 0.0
        return 0.0 if val else 1.0
    if isinstance(val, (int, float)):
        x = float(val)
        if not math.isfinite(x) or not (0.0 <= x <= 1.0):
            raise ValueError(f"line {line_no} field '{key}'={x} must lie in [0, 1]")
        return (1.0 - x) if (higher_is_failure is False) else x
    raise ValueError(f"line {line_no} field '{key}' must be bool or float in [0, 1]")


def parse_jsonl(stream: TextIO, field: str | None, higher_is_failure: bool | None) -> list[float]:
    out: list[float] = []
    for idx, raw in enumerate(stream, start=1):
        s = raw.strip()
        if not s:
            continue
        obj = json.loads(s)
        if not isinstance(obj, dict):
            raise ValueError(f"line {idx} must be a JSON object")
        if field is not None:
            if field not in obj:
                raise ValueError(f"line {idx} missing field '{field}'")
            out.append(_value_to_obs(obj[field], field, higher_is_failure, idx))
            continue
        found = False
        for k in ("failed", "fail", "error", "regressed"):
            if k in obj:
                out.append(_value_to_obs(obj[k], k, True, idx))
                found = True
                break
        if found:
            continue
        for k in ("pass", "passed", "ok", "success"):
            if k in obj:
                out.append(
                    _value_to_obs(
                        obj[k], k, False if higher_is_failure is None else higher_is_failure, idx
                    )
                )
                found = True
                break
        if found:
            continue
        for k in ("failure", "x", "value", "score"):
            if k in obj:
                out.append(
                    _value_to_obs(
                        obj[k], k, True if higher_is_failure is None else higher_is_failure, idx
                    )
                )
                found = True
                break
        if not found:
            raise ValueError(
                f"line {idx} missing recognized key (pass/failed/score/value); use --field"
            )
    if not out:
        raise ValueError("input JSONL stream is empty")
    return out


def main(argv: list[str] | None = None) -> int:
    parser = argparse.ArgumentParser(
        prog="wald",
        description="Sequential pass/fail monitor for AI evals (JSONL -> JSON verdict).",
    )
    parser.add_argument("file", nargs="?", default="-", help="JSONL path or '-' for stdin")
    parser.add_argument("--null-rate", "--p0", dest="null_rate", type=float, default=0.15)
    parser.add_argument("--alt-rate", "--p1", dest="alt_rate", type=float, default=0.30)
    parser.add_argument("--alpha", type=float, default=0.05)
    parser.add_argument("--beta", type=float, default=0.05)
    parser.add_argument(
        "--test",
        choices=["eprocess", "eprocess-reject-only", "sprt", "group-seq"],
        default="eprocess",
    )
    parser.add_argument("--field", default=None)
    parser.add_argument("--higher-is-failure", action="store_true", dest="hif")
    parser.add_argument("--higher-is-pass", action="store_true", dest="hip")
    parser.add_argument("--max-n", type=int, default=200)
    ns = parser.parse_args(argv)

    hif: bool | None = True if ns.hif else (False if ns.hip else None)
    try:
        if not (0.0 < ns.null_rate < ns.alt_rate < 1.0):
            raise ValueError("must satisfy 0 < null_rate < alt_rate < 1")
        if ns.file == "-":
            obs = parse_jsonl(sys.stdin, ns.field, hif)
        else:
            with open(ns.file, encoding="utf-8") as fh:
                obs = parse_jsonl(fh, ns.field, hif)

        verdict = "undecided"
        n = 0
        stat = 1.0
        ci = [0.0, 1.0]

        if ns.test in ("eprocess", "eprocess-reject-only"):
            upper = EProcess(ns.null_rate, ns.alpha, "greater", "ons", cs_grid_size=200)
            lower = (
                EProcess(ns.alt_rate, ns.beta, "less", "ons", cs_grid_size=0)
                if ns.test == "eprocess"
                else None
            )
            last_st = None
            for x in obs:
                su = upper.update(x)
                last_st = su
                if su.rejected:
                    verdict = "regressed"
                    break
                if lower is not None and lower.update(x).rejected:
                    verdict = "healthy"
                    break
            if last_st is not None:
                n = last_st.n
                stat = last_st.e_value
                ci = [last_st.ci_low, last_st.ci_high]
        elif ns.test == "sprt":
            ll1 = math.log(ns.alt_rate / ns.null_rate)
            ll0 = math.log((1.0 - ns.alt_rate) / (1.0 - ns.null_rate))
            up_t = math.log(1.0 / ns.alpha)
            lo_t = math.log(ns.beta / (1.0 - ns.alpha))
            llr = 0.0
            for idx, x in enumerate(obs, start=1):
                n = idx
                llr += x * ll1 + (1.0 - x) * ll0
                if llr >= up_t:
                    verdict = "regressed"
                    break
                if llr <= lo_t:
                    verdict = "healthy"
                    break
            stat = math.exp(llr)
        else:
            step = max(1, max(10, ns.max_n) // 10)
            zc = _inv_normal_upper(ns.alpha / 10.0)
            sx = 0.0
            max_z = -math.inf
            for idx, x in enumerate(obs, start=1):
                n = idx
                sx += x
                if idx % step == 0 or idx == len(obs):
                    se = math.sqrt(ns.null_rate * (1.0 - ns.null_rate) / idx)
                    z = ((sx / idx) - ns.null_rate) / se
                    if z > max_z:
                        max_z = z
                    if idx % step == 0 and z >= zc:
                        verdict = "regressed"
                        break
            stat = 0.0 if not math.isfinite(max_z) else max_z

        payload = {
            "verdict": verdict,
            "n": n,
            "test_used": ns.test,
            "null_rate": ns.null_rate,
            "alt_rate": ns.alt_rate,
            "alpha": ns.alpha,
            "statistic": stat,
            "ci": ci,
        }
        print(json.dumps(payload, separators=(",", ":")))
        return {"healthy": 0, "regressed": 2, "undecided": 3}[verdict]
    except Exception as exc:
        print(f"error: {exc}", file=sys.stderr)
        return 1


if __name__ == "__main__":
    raise SystemExit(main())
