import { useState, type CSSProperties } from "react";
import { api } from "../api";
import { Art, Icon } from "../art";
import type { Category, Merchant, Year } from "../contract";
import { byMoney, CATEGORIES, cap, eur, hidden, merchantName, monthName, NAME, today } from "../format";
import { Page, Wallet } from "../frame";
import { Sheet, useRoomy } from "../layers";
import { Empty, Failure, Loading, useLoad, type Ctx } from "../ui";
import { countOf as payments, DiningSubtotal, Share, SpendingTabs } from "./MonthView";

/** An average is only worth saying when something is spent in a normal month. */
const usual = (average: number | null) =>
  average !== null && average > 0 && !hidden() ? `, unos ${eur(average)} al mes` : "";

/** What goes in a year, and on what. Each category opens as a layer over it. */
export function YearView({
  ctx,
  year,
  setYear,
  setMonth,
  open,
  back,
}: {
  ctx: Ctx;
  year: number;
  setYear: (y: number) => void;
  setMonth: (m: string) => void;
  open: string | null;
  back: () => void;
}) {
  const { data, stale, error, reload } = useLoad(ctx, "year" + year, () => api<Year>("GET", `/year/${year}`));
  const last = +today().slice(0, 4),
    first = !data || year <= data.first_year;
  const key = open === "sin" ? ("none" as const) : (CATEGORIES.find(c => c === open) ?? null);
  const see = (month: string) => {
    setMonth(month);
    location.hash = "#/mes";
  };
  const roomy = useRoomy();
  const label =
    data && data.spent_cents < 0 && !hidden()
      ? "Te han devuelto"
      : (data?.year ?? year) === last
        ? "Llevas gastado este año"
        : `Gastaste en ${data?.year ?? year}`;
  return (
    <Page
      ctx={ctx}
      side={
        roomy &&
        data && (
          <div className={"month" + (stale ? " stale" : "")}>
            {data.merchants.length ? (
              <Shops key={year} shops={data.merchants} />
            ) : (
              <section className="block">
                <h2>Por comercio</h2>
                <p className="meta">Aquí verás en qué comercios gastas más.</p>
              </section>
            )}
          </div>
        )
      }
      mini={data ? Math.abs(data.spent_cents) : null}
      taller
      left={
        <>
          <h1 className="sr" tabIndex={-1}>
            Tu año
          </h1>
          <div className="months years">
            <button
              className="icon-btn"
              aria-label="Año anterior"
              aria-disabled={first}
              onClick={() => !first && setYear(year - 1)}
            >
              <Icon of="left" />
            </button>
            <span aria-live="polite">{year}</span>
            <button
              className="icon-btn"
              aria-label="Año siguiente"
              aria-disabled={year >= last}
              onClick={() => year < last && setYear(year + 1)}
            >
              <Icon of="right" />
            </button>
          </div>
        </>
      }
      hero={
        <Wallet
          label={label}
          cents={data ? Math.abs(data.spent_cents) : null}
          strips={<Strips data={data} see={see} />}
          sub={
            data && data.count > 0 ? (
              <>
                {payments(data.count)}
                {usual(data.average_cents)}
              </>
            ) : null
          }
        />
      }
    >
      <SpendingTabs view="ano" />
      {error && <Failure text={error} retry={reload} />}
      {!data ? (
        !error && <Loading />
      ) : !data.count ? (
        <Empty art={<Art of="none" />} title={`Nada apuntado en ${data.year}`}>
          <p>Cuando haya pagos, aquí verás cuánto se te va al año en cada cosa.</p>
        </Empty>
      ) : (
        <div className={"month" + (stale ? " stale" : "")} aria-busy={stale}>
          <section className="block" aria-labelledby="on-what">
            <h2 id="on-what">En qué se te va</h2>
            <ul className="rows">
              {byMoney(data.categories).map(c => (
                <Share
                  key={c.category ?? "none"}
                  of={c.category}
                  cents={c.spent_cents}
                  top={data.categories[0].spent_cents}
                  href={`#/ano/${c.category ?? "sin"}`}
                >
                  {payments(c.count)}
                  {usual(c.average_cents)}
                </Share>
              ))}
            </ul>
            <DiningSubtotal categories={data.categories} />
          </section>
          <Figures data={data} by={m => m.spent_cents} see={see} />
          {!roomy && <Shops key={year} shops={data.merchants} />}
        </div>
      )}
      {data && key && (
        <Part
          key={key}
          data={data}
          of={key}
          onClose={back}
          see={month => {
            setMonth(month);
            location.hash = `#/bolsillos/${open}`;
          }}
        />
      )}
    </Page>
  );
}

const slotsOf = (year: number) => Array.from({ length: 12 }, (_, i) => `${year}-${String(i + 1).padStart(2, "0")}`);
type By = (m: Year["months"][number]) => number;

