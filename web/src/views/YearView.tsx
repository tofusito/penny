import { useState } from "react";
import { api } from "../api";
import { Art, Icon } from "../art";
import type { Merchant, Year } from "../contract";
import { byMoney, CATEGORIES, cap, eur, hidden, merchantName, monthName, NAME, today } from "../format";
import { Amount, Empty, Failure, Loading, useLoad, type Ctx } from "../ui";
import { Share } from "./MonthView";

const payments = (n: number) => (n === 1 ? "Un pago" : `${n} pagos`);
/** An average is only worth saying when something is spent in a normal month. */
const usual = (average: number | null) => (average !== null && average > 0 && !hidden() ? `, unos ${eur(average)} al mes` : "");

/** What goes in a year, and on what. With a category open, the same page for that category alone. */
export function YearView({ ctx, year, setYear, setMonth, open }: { ctx: Ctx; year: number; setYear: (y: number) => void; setMonth: (m: string) => void; open: string | null }) {
  const { data, stale, error, reload } = useLoad(ctx, "year" + year, () => api<Year>("GET", `/year/${year}`));
  const last = +today().slice(0, 4);
  const key = open === "sin" ? "none" as const : CATEGORIES.find(c => c === open) ?? null;
  const part = key && data?.categories.find(c => (c.category ?? "none") === key);
  const shown = !data ? null : key ? { spent_cents: 0, count: 0, average_cents: null, merchants: [], ...part } : data;
  const first = !data || year <= data.first_year;
  const see = (month: string) => { setMonth(month); location.hash = key ? `#/bolsillos/${open}` : "#/mes"; };
  return (
    <>
      <div className="title">
        {key ? <div className="back"><a className="icon-btn" href="#/ano" aria-label="Volver al año"><Icon of="left" /></a><h1 tabIndex={-1}>{NAME[key]}</h1></div> : <h1 tabIndex={-1}>Tu año</h1>}
        <div className="months years">
          <button className="icon-btn" aria-label="Año anterior" aria-disabled={first} onClick={() => !first && setYear(year - 1)}><Icon of="left" /></button>
          <span aria-live="polite">{year}</span>
          <button className="icon-btn" aria-label="Año siguiente" aria-disabled={year >= last} onClick={() => year < last && setYear(year + 1)}><Icon of="right" /></button>
        </div>
      </div>
      {error && <Failure text={error} retry={reload} />}
      {!data || !shown ? !error && <Loading /> : !shown.count ? (
        <Empty art={<Art of={key ?? "none"} />} title={`Nada apuntado en ${data.year}`}><p>Cuando haya pagos, aquí verás cuánto se te va al año en cada cosa.</p></Empty>
      ) : (
        <div className={"year" + (stale ? " stale" : "")} aria-busy={stale}>
          <section className="year-card" aria-labelledby="year-total">
            <p id="year-total">{shown.spent_cents < 0 && !hidden() ? "Te han devuelto" : data.year === last ? "Llevas gastado este año" : `Gastaste en ${data.year}`}</p>
            <Amount cents={Math.abs(shown.spent_cents)} />
            <p className="meta">{payments(shown.count)}{usual(shown.average_cents)}</p>
            <Columns data={data} by={m => (key ? m.by_category[key] ?? 0 : m.spent_cents)} see={see} />
          </section>
          <div className="side">
            {!key && <section aria-labelledby="on-what">
              <h2 id="on-what">En qué se te va</h2>
              <ul className="rows">{byMoney(data.categories).map(c => <Share key={c.category ?? "none"} of={c.category} cents={c.spent_cents} top={data.categories[0].spent_cents} href={`#/ano/${c.category ?? "sin"}`}>
                {payments(c.count)}{usual(c.average_cents)}
              </Share>)}</ul>
            </section>}
            <Shops key={year + (open ?? "")} shops={shown.merchants} />
          </div>
        </div>
      )}
    </>
  );
}

/** Twelve months; the ones still to come keep their place. The table says the same in figures. */
function Columns({ data, by, see }: { data: Year; by: (m: Year["months"][number]) => number; see: (month: string) => void }) {
  const top = Math.max(1, ...data.months.map(by));
  const slots = Array.from({ length: 12 }, (_, i) => `${data.year}-${String(i + 1).padStart(2, "0")}`);
  const label = (m: string) => <span className="column-name" aria-hidden="true">{monthName(m)[0].toUpperCase()}<span>{monthName(m).slice(1, 3)}</span></span>;
  return (
    <>
      {hidden() ? <p className="meta">Gráfico oculto.</p> : <div className="columns" role="group" aria-label="Ir a un mes">{slots.map((slot, i) => {
        const m = data.months[i];
        if (!m) return <span key={slot} className="slot"><span className="column" />{label(slot)}</span>;
        return <button key={slot} className="slot" onClick={() => see(slot)} aria-label={`${cap(monthName(slot))}: ${eur(by(m))}. Ver el mes`}>
          <span className="column"><span className="fill" style={{ height: `${(Math.max(0, by(m)) / top) * 100}%` }} /></span>{label(slot)}
        </button>;
      })}</div>}
      <details><summary>Cifras de cada mes</summary>
        <table>
          <thead className="sr"><tr><th>Mes</th><th>Gastado</th></tr></thead>
          <tbody>{data.months.map(m => <tr key={m.month}><th scope="row"><button className="link" onClick={() => see(m.month)}>{cap(monthName(m.month))}</button></th><td>{eur(by(m))}</td></tr>)}</tbody>
        </table>
      </details>
    </>
  );
}

function Shops({ shops }: { shops: Merchant[] }) {
  const [all, setAll] = useState(false);
  if (!shops.length) return null;
  const list = hidden() ? [...shops].sort((a, b) => merchantName(a).localeCompare(merchantName(b), "es")) : shops;
  return (
    <section aria-labelledby="shops">
      <h2 id="shops">Por comercio</h2>
      <ul className="rows">{(all ? list : list.slice(0, 8)).map(s => {
        const inside = <><span className="row-main"><b>{merchantName(s)}</b><span className="meta">{payments(s.count)}</span></span><span className="row-money"><b>{eur(s.spent_cents)}</b></span></>;
        return <li key={s.merchant}>{s.merchant ? <a className="row shop" href={`#/historial/${encodeURIComponent(s.merchant)}`}>{inside}</a> : <span className="row shop">{inside}</span>}</li>;
      })}</ul>
      {shops.length > 8 && !all && <button className="btn more" onClick={() => setAll(true)}>Ver los {shops.length} comercios</button>}
    </section>
  );
}
