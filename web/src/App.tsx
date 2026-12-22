import { useEffect, useMemo, useRef, useState } from "react";
import sweepData from "./data/sweep_100k.json";
import init, {
  cambist_version,
  simulate_brierbook,
  simulate_chow,
  simulate_clearing_floor,
  simulate_deror,
  simulate_harsanyi,
  simulate_kamenica,
  simulate_kantor,
  simulate_pigou,
  simulate_vcg,
  simulate_wald,
  simulate_walras,
  simulate_weitzman,
} from "./wasm/cambist_wasm";

type TabId =
  | "vcg"
  | "pigou"
  | "wald"
  | "weitzman"
  | "kantor"
  | "chow"
  | "brierbook"
  | "walras"
  | "harsanyi"
  | "kamenica"
  | "deror"
  | "floor"
  | "scorecard";

interface SeriesPoint {
  x: number;
  mech: number;
  base: number;
  aux: number;
}

interface SimResponse {
  verdict: string;
  headline: string;
  mech_label: string;
  base_label: string;
  mech_metric: number;
  base_metric: number;
  series: SeriesPoint[];
  notes: string;
}

interface SweepStats {
  mean_delta: number;
  median_delta: number;
  iqr_delta: number;
  min_delta: number;
  max_delta: number;
  win_rate: number;
  verdict: string;
}

interface ScorecardRow {
  mechanism: string;
  regime: string;
  baseline: string;
  mechVal: string;
  baseVal: string;
  stats: SweepStats;
  note: string;
}

const TABS: { id: TabId; label: string }[] = [
  { id: "vcg", label: "VCG Auction" },
  { id: "pigou", label: "Pigou Congestion" },
  { id: "wald", label: "Wald E-Process" },
  { id: "weitzman", label: "Weitzman Search" },
  { id: "kantor", label: "Kantor Context" },
  { id: "chow", label: "Chow Ladder" },
  { id: "brierbook", label: "Brierbook LMSR" },
  { id: "walras", label: "Walras Fisher" },
  { id: "harsanyi", label: "Harsanyi Shapley" },
  { id: "kamenica", label: "Kamenica Channel" },
  { id: "deror", label: "Deror Clearing" },
  { id: "floor", label: "ClearingFloor" },
  { id: "scorecard", label: "100k Scorecard" },
];

