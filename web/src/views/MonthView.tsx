import { useState, type ReactNode } from "react";
import { api } from "../api";
import { Art, Coin, Icon } from "../art";
import type { Category, Month, Payment, Settings } from "../contract";
import { byMoney, cap, dayTitle, eur, hidden, merchantName, monthName, NAME, received, shiftMonth, time, today } from "../format";
import { Page, Wallet, type Slip } from "../frame";
import { Empty, Failure, Loading, useLoad, type Ctx } from "../ui";
import { isOver } from "./Bubbles";
import { cardSlip, CardSheet } from "./cards";
import { History } from "./History";
import { Row, worth, type Opened } from "./payments";
import { PocketSheet, Pockets, asPocket } from "./Pockets";

/** "Diciembre", or "Dic 2025" when it is not this year. */
const short = (m: string) => (m.slice(0, 4) === today().slice(0, 4) ? cap(monthName(m)) : `${cap(monthName(m)).slice(0, 3)} ${m.slice(0, 4)}`);
export function MonthPicker({ month, setMonth }: { month: string; setMonth: (m: string) => void }) {
  const last = today().slice(0, 7);
  return (
    <div className="months">
      <button className="icon-btn" aria-label="Mes anterior" onClick={() => setMonth(shiftMonth(month, -1))}><Icon of="left" /></button>
      <span aria-live="polite">{short(month)}</span>
      <button className="icon-btn" aria-label="Mes siguiente" aria-disabled={month >= last} onClick={() => month < last && setMonth(shiftMonth(month, 1))}><Icon of="right" /></button>
    </div>
  );
}

/** Three ways to look at the month, over the same wallet. */
export const SPENDING = [["mes", "Mes"], ["bolsillos", "Categorías"], ["historial", "Pagos"]] as const;
export type SpendingView = (typeof SPENDING)[number][0];
const TITLE: Record<SpendingView, string> = { mes: "Tu mes", bolsillos: "Categorías", historial: "Pagos" };

type Props = { ctx: Ctx; view: SpendingView; sub: string | null; back: () => void; month: string; setMonth: (m: string) => void; setOpen: (o: Opened) => void };
export function Spending({ ctx, view, sub, back, month, setMonth, setOpen }: Props) {
  const { data: m, stale, error, reload } = useLoad(ctx, month, () => api<Month>("GET", `/month/${month}`));
  const settings = useLoad(ctx, "settings", () => api<Settings>("GET", "/settings"));
  const [shown, setShown] = useState<string | null>(null);
  const cards = settings.data?.cards ?? [], card = cards.find(c => c.last4 === shown), pocket = view === "historial" ? null : asPocket(sub);
  const see = (p: Payment) => setOpen({ mode: "view", p });
  const wallet = purse(m, month), slips: Slip[] = m ? [ticket(m, see), ...cards.map(c => cardSlip(m, c, () => setShown(c.last4)))] : [];
  return (
    <Page ctx={ctx} mini={m ? wallet.cents : null} hero={<Wallet {...wallet} slips={slips} />}
      left={view === "historial" ? <h1 tabIndex={-1}>Pagos</h1> : <><h1 className="sr" tabIndex={-1}>{TITLE[view]}</h1><MonthPicker month={month} setMonth={setMonth} /></>}>
      <nav className="seg" aria-label="Vistas del mes">{SPENDING.map(([v, label]) => <a key={v} href={"#/" + v} aria-current={view === v ? "page" : undefined}>{label}</a>)}</nav>
      {view === "historial" ? <History key={sub ?? ""} ctx={ctx} search={sub ?? ""} setOpen={setOpen} /> : <>
        {error && <Failure text={error} retry={reload} />}
        {m && settings.error && <Failure text={settings.error} retry={settings.reload} />}
        {!m ? !error && <Loading /> : <div className={"month" + (stale ? " stale" : "")}>
          {view === "mes" ? <Overview m={m} setOpen={setOpen} see={see} /> : <Pockets m={m} />}
        </div>}
      </>}
      {m && pocket && <PocketSheet key={pocket} id={pocket} m={m} onClose={back} setOpen={setOpen} />}
      {m && card && <CardSheet m={m} card={card} onClose={() => setShown(null)} setOpen={setOpen} />}
    </Page>
  );
}

