/* How the house has been going: the last twelve months up to the chosen one, compared against all history. */
import { useEffect, useRef, useState, type CSSProperties } from "react";
import type { House, HouseKey } from "../../contract";
import { cap, eur, hidden, monthName, monthTitle, shiftMonth } from "../../format";
import { calm } from "../../layers";
import { ITEM, KEYS, Tile, tint } from "./art";
import { list, money, note, prev, signed, tone, type Bills } from "./rules";

const lower = (key: HouseKey) => (key === "property_tax" ? ITEM[key].name : ITEM[key].name.toLowerCase());

export function Trends({ data, bills, month }: { data: House; bills: Bills; month: string }) {
  const [picked, setPicked] = useState({ from: month, month });
  const [cat, setCat] = useState<HouseKey | null>(null);
  const head = useRef<HTMLDivElement>(null);
  const pick = picked.from === month ? picked.month : month;
  const setPick = (m: string) => setPicked({ from: month, month: m });
  // Bars rise from the floor the first time.
  const [up, setUp] = useState(false);
  useEffect(() => {
    const f = requestAnimationFrame(() => requestAnimationFrame(() => setUp(true)));
    return () => cancelAnimationFrame(f);
  }, []);

  if (!data.bills.some(b => b.month <= month))
    return (
      <div className="h-block">
        <h2>Aún no hay tendencias</h2>
        <p className="h-mut">Apunta un recibo y aquí verás cómo va cambiando la casa.</p>
      </div>
    );

  const months = Array.from({ length: 12 }, (_, i) => shiftMonth(month, i - 11));
  const at = (k: HouseKey, m: string) => bills.get(k)?.get(m) ?? 0;
  const shownKeys = cat ? [cat] : KEYS;
  const sums = months.map(m => shownKeys.reduce((a, k) => a + at(k, m), 0));
  const max = Math.max(1, ...sums) * 1.06;
  const paid = sums.slice(0, 11).filter(Boolean);
  const average = paid.length ? Math.round(paid.reduce((a, b) => a + b, 0) / paid.length / 100) * 100 : null;
  const each = !!cat && data.items.find(i => i.key === cat)!.every > 1;

  const noted = KEYS.filter(k => bills.get(k)?.has(pick));
  const compared = noted.flatMap(k => {
    const was = prev(bills, k, pick);
    return was ? [{ key: k, d: at(k, pick) - was.cents }] : [];
  });
  const sum = compared.reduce((a, x) => a + x.d, 0);
  const moves = compared.filter(x => x.d).sort((a, b) => Math.abs(b.d) - Math.abs(a.d));
  const equal = compared.filter(x => !x.d).map(x => ITEM[x.key].name);
  const unmatched = noted.filter(k => !prev(bills, k, pick)).map(k => ITEM[k].name);
  // Only what has come before and comes monthly: nothing anyone never notes.
  const missing =
    pick === data.today.slice(0, 7)
      ? KEYS.filter(
          k => data.items.find(i => i.key === k)!.every === 1 && !bills.get(k)?.has(pick) && prev(bills, k, pick),
        )
      : [];
  const first = !data.bills.some(b => b.month < pick);
  const lead = cap(monthName(pick)) + (missing.length && noted.length ? ", de momento" : "");
  const top = moves[0];

  return (
    <>
      <div className="h-block">
        <p className="h-lead">
          {first && noted.length ? (
            `${cap(monthName(pick))} es el primer mes apuntado`
          ) : !noted.length ? (
            `${lead}: sin recibos apuntados`
          ) : !compared.length ? (
            `${lead}: aún no hay con qué comparar`
          ) : (
            <>
              {lead}:{" "}
              {sum ? (
                <>
                  <span className={tone(sum)}>
                    {money(Math.abs(sum))} {sum > 0 ? "más" : "menos"}
                  </span>{" "}
                  que la vez anterior
                </>
              ) : (
                "igual que la vez anterior"
              )}
            </>
          )}
        </p>
        <p className="h-mut">
          {[
            top && `Lo que más cambia es ${lower(top.key)}, ${signed(top.d)}.`,
            !first &&
              unmatched.length > 0 &&
              `Sin contar ${list(unmatched)}, que no ${unmatched.length > 1 ? "tienen" : "tiene"} recibo anterior.`,
            missing.length > 0 && `Por apuntar: ${list(missing.map(k => ITEM[k].name))}.`,
          ]
            .filter(Boolean)
            .join(" ")}
        </p>
      </div>

      <div className="h-block">
        <div className="h-chart-head" ref={head}>
          <div>
            <p className="h-mut">
              {cat ? ITEM[cat].name : "Toda la casa"} en {monthName(pick)}
            </p>
            <p className="h-sum">{money(sums[months.indexOf(pick)] ?? 0)}</p>
          </div>
          {average !== null && (
            <p className="h-mut">
              {each ? "Media por recibo" : "Media al mes"}: {money(average)}
            </p>
          )}
        </div>
        <div className="h-cols" role="group" aria-label="Los últimos 12 meses">
          {months.map((m, i) => {
            let base = 0;
            return (
              <button
                key={m}
                type="button"
                className="h-col"
                aria-pressed={m === pick}
                aria-label={`${monthTitle(m)}, ${sums[i] ? eur(sums[i]) : "sin recibos"}`}
                onClick={() => setPick(m)}
              >
                <span className="h-stack">
                  {KEYS.map((k, z) => {
                    // Each layer is a full block pushed down to its top; the ones in front cover the rest.
                    base += shownKeys.includes(k) ? at(k, m) : 0;
                    return (
                      <i
                        key={k}
                        style={
                          {
                            ...tint(k),
                            "--n": i,
                            zIndex: 20 - z,
                            transform: `translateY(${up ? 100 - (base / max) * 100 : 100}%)`,
                          } as CSSProperties
                        }
                      />
                    );
                  })}
                </span>
                <em aria-hidden="true">{monthName(m)[0].toUpperCase()}</em>
              </button>
            );
          })}
          {average !== null && (
            <span className="h-average" style={{ transform: `translateY(${-(average / max) * 186}px)` }} />
          )}
        </div>
        <div className="h-filters" role="group" aria-label="Filtrar por recibo">
          <button type="button" aria-pressed={!cat} onClick={() => setCat(null)}>
            Todo
          </button>
          {KEYS.filter(k => bills.has(k)).map(k => (
            <button key={k} type="button" style={tint(k)} aria-pressed={cat === k} onClick={() => setCat(k)}>
              <i />
              {ITEM[k].name}
            </button>
          ))}
        </div>
      </div>

      {!first && (
        <section className="h-block" aria-labelledby="h-moves">
          <h2 id="h-moves">Qué ha cambiado en {monthName(pick)}</h2>
          {moves.length ? (
            <ul className="h-rows">
              {moves.map(({ key, d }, n) => (
                <li key={key}>
                  <button
                    type="button"
                    className="h-row h-trend"
                    onClick={() => {
                      setCat(key);
                      head.current?.scrollIntoView({ block: "center", behavior: calm() ? "auto" : "smooth" });
                    }}
                  >
                    <Tile of={key} />
                    <span>
                      <b>{ITEM[key].name}</b>
                      <span>{note(bills, key, pick)}</span>
                    </span>
                    <Spark
                      values={months.filter(m => m <= pick && at(key, m)).map(m => [months.indexOf(m), at(key, m)])}
                      of={key}
                      n={n}
                    />
                    <span className={"h-amount " + tone(d)}>
                      {signed(d)}
                      <small>{money(at(key, pick))}</small>
                    </span>
                  </button>
                </li>
              ))}
            </ul>
          ) : (
            <p className="h-mut">
              {compared.length
                ? `Nada ha cambiado${pick === data.today.slice(0, 7) ? ", de momento" : ""}.`
                : "Nada, de momento. Apunta la luz o el gas y lo verás aquí."}
            </p>
          )}
          {equal.length > 0 && <p className="h-mut">Sin cambios: {list(equal)}.</p>}
        </section>
      )}

      <section className="h-block" aria-labelledby="h-when">
        <h2 id="h-when">Cuándo llega cada recibo</h2>
        <p className="h-mut">Un cuadro de color es un mes con recibo.</p>
        <div className="h-calendar">
          {KEYS.filter(k => bills.has(k)).map(k => {
            const got = months.filter(m => bills.get(k)!.has(m));
            return (
              <div
                key={k}
                role="img"
                style={tint(k)}
                aria-label={`${ITEM[k].name}: ${got.length ? list(got.map(monthName)) : "sin recibos en estos meses"}`}
              >
                <span>{ITEM[k].name}</span>
                {months.map(m => (
                  <i
                    key={m}
                    className={bills.get(k)!.has(m) ? "y" : ""}
                    title={`${monthName(m)}${bills.get(k)!.has(m) && !hidden() ? ": " + money(at(k, m)) : ""}`}
                  />
                ))}
              </div>
            );
          })}
        </div>
      </section>
    </>
  );
}

function Spark({ values, of, n }: { values: number[][]; of: HouseKey; n: number }) {
  if (!values.length) return <span className="h-spark" />;
  const v = values.map(x => x[1]),
    lo = Math.min(...v),
    hi = Math.max(...v),
    a = values[0][0],
    z = values.at(-1)![0] - a || 1;
  const q = values.map(([i, c]) => [((i - a) / z) * 68 + 2, hi === lo ? 15 : 26 - ((c - lo) / (hi - lo)) * 22]),
    end = q.at(-1)!;
  return (
    <svg className="h-spark" style={{ ...tint(of), "--n": n } as CSSProperties} viewBox="0 0 72 30" aria-hidden="true">
      <path d={"M" + q.map(x => x.map(y => y.toFixed(1)).join(" ")).join("L")} />
      <circle cx={end[0]} cy={end[1]} r="4.5" />
    </svg>
  );
}