function buildScorecardRows(): ScorecardRow[] {
  const rows: ScorecardRow[] = [];
  for (const r of sweepData.vcg_shirking_phase) {
    rows.push({
      mechanism: "vickrey",
      regime: `shirk=${(r.shirking_rate * 100).toFixed(0)}%`,
      baseline: "naive first-score",
      mechVal: r.vcg_escrow_surplus.toFixed(2),
      baseVal: r.naive_first_score_surplus.toFixed(2),
      stats: r.stats_vs_first_score,
      note: "max regret=0.0",
    });
  }
  for (const r of sweepData.pigou_surge_phase) {
    rows.push({
      mechanism: "pigou",
      regime: `load=${r.load_factor.toFixed(1)}x`,
      baseline: "value-sorted greedy",
      mechVal: r.pigou_welfare.toFixed(2),
      baseVal: r.value_greedy_welfare.toFixed(2),
      stats: r.stats_vs_value_greedy,
      note: `overload=${r.pigou_overload_rate.toFixed(1)} vs ${r.naive_overload_rate.toFixed(1)} retry`,
    });
  }
  for (const r of sweepData.wald_stopping_phase) {
    rows.push({
      mechanism: "wald",
      regime: `p_true=${r.true_fail_rate.toFixed(2)}`,
      baseline: "10-look Bonferroni (samples)",
      mechVal: r.eprocess_ons_samples.toFixed(1),
      baseVal: r.bonferroni_10look_samples.toFixed(1),
      stats: r.stats_vs_bonferroni_samples,
      note: `alarm=${r.eprocess_alarm_rate.toFixed(4)} vs SPRT ${r.sprt_reject_only_samples.toFixed(1)}`,
    });
  }
  for (const r of sweepData.kantor_overlap_phase) {
    rows.push({
      mechanism: "kantor",
      regime: `overlap=${(r.overlap_ratio * 100).toFixed(0)}%`,
      baseline: "value/tok greedy",
      mechVal: r.kantor_net_gain.toFixed(2),
      baseVal: r.greedy_net_gain.toFixed(2),
      stats: r.stats_vs_greedy,
      note: "submodular overlap",
    });
  }
  for (const r of sweepData.weitzman_frontier_phase) {
    rows.push({
      mechanism: "weitzman",
      regime: r.regime,
      baseline: "cheapest-first",
      mechVal: r.pandora_utility.toFixed(2),
      baseVal: r.cheapest_first_utility.toFixed(2),
      stats: r.stats_vs_cheapest,
      note: `hi-mean=${r.highest_mean_utility.toFixed(2)}`,
    });
  }
  for (const r of sweepData.deror_steady_locks_phase) {
    rows.push({
      mechanism: "deror (steady)",
      regime: `locks=${(r.advance_lock_ratio * 100).toFixed(0)}%`,
      baseline: "priority queue",
      mechVal: r.deror_welfare.toFixed(2),
      baseVal: r.priority_queue_welfare.toFixed(2),
      stats: r.stats_vs_priority_queue,
      note: `fill=${(r.deror_fill_rate * 100).toFixed(1)}%`,
    });
  }
  for (const r of sweepData.chow_ladder_phase) {
    rows.push({
      mechanism: "chow",
      regime: `fraud=${(r.fraud_rate * 100).toFixed(0)}%`,
      baseline: "unconditional LLM panel",
      mechVal: r.ladder_utility.toFixed(2),
      baseVal: r.judge_panel_utility.toFixed(2),
      stats: r.stats_vs_judge_panel,
      note: `human-all=${r.verify_all_utility.toFixed(2)}`,
    });
  }
  for (const r of sweepData.brierbook_judges_phase) {
    rows.push({
      mechanism: "brierbook",
      regime: `clones=${r.clone_count}`,
      baseline: "follow-the-leader (Brier)",
      mechVal: r.market_brier.toFixed(4),
      baseVal: r.ftl_brier.toFixed(4),
      stats: r.stats_vs_ftl,
      note: `unweighted=${r.unweighted_brier.toFixed(4)}`,
    });
  }
  for (const r of sweepData.walras_budget_phase) {
    rows.push({
      mechanism: "walras",
      regime: `rho=${r.rho.toFixed(1)}`,
      baseline: "proportional split NSW",
      mechVal: r.fisher_nash_welfare.toFixed(2),
      baseVal: r.proportional_nash_welfare.toFixed(2),
      stats: r.stats_vs_proportional,
      note: `res=${r.max_residual.toExponential(1)}`,
    });
  }
  for (const r of sweepData.harsanyi_dag_phase) {
    rows.push({
      mechanism: "harsanyi",
      regime: `deadweight=${r.deadweight_nodes}`,
      baseline: "prune-once reuse (net)",
      mechVal: r.shapley_net_of_profiling.toFixed(2),
      baseVal: r.prune_once_welfare.toFixed(2),
      stats: r.stats_vs_prune_once_net,
      note: `exec=${r.shapley_exec_welfare.toFixed(2)} vs unp=${r.unpruned_welfare.toFixed(2)}`,
    });
  }
  for (const r of sweepData.kamenica_channel_phase) {
    rows.push({
      mechanism: "kamenica",
      regime: `kappa=${r.kappa.toFixed(1)}`,
      baseline: "aligned 4-bucket",
      mechVal: r.channel_net_welfare.toFixed(3),
      baseVal: r.fixed_4bucket_welfare.toFixed(3),
      stats: r.stats_vs_fixed_4bucket,
      note: `raw=${r.raw_welfare.toFixed(3)}`,
    });
  }
  return rows;
}

