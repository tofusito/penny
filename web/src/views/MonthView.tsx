import { useEffect } from "react";
import { api } from "../api";
import { Coin, Icon } from "../art";
import type { Month } from "../contract";
import { eur, hidden, monthName, monthTitle, shiftMonth, today } from "../format";
import { Amount, Empty, Failure, Loading, Revealed, useLoad, type Ctx } from "../ui";
import { Row, type Opened } from "./payments";
import { PlanForm } from "./plan";

export function MonthPicker({ month, setMonth }: { month: string; setMonth: (m: string) => void }) {
  const last = today().slice(0, 7);
  return (
    <div className="months">
      <button className="icon-btn" aria-label="Mes anterior" onClick={() => setMonth(shiftMonth(month, -1))}><Icon of="left" /></button>
      <span aria-live="polite">{monthTitle(month)}</span>
      <button className="icon-btn" aria-label="Mes siguiente" aria-disabled={month >= last} onClick={() => month < last && setMonth(shiftMonth(month, 1))}><Icon of="right" /></button>
    </div>
  );
}

export function MonthView({ ctx, month, setMonth, setOpen }: { ctx: Ctx; month: string; setMonth: (m: string) => void; setOpen: (o: Opened) => void }) {
  const { data, stale, error, reload } = useLoad(ctx, month, () => api<Month>("GET", `/month/${month}`));
  return (
    <>
      <div className="title"><h1 tabIndex={-1}>Tu mes</h1><MonthPicker month={month} setMonth={setMonth} /></div>
      {error && <Failure text={error} retry={reload} />}
      {!data ? !error && <Loading /> : <div className={"month" + (stale ? " stale" : "")}><Body ctx={ctx} m={data} setOpen={setOpen} /></div>}
    </>
  );
}

export function ToReview({ m }: { m: Month }) {
  if (m.review_count <= 0) return null;
  return (
    <a className="to-review" href="#/revisar">
      <span className="count">{m.review_count}</span>
      <span><b>{m.review_count === 1 ? "Una cosa por revisar" : "Cosas por revisar"}</b>
        <span>{m.uncounted_cents > 0 ? `${eur(m.uncounted_cents)} de ${monthName(m.month)} sin contar` : "Se resuelven con un toque"}</span></span>
      <Icon of="right" />
    </a>
  );
}

/** The wallet with what is left of the personal allowance. */
export function Hero({ m }: { m: Month }) {
  const left = m.left_cents!, over = left < 0;
  return (
    <section className={"hero" + (over ? " over" : "")} aria-labelledby="hero-label">
      <div className="hero-art"><Coin /></div>
      <div className="hero-front">
        <p id="hero-label">{over ? "Te has pasado" : "Te quedan"}</p>
        <Amount cents={Math.abs(left)} />
        <p className="hero-sub">{m.allowance_cents! < 0 ? `El reparto supera tu nómina en ${eur(-m.allowance_cents!)}` : `de tu paga de ${eur(m.allowance_cents!)}`}</p>
      </div>
    </section>
  );
}

function Body({ ctx, m, setOpen }: { ctx: Ctx; m: Month; setOpen: (o: Opened) => void }) {
  useEffect(() => () => { document.documentElement.classList.add("seen"); }, []);
  const review = <ToReview m={m} />;
  const latest = m.payments.slice(0, 6);
  const list = (
    <section aria-labelledby="latest">
      <h2 id="latest">Últimos pagos</h2>
      {latest.length ? <><ul className="rows">{latest.map(p => <Row key={p.id} p={p} date onOpen={p => setOpen({ mode: "view", p })} />)}</ul><a className="link" href="#/historial">Ver todo el historial</a></>
        : <Empty art={<Coin />} title={`Nada apuntado en ${monthName(m.month)}`}><p>Los pagos del iPhone aparecen solos. Los de efectivo, apúntalos tú.</p><button className="btn pri" onClick={() => setOpen({ mode: "new" })}>Añadir un pago</button></Empty>}
    </section>
  );
  if (m.plan.salary_cents === null || m.left_cents === null || m.allowance_cents === null) {
    return (
      <>
        <section className="setup">
          <h2>Empecemos por tu nómina</h2>
          <p>Con la nómina y el reparto, aquí verás cuánto te queda de tu paga. Sin ellos no hay cifra que enseñar.</p>
          <Revealed show={ctx.reveal}><PlanForm key={m.month} ctx={ctx} month={m.month} plan={m.plan} /></Revealed>
        </section>
        <div className="side">{review}{list}</div>
      </>
    );
  }
  return (
    <>
      <div className="summary">
        <Hero m={m} />
        <Split m={m} />
      </div>
      <div className="side">{review}{list}</div>
    </>
  );
}

/** Where the salary goes. Widths are only drawing; every figure shown comes from the server. */
function Split({ m }: { m: Month }) {
  const allowance = m.allowance_cents!, salary = m.plan.salary_cents!;
  const parts = m.plan.allocations.map((a, i) => ({ key: "a" + i, name: a.name, cents: a.cents, cls: a.kind }));
  const spent = Math.max(0, Math.min(m.spent_cents, allowance));
  const bar = [...parts, { key: "spent", name: "Gastado", cents: spent, cls: "spent" }, { key: "free", name: "Libre", cents: Math.max(0, allowance - spent), cls: "free" }].filter(x => x.cents > 0);
  return (
    <section className="split" aria-labelledby="split">
      <div className="split-head"><h2 id="split">Nómina</h2><b>{eur(salary)}</b></div>
      {!hidden() && <div className="bar" aria-hidden="true">{bar.map(x => <span key={x.key} className={"seg-" + x.cls} style={{ flexGrow: x.cents }} />)}</div>}
      <dl className="legend">
        {parts.map(x => <div key={x.key}><dt><i className={"seg-" + x.cls} />{x.name}</dt><dd>{eur(x.cents)}</dd></div>)}
        <div><dt><i className="seg-free" />Paga personal</dt><dd>{eur(allowance)}</dd></div>
        <div className="strong"><dt><i className="seg-spent" />Gastado</dt><dd>{eur(m.spent_cents)}</dd></div>
      </dl>
      <a className="link" href="#/ajustes">Cambiar el reparto</a>
    </section>
  );
}
