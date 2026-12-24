import { useState, type ReactNode } from "react";
import type { NetWorth } from "../contract";
import { eur, hidden, shortDate } from "../format";

type Point = NetWorth["history"][number];
const day = (iso: string) => Date.parse(iso) / 864e5;

/** One figure over time. Days without data stay empty: the line breaks there instead of guessing. */
export function History({
  history,
  of,
  today,
  children,
}: {
  history: Point[];
  of: (p: Point) => number;
  today: string;
  children: ReactNode;
}) {
  const [at, setAt] = useState<number | null>(null);
  const n = history.length,
    i = at !== null && at < n ? at : n - 1,
    sel = history[i];
  const first = n ? day(history[0].date) : 0,
    span = n ? day(history[n - 1].date) - first : 0;
  const values = history.map(of);
  const low = Math.min(...values),
    high = Math.max(...values),
    pad = (high - low) * 0.12 || Math.abs(high) * 0.05 || 100;
  const x = (p: Point) => (span ? ((day(p.date) - first) / span) * 100 : 50);
  const y = (v: number) => 100 - ((v - (low - pad)) / (high - low + 2 * pad)) * 100;
  const runs: Point[][] = [];
  for (const p of history) {
    const run = runs.at(-1);
    if (run && day(p.date) - day(run.at(-1)!.date) === 1) run.push(p);
    else runs.push([p]);
  }
  const nearest = (clientX: number, box: DOMRect) => {
    const want = ((clientX - box.left) / box.width) * 100;
    setAt(history.reduce((best, p, j) => (Math.abs(x(p) - want) < Math.abs(x(history[best]) - want) ? j : best), 0));
  };
  return (
    <section className="evolution" aria-labelledby="evolution">
      <div className="evolution-head">
        <h2 id="evolution">Evolución</h2>
        {children}
      </div>
      {!n ? (
        <p className="meta">Aún no hay historial. Se guarda un dato cada día.</p>
      ) : hidden() ? (
        <p className="meta">Gráfico oculto.</p>
      ) : (
        <>
          <p className="reading">
            <b>{eur(of(sel))}</b>
            <span>{sel.date === today ? "Hoy" : shortDate(sel.date, today)}</span>
          </p>
          <div
            className="plot"
            aria-hidden="true"
            onPointerMove={e => nearest(e.clientX, e.currentTarget.getBoundingClientRect())}
            onPointerDown={e => nearest(e.clientX, e.currentTarget.getBoundingClientRect())}
          >
            <svg viewBox="0 0 100 100" preserveAspectRatio="none">
              {low < 0 && <line className="zero" x1="0" x2="100" y1={y(0)} y2={y(0)} />}
              {runs
                .filter(r => r.length > 1)
                .map(r => (
                  <polyline key={r[0].date} points={r.map(p => `${x(p)},${y(of(p))}`).join(" ")} />
                ))}
            </svg>
            {runs
              .filter(r => r.length === 1)
              .map(r => (
                <i key={r[0].date} className="lone" style={{ left: `${x(r[0])}%`, top: `${y(of(r[0]))}%` }} />
              ))}
            <i className="pin" style={{ left: `${x(sel)}%`, top: `${y(of(sel))}%` }} />
          </div>
          {n > 1 ? (
            <>
              <input
                type="range"
                min={0}
                max={n - 1}
                value={i}
                onChange={e => setAt(+e.target.value)}
                aria-label="Ver el total de un día"
                aria-valuetext={`${shortDate(sel.date, today)}: ${eur(of(sel))}`}
              />
              <p className="axis meta">
                <span>{shortDate(history[0].date, today)}</span>
                <span>{shortDate(history[n - 1].date, today)}</span>
              </p>
              {runs.length > 1 && <p className="meta">Hay días sin dato: la línea se corta ahí.</p>}
            </>
          ) : (
            <p className="meta">De momento hay un solo día. La línea empezará a dibujarse con los siguientes.</p>
          )}
        </>
      )}
    </section>
  );
}