function TraceChart({ data }: { data: SimResponse }) {
  const pts = data.series;
  const [hoverIdx, setHoverIdx] = useState<number | null>(null);
  if (!pts.length) return null;

  const w = 700;
  const h = 250;
  const padL = 56;
  const padR = 18;
  const padT = 18;
  const padB = 34;

  const ys = pts.flatMap((p) => [p.mech, p.base]);
  const yMin = Math.min(...ys);
  const yMax = Math.max(...ys, yMin + 1e-6);
  const xMin = pts[0].x;
  const xMax = Math.max(pts[pts.length - 1].x, xMin + 1);

  const mapX = (x: number) =>
    padL + ((x - xMin) / (xMax - xMin)) * (w - padL - padR);
  const mapY = (y: number) =>
    h - padB - ((y - yMin) / (yMax - yMin)) * (h - padT - padB);

  const mechLine = pts.map((p) => `${mapX(p.x).toFixed(1)},${mapY(p.mech).toFixed(1)}`).join(" ");
  const baseLine = pts.map((p) => `${mapX(p.x).toFixed(1)},${mapY(p.base).toFixed(1)}`).join(" ");

  const activePt = hoverIdx !== null ? pts[Math.min(hoverIdx, pts.length - 1)] : pts[pts.length - 1];
  const crossX = mapX(activePt.x);

  const handleMouseMove = (e: React.MouseEvent<SVGSVGElement>) => {
    const rect = e.currentTarget.getBoundingClientRect();
    const relX = ((e.clientX - rect.left) / Math.max(1, rect.width)) * w;
    let best = 0;
    let bestDist = Infinity;
    for (let i = 0; i < pts.length; i += 1) {
      const d = Math.abs(mapX(pts[i].x) - relX);
      if (d < bestDist) {
        bestDist = d;
        best = i;
      }
    }
    setHoverIdx(best);
  };

  return (
    <div>
      <div className="mono" style={{ display: "flex", gap: 18, fontSize: 12, marginBottom: 8, flexWrap: "wrap" }}>
        <span style={{ color: "#10b981" }}>--- {data.mech_label}</span>
        <span style={{ color: "#f59e0b" }}>- - {data.base_label}</span>
      </div>
      <svg
        viewBox={`0 0 ${w} ${h}`}
        onMouseMove={handleMouseMove}
        onMouseLeave={() => setHoverIdx(null)}
        style={{ width: "100%", height: "auto", background: "#0d1117", borderRadius: 8, border: "1px solid #30363d", cursor: "crosshair" }}
      >
        <line x1={padL} y1={padT} x2={padL} y2={h - padB} stroke="#30363d" />
        <line x1={padL} y1={h - padB} x2={w - padR} y2={h - padB} stroke="#30363d" />
        <text x={8} y={padT + 8} fill="#8b949e" fontSize={11} fontFamily="monospace">{yMax.toFixed(2)}</text>
        <text x={8} y={h - padB} fill="#8b949e" fontSize={11} fontFamily="monospace">{yMin.toFixed(2)}</text>
        <text x={padL} y={h - 10} fill="#8b949e" fontSize={11} fontFamily="monospace">t={xMin}</text>
        <text x={w - 72} y={h - 10} fill="#8b949e" fontSize={11} fontFamily="monospace">t={xMax}</text>
        <polyline fill="none" stroke="#10b981" strokeWidth={2.5} points={mechLine} />
        <polyline fill="none" stroke="#f59e0b" strokeWidth={2.2} strokeDasharray="6,4" points={baseLine} />
        <line x1={crossX} y1={padT} x2={crossX} y2={h - padB} stroke="#58a6ff" strokeWidth={1} strokeDasharray="3,3" />
        <circle cx={crossX} cy={mapY(activePt.mech)} r={4} fill="#10b981" />
        <circle cx={crossX} cy={mapY(activePt.base)} r={4} fill="#f59e0b" />
      </svg>
      <div className="readout mono">
        <span>{hoverIdx === null ? "Latest" : "Cursor"} t={activePt.x.toFixed(0)}</span>
        <span style={{ color: "#10b981" }}>mech={activePt.mech.toFixed(3)}</span>
        <span style={{ color: "#f59e0b" }}>base={activePt.base.toFixed(3)}</span>
        <span>delta={(activePt.mech - activePt.base).toFixed(3)}</span>
        <span>aux={activePt.aux.toFixed(3)}</span>
      </div>
    </div>
  );
}