/** Twelve paper strips stick out of the wallet, taller the more was spent. All the same while figures are hidden. */
function Strips({ data, see }: { data?: Year; see: (month: string) => void }) {
  if (!data) return null;
  const top = Math.max(1, ...data.months.map(m => m.spent_cents)),
    now = today().slice(0, 7);
  return slotsOf(data.year).map((slot, i) => {
    const m = data.months[i],
      letter = <span aria-hidden="true">{monthName(slot)[0].toUpperCase()}</span>;
    const style = {
      "--h": `${!m ? 66 : hidden() ? 100 : Math.round(70 + (80 * Math.max(0, m.spent_cents)) / top)}px`,
      "--d": `${Math.round(Math.sqrt(i / 11) * 130)}ms`,
    } as CSSProperties;
    return m ? (
      <button
        key={i}
        className={"strip" + (slot === now ? " now" : "")}
        style={style}
        onClick={() => see(slot)}
        aria-label={`${cap(monthName(slot))}: ${eur(m.spent_cents)}. Ver el mes`}
      >
        {letter}
      </button>
    ) : (
      <span key={i} className="strip" style={style}>
        {letter}
      </span>
    );
  });
}

/** One category through the year. */
function Part({
  data,
  of,
  onClose,
  see,
}: {
  data: Year;
  of: Category | "none";
  onClose: () => void;
  see: (month: string) => void;
}) {
  const part = data.categories.find(c => (c.category ?? "none") === of),
    spent = part?.spent_cents ?? 0,
    by: By = m => m.by_category[of] ?? 0;
  return (
    <Sheet
      lift
      tall
      title={`${NAME[of]}, ${hidden() ? "cifra oculta" : eur(spent)}`}
      onClose={onClose}
      head={
        <span className="head-line">
          <span className="head-row">
            <span className={`chip c-${of}`}>
              <Art of={of} />
            </span>
            <span className="row-main">
              <b>{NAME[of]}</b>
              <span className="meta">En {data.year}</span>
            </span>
            <span className="big-money">{eur(spent)}</span>
          </span>
        </span>
      }
    >
      {!part ? (
        <Empty art={<Art of={of} />} title={`Nada apuntado en ${data.year}`} />
      ) : (
        <>
          <p className="meta">
            {payments(part.count)}
            {usual(part.average_cents)}
          </p>
          <div className={`c-${of}`}>
            <Columns data={data} by={by} see={see} />
          </div>
          <Figures data={data} by={by} see={see} />
          <Shops shops={part.merchants} />
        </>
      )}
    </Sheet>
  );
}

/** Twelve months; the ones still to come keep their place. */
function Columns({ data, by, see }: { data: Year; by: By; see: (month: string) => void }) {
  if (hidden()) return <p className="meta">Gráfico oculto.</p>;
  const top = Math.max(1, ...data.months.map(by));
  const label = (m: string) => (
    <span className="column-name" aria-hidden="true">
      {monthName(m)[0].toUpperCase()}
      <span>{monthName(m).slice(1, 3)}</span>
    </span>
  );
  return (
    <div className="columns" role="group" aria-label="Ir a un mes">
      {slotsOf(data.year).map((slot, i) => {
        const m = data.months[i];
        if (!m)
          return (
            <span key={slot} className="slot">
              <span className="column" />
              {label(slot)}
            </span>
          );
        return (
          <button
            key={slot}
            className="slot"
            onClick={() => see(slot)}
            aria-label={`${cap(monthName(slot))}: ${eur(by(m))}. Ver el mes`}
          >
            <span className="column">
              <span className="fill" style={{ height: `${(Math.max(0, by(m)) / top) * 100}%` }} />
            </span>
            {label(slot)}
          </button>
        );
      })}
    </div>
  );
}

const Figures = ({ data, by, see }: { data: Year; by: By; see: (month: string) => void }) => (
  <details>
    <summary>Cifras de cada mes</summary>
    <table>
      <thead className="sr">
        <tr>
          <th>Mes</th>
          <th>Gastado</th>
        </tr>
      </thead>
      <tbody>
        {data.months.map(m => (
          <tr key={m.month}>
            <th scope="row">
              <button className="link" onClick={() => see(m.month)}>
                {cap(monthName(m.month))}
              </button>
            </th>
            <td>{eur(by(m))}</td>
          </tr>
        ))}
      </tbody>
    </table>
  </details>
);

function Shops({ shops }: { shops: Merchant[] }) {
  const [all, setAll] = useState(false);
  if (!shops.length) return null;
  const list = hidden() ? [...shops].sort((a, b) => merchantName(a).localeCompare(merchantName(b), "es")) : shops;
  return (
    <section className="block" aria-labelledby="shops">
      <h2 id="shops">Por comercio</h2>
      <ul className="rows">
        {(all ? list : list.slice(0, 8)).map(s => {
          const inside = (
            <>
              <span className="row-main">
                <b>{merchantName(s)}</b>
                <span className="meta">{payments(s.count)}</span>
              </span>
              <span className="row-money">
                <b>{eur(s.spent_cents)}</b>
              </span>
            </>
          );
          return (
            <li key={s.merchant}>
              {s.merchant ? (
                <a className="row shop" href={`#/historial/${encodeURIComponent(s.merchant)}`}>
                  {inside}
                </a>
              ) : (
                <span className="row shop">{inside}</span>
              )}
            </li>
          );
        })}
      </ul>
      {shops.length > 8 && !all && (
        <button className="btn more" onClick={() => setAll(true)}>
          Ver los {shops.length} comercios
        </button>
      )}
    </section>
  );
}