/** What is left of the salary if there is one; what has been spent otherwise, and always while figures are hidden. */
function purse(m: Month | undefined, month: string): Parameters<typeof Wallet>[0] {
  const now = month === today().slice(0, 7);
  if (!m) return { label: now ? "Llevas gastado" : `Gastaste en ${monthName(month)}`, cents: null };
  const here = m.month === m.today.slice(0, 7);
  if (hidden() || m.left_cents === null) {
    const back = m.spent_cents < 0 && !hidden();
    return { label: back ? "Te han devuelto" : here ? "Llevas gastado" : `Gastaste en ${monthName(m.month)}`, cents: Math.abs(m.spent_cents), sub: compared(m) };
  }
  const has = Math.max(0, m.allowance_cents ?? 0) + m.income_cents, left = m.left_cents;
  return {
    label: left < 0 ? "Te has pasado" : here ? "Te quedan" : "Te quedaron", cents: Math.abs(left), over: left < 0,
    progress: has > 0 ? m.spent_cents / has : 1,
    sub: m.allowance_cents! < 0 ? `El reparto supera tu nómina en ${eur(-m.allowance_cents!)}` : m.spent_cents < 0 ? `Te han devuelto ${eur(-m.spent_cents)}` : `${eur(m.spent_cents)} gastados`,
  };
}
function compared(m: Month) {
  if (m.previous_cents === null || hidden()) return null;
  const more = m.spent_cents - m.previous_cents, before = monthName(shiftMonth(m.month, -1));
  return `${more === 0 ? "Lo mismo que" : `${eur(Math.abs(more))} ${more > 0 ? "más" : "menos"} que`} en ${before}${m.month === m.today.slice(0, 7) ? " a estas alturas" : ""}`;
}

/** Without an hour, a payment written down later the same day is the later one. */
const later = (a: Payment, b: Payment) => a.occurred_at.slice(0, 10) === b.occurred_at.slice(0, 10) && !(time(a.occurred_at) && time(b.occurred_at)) && b.id > a.id ? b : a;

/** The latest payment peeks out of the wallet. */
function ticket(m: Month, see: (p: Payment) => void): Slip {
  const p = m.payments.length ? m.payments.reduce(later) : null;
  if (!p) return { key: "ticket", look: "paper", face: <span className="slip-top"><span>Sin pagos en {monthName(m.month)}</span></span> };
  return {
    key: "ticket", look: "paper", open: () => see(p),
    face: <><span className="slip-top"><span>{merchantName(p)}</span><span className="slip-money">{worth(p)}</span></span>
      <span className="slip-sub"><span><span className="sr">, </span>{received(p) ? "Último cobro" : "Último pago"}</span><span><span className="sr">, </span>{dayTitle(p.occurred_at)}</span></span></>,
  };
}

/** One line of "where it goes": the bar is only drawing, against the biggest one. */
export function Share({ of, cents, top, over, children, onClick, href }: { of: Category | null; cents: number; top: number; over?: boolean; children: ReactNode; href: string; onClick?: () => void }) {
  const key = of ?? "none";
  return (
    <li><a className={`row share c-${key}`} href={href} onClick={onClick}>
      <span className="chip"><Art of={key} /></span>
      <span className="share-main">
        <span className="share-top"><b>{NAME[key]}</b><b className="share-money">{eur(cents)}</b></span>
        {!hidden() && <span className="share-bar" aria-hidden="true"><span className={over ? "over" : ""} style={{ transform: `scaleX(${top > 0 ? Math.max(0, Math.min(1, cents / top)) : 0})` }} /></span>}
        <span className={"meta" + (over ? " over" : "")}>{children}</span>
      </span>
    </a></li>
  );
}

