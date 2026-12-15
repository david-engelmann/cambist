import { useEffect, useMemo, useState } from "react";
import init, {
  cambist_version,
  simulate_clearing_floor,
  simulate_kantor,
  simulate_pigou,
  simulate_vcg,
  simulate_wald,
  simulate_weitzman,
} from "./wasm/cambist_wasm";

type TabId = "vcg" | "pigou" | "wald" | "weitzman" | "kantor" | "floor";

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

const TABS: { id: TabId; label: string }[] = [
  { id: "vcg", label: "VCG Regret" },
  { id: "pigou", label: "Pigou Surge (1k)" },
  { id: "wald", label: "Wald Stopping" },
  { id: "weitzman", label: "Weitzman Frontier" },
  { id: "kantor", label: "Kantor Overlap" },
  { id: "floor", label: "ClearingFloor" },
];

function TraceChart({ data }: { data: SimResponse }) {
  const pts = data.series;
  if (!pts.length) return null;
  const w = 700;
  const h = 250;
  const padL = 52;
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

  return (
    <div>
      <div className="mono" style={{ display: "flex", gap: 18, fontSize: 12, marginBottom: 8, flexWrap: "wrap" }}>
        <span style={{ color: "#10b981" }}>--- {data.mech_label}</span>
        <span style={{ color: "#f59e0b" }}>- - {data.base_label}</span>
      </div>
      <svg viewBox={`0 0 ${w} ${h}`} style={{ width: "100%", height: "auto", background: "#0d1117", borderRadius: 8, border: "1px solid #30363d" }}>
        <line x1={padL} y1={padT} x2={padL} y2={h - padB} stroke="#30363d" />
        <line x1={padL} y1={h - padB} x2={w - padR} y2={h - padB} stroke="#30363d" />
        <text x={8} y={padT + 8} fill="#8b949e" fontSize={11} fontFamily="monospace">{yMax.toFixed(1)}</text>
        <text x={8} y={h - padB} fill="#8b949e" fontSize={11} fontFamily="monospace">{yMin.toFixed(1)}</text>
        <text x={padL} y={h - 10} fill="#8b949e" fontSize={11} fontFamily="monospace">t={xMin}</text>
        <text x={w - 72} y={h - 10} fill="#8b949e" fontSize={11} fontFamily="monospace">t={xMax}</text>
        <polyline fill="none" stroke="#10b981" strokeWidth={2.5} points={mechLine} />
        <polyline fill="none" stroke="#f59e0b" strokeWidth={2.2} strokeDasharray="6,4" points={baseLine} />
      </svg>
    </div>
  );
}

export function App() {
  const isEmbed = useMemo(() => new URLSearchParams(window.location.search).get("embed") === "1", []);
  const [ready, setReady] = useState(false);
  const [version, setVersion] = useState("1.0.0");
  const [tab, setTab] = useState<TabId>("vcg");
  const [seed, setSeed] = useState(42);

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

  useEffect(() => {
    init().then(() => {
      setVersion(cambist_version());
      setReady(true);
    });
  }, []);

  const sim: SimResponse | null = useMemo(() => {
    if (!ready) return null;
    try {
      let raw = "";
      if (tab === "vcg") raw = simulate_vcg(seed, 300, shirkRate, misreport);
      else if (tab === "pigou") raw = simulate_pigou(seed, 1000, loadFactor, targetUtil);
      else if (tab === "wald") raw = simulate_wald(seed, trueFail, nullFail, Math.min(0.85, nullFail + 0.15), 0.05, 160);
      else if (tab === "weitzman") raw = simulate_weitzman(seed, 200, costSkew, varSpread);
      else if (tab === "kantor") raw = simulate_kantor(seed, overlapRatio, budgetTokens);
      else raw = simulate_clearing_floor(seed, loadFactor, shirkRate, floorFail);
      return JSON.parse(raw) as SimResponse;
    } catch {
      return null;
    }
  }, [ready, tab, seed, shirkRate, misreport, loadFactor, targetUtil, trueFail, nullFail, costSkew, varSpread, overlapRatio, budgetTokens, floorFail]);

  return (
    <div className={isEmbed ? "shell embed" : "shell"}>
      {!isEmbed && (
        <header className="header">
          <div>
            <h1 className="title mono">cambist v{version}</h1>
            <p className="sub">Interactive Mechanism Design & Honest Ablation Playground (Live Rust WASM)</p>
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
                  <div className="kpi-val mono" style={{ color: "#10b981" }}>{sim.mech_metric.toFixed(2)}</div>
                </div>
                <div className="kpi">
                  <div className="kpi-label">{sim.base_label}</div>
                  <div className="kpi-val mono" style={{ color: "#f59e0b" }}>{sim.base_metric.toFixed(2)}</div>
                </div>
              </div>
              <TraceChart data={sim} />
            </>
          )}
        </section>
      </div>

      {!isEmbed && (
        <footer className="footer mono">
          <a href="https://github.com/david-engelmann/cambist" target="_blank" rel="noreferrer">GitHub</a>
          <a href="https://github.com/david-engelmann/cambist/blob/main/CONTRACT.md" target="_blank" rel="noreferrer">CONTRACT.md</a>
          <a href="https://github.com/david-engelmann/cambist/blob/main/benchmarks/SCENARIO.md" target="_blank" rel="noreferrer">SCENARIO.md</a>
          <a href="https://crates.io/crates/cambist" target="_blank" rel="noreferrer">crates.io</a>
          <a href="https://pypi.org/project/cambist/" target="_blank" rel="noreferrer">PyPI</a>
        </footer>
      )}
    </div>
  );
}
