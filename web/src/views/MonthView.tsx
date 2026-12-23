import { useEffect, type ReactNode } from "react";
import { api } from "../api";
import { Art, Coin, Icon } from "../art";
import type { Category, Month } from "../contract";
import { byMoney, eur, hidden, monthName, monthTitle, NAME, shiftMonth, today } from "../format";
import { Amount, Empty, Failure, Loading, useLoad, type Ctx } from "../ui";
import { isOver } from "./Bubbles";
import { Cards } from "./cards";
import { Row, type Opened } from "./payments";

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

/** The wallet with what has been spent; what is left of the salary comes second and only if there is one. */
function Hero({ m }: { m: Month }) {
  const now = m.month === m.today.slice(0, 7), left = hidden() ? null : m.left_cents;
  const before = monthName(shiftMonth(m.month, -1)), more = m.previous_cents === null ? null : m.spent_cents - m.previous_cents;
  return (
    <section className={"hero" + (left !== null && left < 0 ? " over" : "")} aria-labelledby="hero-label">
      <div className="hero-art"><Coin /></div>
      <div className="hero-front">
        <p id="hero-label">{m.spent_cents < 0 && !hidden() ? "Te han devuelto" : now ? "Llevas gastado" : `Gastaste en ${monthName(m.month)}`}</p>
        <Amount cents={Math.abs(m.spent_cents)} />
        {more !== null && !hidden() && <p className="hero-sub">{more === 0 ? "Lo mismo que" : `${eur(Math.abs(more))} ${more > 0 ? "más" : "menos"} que`} en {before}{now ? " a estas alturas" : ""}</p>}
        {m.income_cents > 0 && <p className="hero-sub hero-in">Han entrado {eur(m.income_cents)}</p>}
        {left !== null && <p className="hero-sub hero-left">{m.allowance_cents! < 0 ? `El reparto supera tu nómina en ${eur(-m.allowance_cents!)}` : left < 0 ? `Te has pasado ${eur(-left)} de tu paga` : `Te quedan ${eur(left)} de tu paga`}</p>}
      </div>
    </section>
  );
}

/** One line of "where it goes": the bar is only drawing, against the biggest one. */
export function Share({ of, cents, top, over, children, onClick, href }: { of: Category | null; cents: number; top: number; over?: boolean; children: ReactNode; href: string; onClick?: () => void }) {
  const key = of ?? "none";
  return (
    <li><a className={`row share c-${key}`} href={href} onClick={onClick}>
      <span className="chip"><Art of={key} /></span>
      <span className="share-main">
        <span className="share-top"><b>{NAME[key]}</b><b className="share-money">{eur(cents)}</b></span>
        {!hidden() && <span className="share-bar" aria-hidden="true"><span className={over ? "over" : ""} style={{ transform: `scaleX(${top > 0 ? Math.max(0, cents / top) : 0})` }} /></span>}
        <span className={"meta" + (over ? " over" : "")}>{children}</span>
      </span>
    </a></li>
  );
}

function Where({ m }: { m: Month }) {
  const used = byMoney(m.pockets.filter(p => p.count > 0));
  if (!used.length) return null;
  return (
    <section aria-labelledby="where">
      <h2 id="where">En qué se va</h2>
      <ul className="rows">{used.map(p => {
        const over = isOver({ spent: p.spent_cents, cap: p.cap_cents });
        return <Share key={p.category ?? "none"} of={p.category} cents={p.spent_cents} top={used[0].spent_cents} over={over} href={`#/bolsillos/${p.category ?? "sin"}`}>
          {p.count === 1 ? "Un pago" : `${p.count} pagos`}{p.cap_cents !== null && (over ? `, pasa del tope de ${eur(p.cap_cents)}` : `, tope ${eur(p.cap_cents)}`)}
        </Share>;
      })}</ul>
    </section>
  );
}

function Body({ ctx, m, setOpen }: { ctx: Ctx; m: Month; setOpen: (o: Opened) => void }) {
  useEffect(() => () => { document.documentElement.classList.add("seen"); }, []);
  const latest = m.payments.slice(0, 6);
  return (
    <>
      <div className="summary">
        <Hero m={m} />
        <ToReview m={m} />
        <Where m={m} />
        <Cards ctx={ctx} m={m} setOpen={setOpen} />
      </div>
      <div className="side">
        <section aria-labelledby="latest">
          <h2 id="latest">Últimos pagos</h2>
          {latest.length ? <><ul className="rows">{latest.map(p => <Row key={p.id} p={p} date onOpen={p => setOpen({ mode: "view", p })} />)}</ul><a className="link" href="#/historial">Ver todos los pagos</a></>
            : <Empty art={<Coin />} title={`Nada apuntado en ${monthName(m.month)}`}><p>Los pagos del iPhone aparecen solos. Los de efectivo, apúntalos tú.</p><button className="btn pri" onClick={() => setOpen({ mode: "new" })}>Añadir un pago</button></Empty>}
        </section>
        {m.plan.salary_cents !== null && m.allowance_cents !== null ? <Split m={m} />
          : <p className="meta">Si quieres ver también cuánto te queda, <a href="#/ajustes">pon tu nómina en Ajustes</a>.</p>}
      </div>
    </>
  );
}

/** Where the salary goes. Widths are only drawing; every figure shown comes from the server. */
function Split({ m }: { m: Month }) {
  const allowance = m.allowance_cents!, salary = m.plan.salary_cents!;
  const parts = m.plan.allocations.map((a, i) => ({ key: "a" + i, name: a.name, cents: a.cents, cls: a.kind }));
  const purse = Math.max(0, allowance) + m.income_cents, spent = Math.max(0, Math.min(m.spent_cents, purse));
  const bar = [...parts, { key: "spent", name: "Gastado", cents: spent, cls: "spent" }, { key: "free", name: "Libre", cents: purse - spent, cls: "free" }].filter(x => x.cents > 0);
  return (
    <section className="split" aria-labelledby="split">
      <div className="split-head"><h2 id="split">Nómina</h2><b>{eur(salary)}</b></div>
      {!hidden() && <div className="bar" aria-hidden="true">{bar.map(x => <span key={x.key} className={"seg-" + x.cls} style={{ flexGrow: x.cents }} />)}</div>}
      <dl className="legend">
        {parts.map(x => <div key={x.key}><dt><i className={"seg-" + x.cls} />{x.name}</dt><dd>{eur(x.cents)}</dd></div>)}
        <div><dt><i className="seg-free" />Paga personal</dt><dd>{eur(allowance)}</dd></div>
        {m.income_cents > 0 && <div><dt><i className="seg-free" />Ha entrado</dt><dd>+{eur(m.income_cents)}</dd></div>}
        <div className="strong"><dt><i className="seg-spent" />Gastado</dt><dd>{eur(m.spent_cents)}</dd></div>
      </dl>
      <a className="link" href="#/ajustes">Cambiar el reparto</a>
    </section>
  );
}