export const countOf = (n: number) => (n === 0 ? "Sin pagos" : n === 1 ? "Un pago" : `${n} pagos`);

function Overview({ m, setOpen, see }: { m: Month; setOpen: (o: Opened) => void; see: (p: Payment) => void }) {
  const used = byMoney(m.pockets.filter(p => p.count > 0)), latest = m.payments.slice(0, 6), than = m.left_cents === null ? null : compared(m);
  return (
    <>
      {m.review_count > 0 && <ul className="rows"><li><a className="row to-review" href="#/revisar">
        <span className="count">{m.review_count}</span>
        <span className="row-main"><b>{m.review_count === 1 ? "Una cosa por revisar" : "Cosas por revisar"}</b>
          <span className="meta">{m.uncounted_cents > 0 ? `${eur(m.uncounted_cents)} de ${monthName(m.month)} sin contar` : "Se resuelven con un toque"}</span></span>
        <Icon of="right" />
      </a></li></ul>}
      {(than || m.income_cents > 0) && <div>{than && <p className="facts-line">{than}</p>}{m.income_cents > 0 && <p className="facts-line in">Han entrado {eur(m.income_cents)}</p>}</div>}
      {used.length > 0 && <section className="block" aria-labelledby="where">
        <h2 id="where">En qué se te va</h2>
        <ul className="rows">{used.map(p => {
          const over = isOver({ spent: p.spent_cents, cap: p.cap_cents });
          return <Share key={p.category ?? "none"} of={p.category} cents={p.spent_cents} top={p.cap_cents ?? used[0].spent_cents} over={over} href={`#/mes/${p.category ?? "sin"}`}>
            {p.cap_cents === null || hidden() ? countOf(p.count) : over ? `Pasa ${eur(p.spent_cents - p.cap_cents)} del tope` : `Quedan ${eur(p.cap_cents - p.spent_cents)}`}
          </Share>;
        })}</ul>
      </section>}
      <section className="block" aria-labelledby="latest">
        <h2 id="latest">Últimos pagos</h2>
        {latest.length ? <><ul className="rows">{latest.map(p => <Row key={p.id} p={p} date onOpen={see} />)}</ul><div><a className="link" href="#/historial">Ver todos los pagos</a></div></>
          : <Empty art={<Coin />} title={`Nada apuntado en ${monthName(m.month)}`}><p>Los pagos del iPhone aparecen solos. Los de efectivo, apúntalos tú.</p><button className="btn pri" onClick={() => setOpen({ mode: "new" })}>Añadir un pago</button></Empty>}
      </section>
      {m.plan.salary_cents !== null && m.allowance_cents !== null ? <Split m={m} />
        : <p className="meta">Si quieres ver también cuánto te queda, <a href="#/ajustes">pon tu nómina en Ajustes</a>.</p>}
    </>
  );
}

/** Where the salary goes. Widths are only drawing; every figure shown comes from the server. */
function Split({ m }: { m: Month }) {
  const allowance = m.allowance_cents!, salary = m.plan.salary_cents!;
  const parts = m.plan.allocations.map((a, i) => ({ key: "a" + i, name: a.name, cents: a.cents, cls: a.kind }));
  const has = Math.max(0, allowance) + m.income_cents, spent = Math.max(0, Math.min(m.spent_cents, has));
  const bar = [...parts, { key: "spent", name: "Gastado", cents: spent, cls: "spent" }, { key: "free", name: "Libre", cents: has - spent, cls: "free" }].filter(x => x.cents > 0);
  return (
    <section className="split" aria-labelledby="split">
      <div className="split-head"><h2 id="split">Nómina</h2><b>{eur(salary)}</b></div>
      {!hidden() && <div className="split-bar" aria-hidden="true">{bar.map(x => <span key={x.key} className={"seg-" + x.cls} style={{ flexGrow: x.cents }} />)}</div>}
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