export function App() {
  const isEmbed = useMemo(() => new URLSearchParams(window.location.search).get("embed") === "1", []);
  const rootRef = useRef<HTMLDivElement | null>(null);
  const [ready, setReady] = useState(false);
  const [version, setVersion] = useState("1.0.1");
  const [tab, setTab] = useState<TabId>("vcg");
  const [seed, setSeed] = useState(42);
  const [verdictFilter, setVerdictFilter] = useState<"all" | "win" | "tie" | "loss">("all");

  // Per-tab interactive sliders
  const [shirkRate, setShirkRate] = useState(0.5);
  const [misreport, setMisreport] = useState(1.25);
  const [loadFactor, setLoadFactor] = useState(1.5);
  const [targetUtil, setTargetUtil] = useState(0.75);
  const [trueFail, setTrueFail] = useState(0.22);
  const [nullFail, setNullFail] = useState(0.15);
  const [costSkew, setCostSkew] = useState(4.0);
  const [varSpread, setVarSpread] = useState(24.0);
  const [overlapRatio, setOverlapRatio] = useState(0.45);
  const [budgetTokens, setBudgetTokens] = useState(900);
  const [floorFail, setFloorFail] = useState(0.25);
  const [fraudRate, setFraudRate] = useState(0.12);
  const [detCost, setDetCost] = useState(0.8);
  const [llmCost, setLlmCost] = useState(4.0);
  const [cloneCount, setCloneCount] = useState(2);
  const [walrasRho, setWalrasRho] = useState(0.5);
  const [deadweight, setDeadweight] = useState(2);
  const [kamenicaKappa, setKamenicaKappa] = useState(0.5);
  const [derorLocks, setDerorLocks] = useState(0.1);
  const [jubileePeriod, setJubileePeriod] = useState(25);

  useEffect(() => {
    init().then(() => {
      setVersion(cambist_version());
      setReady(true);
    });
  }, []);

  useEffect(() => {
    if (!isEmbed || !rootRef.current) return;
    const postSize = () => {
      if (!rootRef.current) return;
      const height = Math.ceil(rootRef.current.getBoundingClientRect().height);
      window.parent.postMessage({ type: "cambist:resize", height }, "*");
    };
    postSize();
    const obs = new ResizeObserver(postSize);
    obs.observe(rootRef.current);
    return () => obs.disconnect();
  }, [isEmbed, tab, ready]);

  const sim: SimResponse | null = useMemo(() => {
    if (!ready || tab === "scorecard") return null;
    try {
      let raw = "";
      if (tab === "vcg") raw = simulate_vcg(seed, 300, shirkRate, misreport);
      else if (tab === "pigou") raw = simulate_pigou(seed, 1000, loadFactor, targetUtil);
      else if (tab === "wald") raw = simulate_wald(seed, trueFail, nullFail, Math.min(0.85, nullFail + 0.15), 0.05, 160);
      else if (tab === "weitzman") raw = simulate_weitzman(seed, 200, costSkew, varSpread);
      else if (tab === "kantor") raw = simulate_kantor(seed, overlapRatio, budgetTokens);
      else if (tab === "chow") raw = simulate_chow(seed, fraudRate, detCost, llmCost, 400);
      else if (tab === "brierbook") raw = simulate_brierbook(seed, cloneCount, 200);
      else if (tab === "walras") raw = simulate_walras(seed, walrasRho, 80);
      else if (tab === "harsanyi") raw = simulate_harsanyi(seed, deadweight, 150);
      else if (tab === "kamenica") raw = simulate_kamenica(seed, kamenicaKappa, 60);
      else if (tab === "deror") raw = simulate_deror(seed, derorLocks, jubileePeriod, 200);
      else raw = simulate_clearing_floor(seed, loadFactor, shirkRate, floorFail);
      return JSON.parse(raw) as SimResponse;
    } catch {
      return null;
    }
  }, [
    ready, tab, seed, shirkRate, misreport, loadFactor, targetUtil, trueFail, nullFail,
    costSkew, varSpread, overlapRatio, budgetTokens, floorFail, fraudRate, detCost,
    llmCost, cloneCount, walrasRho, deadweight, kamenicaKappa, derorLocks, jubileePeriod,
  ]);

  const allRows = useMemo(() => buildScorecardRows(), []);
  const filteredRows = useMemo(
    () => (verdictFilter === "all" ? allRows : allRows.filter((r) => r.stats.verdict === verdictFilter)),
    [allRows, verdictFilter],
  );

  const downloadSweep = () => {
    const blob = new Blob([JSON.stringify(sweepData, null, 2)], { type: "application/json" });
    const url = URL.createObjectURL(blob);
    const a = document.createElement("a");
    a.href = url;
    a.download = "cambist_sweep_100k.json";
    a.click();
    URL.revokeObjectURL(url);
  };

  return (
    <div ref={rootRef} className={isEmbed ? "shell embed" : "shell"}>
      {!isEmbed && (
        <header className="header">
          <div>
            <h1 className="title mono">cambist v{version}</h1>
            <p className="sub">Interactive Mechanism Design & Honest Ablation Playground (11 Crates + ClearingFloor in Live WASM)</p>
          </div>
          <div className="mono" style={{ fontSize: 12, color: "#8b949e" }}>
            SplitMix64 Seed:
            <input
              type="number"
              min={1}
              max={99999}
              value={seed}
              onChange={(e) => setSeed(Math.max(1, Number(e.target.value) || 1))}
              style={{ marginLeft: 8, width: 76, background: "#161b22", color: "#e6edf3", border: "1px solid #30363d", borderRadius: 6, padding: "4px 8px" }}
            />
          </div>
        </header>
      )}

      <nav className="tabs" aria-label="Mechanism Simulations">
        {TABS.map((t) => (
          <button
            key={t.id}
            type="button"
            className={tab === t.id ? "tab active" : "tab"}
            onClick={() => setTab(t.id)}
          >
            {t.label}
          </button>
        ))}
      </nav>

      {tab === "scorecard" ? (
        <section className="card">
          <div className="filter-row">
            <div style={{ display: "flex", gap: 8, flexWrap: "wrap", alignItems: "center" }}>
              <span className="mono" style={{ fontSize: 12, color: "#8b949e" }}>
                100k CRN SWEEP ({sweepData.episodes_per_cell.toLocaleString()} episodes x {sweepData.seeds} seeds, {allRows.length} cells)
              </span>
              {(["all", "win", "tie", "loss"] as const).map((f) => (
                <button
                  key={f}
                  type="button"
                  className={verdictFilter === f ? "pill-btn active mono" : "pill-btn mono"}
                  onClick={() => setVerdictFilter(f)}
                >
                  {f.toUpperCase()}
                </button>
              ))}
            </div>
            <button type="button" className="pill-btn mono" onClick={downloadSweep}>
              Download sweep_100k.json
            </button>
          </div>
          <div className="score-table-wrap">
            <table className="score-table mono">
              <thead>
                <tr>
                  <th>Mechanism</th>
                  <th>Regime</th>
                  <th>Strongest Baseline</th>
                  <th>Mech</th>
                  <th>Base</th>
                  <th>Mean Delta</th>
                  <th>[Min, Max]</th>
                  <th>Win Rate</th>
                  <th>Verdict</th>
                  <th>Notes</th>
                </tr>
              </thead>
              <tbody>
                {filteredRows.map((row, idx) => (
                  <tr key={`${row.mechanism}-${row.regime}-${idx}`}>
                    <td style={{ fontWeight: 700 }}>{row.mechanism}</td>
                    <td>{row.regime}</td>
                    <td style={{ color: "#8b949e" }}>{row.baseline}</td>
                    <td style={{ color: "#10b981" }}>{row.mechVal}</td>
                    <td style={{ color: "#f59e0b" }}>{row.baseVal}</td>
                    <td>{row.stats.mean_delta >= 0 ? `+${row.stats.mean_delta.toFixed(4)}` : row.stats.mean_delta.toFixed(4)}</td>
                    <td style={{ color: "#8b949e" }}>[{row.stats.min_delta.toFixed(2)}, {row.stats.max_delta.toFixed(2)}]</td>
                    <td>{(row.stats.win_rate * 100).toFixed(0)}%</td>
                    <td><span className={`badge ${row.stats.verdict.toUpperCase()}`}>{row.stats.verdict.toUpperCase()}</span></td>
                    <td style={{ color: "#8b949e" }}>{row.note}</td>
                  </tr>
                ))}
              </tbody>
            </table>
          </div>
        </section>
      ) : (
        <div className="grid">
          <section className="card">
            <div className="mono" style={{ fontSize: 12, color: "#8b949e", marginBottom: 12 }}>
              PARAMETERS (REAL RUST CORE)
            </div>

            {tab === "vcg" && (
              <>
                <div className="ctrl">
                  <label><span>Shirking Rate</span><span className="mono">{(shirkRate * 100).toFixed(0)}%</span></label>
                  <input type="range" min={0} max={1} step={0.05} value={shirkRate} onChange={(e) => setShirkRate(Number(e.target.value))} />
                </div>
                <div className="ctrl">
                  <label><span>Ask Misreport Factor</span><span className="mono">{misreport.toFixed(2)}x</span></label>
                  <input type="range" min={0.5} max={1.8} step={0.05} value={misreport} onChange={(e) => setMisreport(Number(e.target.value))} />
                </div>
              </>
            )}

            {tab === "pigou" && (
              <>
                <div className="ctrl">
                  <label><span>M/M/1 Load Factor</span><span className="mono">{loadFactor.toFixed(2)}x</span></label>
                  <input type="range" min={0.5} max={2.2} step={0.05} value={loadFactor} onChange={(e) => setLoadFactor(Number(e.target.value))} />
                </div>
                <div className="ctrl">
                  <label><span>Target Utilization</span><span className="mono">{(targetUtil * 100).toFixed(0)}%</span></label>
                  <input type="range" min={0.45} max={0.95} step={0.05} value={targetUtil} onChange={(e) => setTargetUtil(Number(e.target.value))} />
                </div>
              </>
            )}

            {tab === "wald" && (
              <>
                <div className="ctrl">
                  <label><span>True Failure Rate</span><span className="mono">{(trueFail * 100).toFixed(0)}%</span></label>
                  <input type="range" min={0.05} max={0.55} step={0.01} value={trueFail} onChange={(e) => setTrueFail(Number(e.target.value))} />
                </div>
                <div className="ctrl">
                  <label><span>Null Threshold (p0)</span><span className="mono">{(nullFail * 100).toFixed(0)}%</span></label>
                  <input type="range" min={0.05} max={0.30} step={0.01} value={nullFail} onChange={(e) => setNullFail(Number(e.target.value))} />
                </div>
              </>
            )}

            {tab === "weitzman" && (
              <>
                <div className="ctrl">
                  <label><span>Probe Cost Skew</span><span className="mono">{costSkew.toFixed(1)}</span></label>
                  <input type="range" min={0} max={8} step={0.5} value={costSkew} onChange={(e) => setCostSkew(Number(e.target.value))} />
                </div>
                <div className="ctrl">
                  <label><span>Reward Tail Spread</span><span className="mono">{varSpread.toFixed(0)}</span></label>
                  <input type="range" min={4} max={34} step={2} value={varSpread} onChange={(e) => setVarSpread(Number(e.target.value))} />
                </div>
              </>
            )}

            {tab === "kantor" && (
              <>
                <div className="ctrl">
                  <label><span>Chunk Redundancy Overlap</span><span className="mono">{(overlapRatio * 100).toFixed(0)}%</span></label>
                  <input type="range" min={0} max={0.75} step={0.05} value={overlapRatio} onChange={(e) => setOverlapRatio(Number(e.target.value))} />
                </div>
                <div className="ctrl">
                  <label><span>Context Token Budget</span><span className="mono">{budgetTokens}</span></label>
                  <input type="range" min={400} max={1400} step={50} value={budgetTokens} onChange={(e) => setBudgetTokens(Number(e.target.value))} />
                </div>
              </>
            )}

            {tab === "chow" && (
              <>
                <div className="ctrl">
                  <label><span>Base Fraud Rate</span><span className="mono">{(fraudRate * 100).toFixed(0)}%</span></label>
                  <input type="range" min={0.02} max={0.40} step={0.02} value={fraudRate} onChange={(e) => setFraudRate(Number(e.target.value))} />
                </div>
                <div className="ctrl">
                  <label><span>Deterministic Tier Cost</span><span className="mono">{detCost.toFixed(2)}</span></label>
                  <input type="range" min={0.2} max={3.0} step={0.2} value={detCost} onChange={(e) => setDetCost(Number(e.target.value))} />
                </div>
                <div className="ctrl">
                  <label><span>LLM Judge Cost</span><span className="mono">{llmCost.toFixed(2)}</span></label>
                  <input type="range" min={1.0} max={10.0} step={0.5} value={llmCost} onChange={(e) => setLlmCost(Number(e.target.value))} />
                </div>
              </>
            )}

            {tab === "brierbook" && (
              <div className="ctrl">
                <label><span>Correlated Clone Count</span><span className="mono">{cloneCount}</span></label>
                <input type="range" min={0} max={8} step={1} value={cloneCount} onChange={(e) => setCloneCount(Number(e.target.value))} />
              </div>
            )}

            {tab === "walras" && (
              <div className="ctrl">
                <label><span>CES Substitution (rho)</span><span className="mono">{walrasRho.toFixed(1)}</span></label>
                <input type="range" min={-2.5} max={0.6} step={0.5} value={walrasRho} onChange={(e) => setWalrasRho(Number(e.target.value))} />
              </div>
            )}

            {tab === "harsanyi" && (
              <div className="ctrl">
                <label><span>Deadweight Nodes in DAG</span><span className="mono">{deadweight}</span></label>
                <input type="range" min={0} max={2} step={1} value={deadweight} onChange={(e) => setDeadweight(Number(e.target.value))} />
              </div>
            )}

            {tab === "kamenica" && (
              <div className="ctrl">
                <label><span>Attention Shadow Cost (kappa)</span><span className="mono">{kamenicaKappa.toFixed(1)}</span></label>
                <input type="range" min={0.2} max={5.0} step={0.3} value={kamenicaKappa} onChange={(e) => setKamenicaKappa(Number(e.target.value))} />
              </div>
            )}

            {tab === "deror" && (
              <>
                <div className="ctrl">
                  <label><span>Advance Lock Ratio</span><span className="mono">{(derorLocks * 100).toFixed(0)}%</span></label>
                  <input type="range" min={0} max={0.60} step={0.05} value={derorLocks} onChange={(e) => setDerorLocks(Number(e.target.value))} />
                </div>
                <div className="ctrl">
                  <label><span>Jubilee Reset Period</span><span className="mono">{jubileePeriod} rounds</span></label>
                  <input type="range" min={5} max={100} step={5} value={jubileePeriod} onChange={(e) => setJubileePeriod(Number(e.target.value))} />
                </div>
              </>
            )}

            {tab === "floor" && (
              <>
                <div className="ctrl">
                  <label><span>Task Load Factor</span><span className="mono">{loadFactor.toFixed(2)}x</span></label>
                  <input type="range" min={0.5} max={2.0} step={0.1} value={loadFactor} onChange={(e) => setLoadFactor(Number(e.target.value))} />
                </div>
                <div className="ctrl">
                  <label><span>Base Failure Rate</span><span className="mono">{(floorFail * 100).toFixed(0)}%</span></label>
                  <input type="range" min={0.05} max={0.55} step={0.05} value={floorFail} onChange={(e) => setFloorFail(Number(e.target.value))} />
                </div>
                <div className="ctrl">
                  <label><span>Shirking Stress</span><span className="mono">{(shirkRate * 100).toFixed(0)}%</span></label>
                  <input type="range" min={0} max={0.8} step={0.05} value={shirkRate} onChange={(e) => setShirkRate(Number(e.target.value))} />
                </div>
              </>
            )}

            {sim && <p style={{ fontSize: 12, color: "#8b949e", lineHeight: 1.5, marginTop: 14 }}>{sim.notes}</p>}
          </section>

          <section className="card">
            {!sim ? (
              <p className="mono">Loading cambist-wasm...</p>
            ) : (
              <>
                <div style={{ display: "flex", justifyContent: "space-between", alignItems: "center", gap: 10, flexWrap: "wrap" }}>
                  <span className="mono" style={{ fontSize: 13 }}>{sim.headline}</span>
                  <span className={`badge ${sim.verdict} mono`}>{sim.verdict}</span>
                </div>
                <div className="kpi-row">
                  <div className="kpi">
                    <div className="kpi-label">{sim.mech_label}</div>
                    <div className="kpi-val mono" style={{ color: "#10b981" }}>{sim.mech_metric.toFixed(3)}</div>
                  </div>
                  <div className="kpi">
                    <div className="kpi-label">{sim.base_label}</div>
                    <div className="kpi-val mono" style={{ color: "#f59e0b" }}>{sim.base_metric.toFixed(3)}</div>
                  </div>
                </div>
                <TraceChart data={sim} />
              </>
            )}
          </section>
        </div>
      )}

      {!isEmbed && (
        <footer className="footer mono">
          <a href="https://github.com/david-engelmann/cambist" target="_blank" rel="noreferrer">GitHub</a>
          <a href="https://github.com/david-engelmann/cambist/blob/main/CONTRACT.md" target="_blank" rel="noreferrer">CONTRACT.md</a>
          <a href="https://github.com/david-engelmann/cambist/blob/main/benchmarks/SCENARIO.md" target="_blank" rel="noreferrer">SCENARIO.md</a>
          <a href="https://crates.io/crates/cambist" target="_blank" rel="noreferrer">crates.io</a>
          <a href="https://docs.rs/cambist" target="_blank" rel="noreferrer">docs.rs</a>
          <a href="https://pypi.org/project/cambist/" target="_blank" rel="noreferrer">PyPI</a>
          <a href="https://david-engelmann.github.io/scalepan/" target="_blank" rel="noreferrer">Empirical Report (scalepan)</a>
        </footer>
      )}
    </div>
  );
}
