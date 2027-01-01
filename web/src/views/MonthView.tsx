import { useState, type ReactNode } from "react";
import { api } from "../api";
import { Art, Coin, Icon } from "../art";
import type { Category, Month, NetWorth, Payment, PersonalMonth, Settings } from "../contract";
import { byMoney, cap, eur, hidden, monthName, NAME, shiftMonth, today } from "../format";
import { Page, Wallet } from "../frame";
import { Sheet, useRoomy } from "../layers";
import { Empty, Failure, Loading, useLoad, type Ctx } from "../ui";
import { isOver } from "./Bubbles";
import { cardSlip, CardSheet } from "./cards";
import { Dues } from "./due";
import { History } from "./History";
import { PaymentPanel, Row, type Opened } from "./payments";
import { PocketSheet, Pockets, asPocket } from "./Pockets";

/** "Diciembre", or "Dic 2025" when it is not this year. */
const short = (m: string) =>
  m.slice(0, 4) === today().slice(0, 4) ? cap(monthName(m)) : `${cap(monthName(m)).slice(0, 3)} ${m.slice(0, 4)}`;
export function MonthPicker({
  month,
  setMonth,
  last = today().slice(0, 7),
}: {
  month: string;
  setMonth: (m: string) => void;
  last?: string;
}) {
  return (
    <div className="months">
      <button className="icon-btn" aria-label="Mes anterior" onClick={() => setMonth(shiftMonth(month, -1))}>
        <Icon of="left" />
      </button>
      <span aria-live="polite">{short(month)}</span>
      <button
        className="icon-btn"
        aria-label="Mes siguiente"
        aria-disabled={month >= last}
        onClick={() => month < last && setMonth(shiftMonth(month, 1))}
      >
        <Icon of="right" />
      </button>
    </div>
  );
}

/** Three ways to look at the month, over the same wallet. */
export const SPENDING = [
  ["mes", "Mes"],
  ["bolsillos", "Categorías"],
  ["historial", "Pagos"],
] as const;
/** The same tabs on the month and on the year. */
export const SpendingTabs = ({ view }: { view: SpendingView | "ano" }) => (
  <nav className="seg" aria-label="Vistas de tus gastos">
    {[...SPENDING, ["ano", "Año"] as const].map(([v, label]) => (
      <a key={v} href={"#/" + v} aria-current={view === v ? "page" : undefined}>
        {label}
      </a>
    ))}
  </nav>
);
export type SpendingView = (typeof SPENDING)[number][0];
const TITLE: Record<SpendingView, string> = { mes: "Tu mes", bolsillos: "Categorías", historial: "Pagos" };
const DETAIL = "month-payment-detail";
const SIDE_PAYMENTS = 15;

type Props = {
  ctx: Ctx;
  view: SpendingView;
  sub: string | null;
  back: () => void;
  month: string;
  setMonth: (m: string) => void;
  setOpen: (o: Opened) => void;
};
export function Spending({ ctx, view, sub, back, month, setMonth, setOpen }: Props) {
  const { data, stale, error, reload } = useLoad(ctx, month, () => api<Month>("GET", `/month/${month}`));
  const m = view === "mes" && stale ? undefined : data;
  const personal = view === "mes" ? m?.personal : null;
  const settings = useLoad(ctx, "settings", () => api<Settings>("GET", "/settings"));
  const [shown, setShown] = useState<string | null>(null);
  const [incomeMonth, setIncomeMonth] = useState<string | null>(null);
  const [selection, setSelection] = useState<{ id: number; month: string; button: HTMLButtonElement } | null>(null);
  const roomy = useRoomy();
  const panel = roomy && view === "mes";
  const selected =
    panel && selection?.month === month ? m?.payments.slice(0, SIDE_PAYMENTS).find(p => p.id === selection.id) : null;
  if (selection && (!panel || selection.month !== month || (m && !selected))) setSelection(null);
  const cards = settings.data?.cards ?? [],
    card = cards.find(c => c.last4 === shown),
    pocket = view === "historial" ? null : asPocket(sub);
  const see = (p: Payment) => setOpen({ mode: "view", p });
  const select = (p: Payment, button: HTMLButtonElement) => setSelection({ id: p.id, month, button });
  const closeDetail = (removed?: boolean) => {
    if (removed) document.querySelector<HTMLElement>("main h1")?.focus({ preventScroll: true });
    else selection?.button.focus({ preventScroll: true });
    setSelection(null);
  };
  const worth = useLoad(ctx, "networth-wallet", () => api<NetWorth>("GET", "/networth?days=1"));
  const main = cards.find(c => !c.archived && c.type === "debit" && c.account_id !== null);
  const accountId = personal ? personal.account_id : main?.account_id;
  const account = worth.data?.accounts.find(a => a.id === accountId && a.money && !a.closed);
  const now = month === today().slice(0, 7) && !hidden();
  const balance =
    now && account
      ? {
          label: personal ? "Te queda en Revolut" : `Saldo en ${main?.name ?? account.name}`,
          cents: account.value_cents,
        }
      : null;
  const waiting = now && ((!settings.data && !settings.error) || (!!main && !worth.data && !worth.error));
  const wallet = personal
      ? personalPurse(personal, balance, month === m?.today.slice(0, 7), () => setIncomeMonth(month))
      : purse(m, month, balance, waiting, view === "mes"),
    slips = m
      ? cards
          .filter(c => !c.archived || m.payments.some(p => p.card_last4 === c.last4))
          .map(c => cardSlip(m, c, () => setShown(c.last4)))
      : [];
  // Under the wallet, what the sheet beside it is not already showing.
  const spent = m ? byMoney(m.pockets.filter(p => p.count > 0)) : [];
  const side = roomy && m && (
    <div className={"month" + (stale ? " stale" : "")}>
      {view === "historial" && spent.length ? (
        <Where used={spent} />
      ) : (
        <Latest
          m={m}
          setOpen={setOpen}
          see={panel ? select : see}
          selected={panel ? (selected?.id ?? null) : undefined}
          aside
          global={view === "mes"}
        />
      )}
    </div>
  );
  return (
    <Page
      ctx={ctx}
      side={side}
      mini={m ? wallet.cents : null}
      hero={<Wallet {...wallet} slips={slips} />}
      left={
        view === "historial" ? (
          <h1 tabIndex={-1}>Pagos</h1>
        ) : (
          <>
            <h1 className="sr" tabIndex={-1}>
              {TITLE[view]}
            </h1>
            <MonthPicker month={month} setMonth={setMonth} />
          </>
        )
      }
    >
      <SpendingTabs view={view} />
      {view === "historial" ? (
        <History key={sub ?? ""} ctx={ctx} search={sub ?? ""} setOpen={setOpen} />
      ) : (
        <>
          {error && <Failure text={error} retry={reload} />}
          {m && settings.error && <Failure text={settings.error} retry={settings.reload} />}
          {!m ? (
            !error && <Loading />
          ) : (
            <div className={"month" + (stale ? " stale" : "")}>
              {selected ? (
                <PaymentPanel
                  key={selected.id}
                  id={DETAIL}
                  ctx={ctx}
                  p={selected}
                  setOpen={setOpen}
                  onClose={closeDetail}
                />
              ) : view === "mes" ? (
                <Overview
                  ctx={ctx}
                  m={m}
                  than={personal ? compared(m, personal) : balance || m.left_cents !== null ? compared(m) : null}
                  setOpen={setOpen}
                  see={see}
                  roomy={roomy}
                />
              ) : (
                <Pockets m={m} />
              )}
            </div>
          )}
        </>
      )}
      {m && pocket && <PocketSheet key={pocket} id={pocket} m={m} onClose={back} setOpen={setOpen} />}
      {m && personal && personal.income_cents > 0 && incomeMonth === month && (
        <ExtraIncome m={m} personal={personal} see={see} onClose={() => setIncomeMonth(null)} />
      )}
      {m && card && <CardSheet m={m} card={card} onClose={() => setShown(null)} setOpen={setOpen} />}
    </Page>
  );
}

/** What is left of the salary if there is one; what has been spent otherwise, and always while figures are hidden. */
type Balance = { label: string; cents: number } | null;
function purse(
  m: Month | undefined,
  month: string,
  balance: Balance,
  waiting: boolean,
  global: boolean,
): Parameters<typeof Wallet>[0] {
  const now = month === today().slice(0, 7);
  if (!m)
    return {
      label: global ? "Resumen del mes" : now ? "Llevas gastado" : `Gastaste en ${monthName(month)}`,
      cents: null,
    };
  const total = global ? " · total" : "";
  const here = m.month === m.today.slice(0, 7);
  if (hidden() || m.left_cents === null) {
    const back = m.spent_cents < 0 && !hidden();
    return {
      label: (back ? "Te han devuelto" : here ? "Llevas gastado" : `Gastaste en ${monthName(m.month)}`) + total,
      cents: Math.abs(m.spent_cents),
      balance,
      sub: balance || waiting ? null : compared(m),
    };
  }
  const has = Math.max(0, m.allowance_cents ?? 0) + m.income_cents,
    left = m.left_cents;
  return {
    label: (left < 0 ? "Te has pasado" : here ? "Te quedan" : "Te quedaron") + total,
    cents: Math.abs(left),
    over: left < 0,
    balance: m.allowance_cents! < 0 ? null : balance,
    progress: has > 0 ? m.spent_cents / has : 1,
    sub:
      m.allowance_cents! < 0
        ? `El reparto supera tu nómina en ${eur(-m.allowance_cents!)}`
        : m.spent_cents < 0
          ? `Te han devuelto ${eur(-m.spent_cents)}`
          : `${eur(m.spent_cents)} gastados${global ? " en total" : ""}`,
  };
}
function personalPurse(
  personal: PersonalMonth,
  balance: Balance,
  current: boolean,
  openIncome: () => void,
): Parameters<typeof Wallet>[0] {
  const { budget_cents: budget, income_cents: income, spent_cents: spent } = personal;
  const progress = !hidden() && budget !== null && budget > 0 ? Math.max(0, spent / budget) : null;
  return {
    label: `Gastado ${current ? "este mes" : "en el mes"} · Revolut Personal`,
    cents: spent,
    progress,
    balance,
    personal: {
      budget: hidden()
        ? null
        : budget === null
          ? "Sin presupuesto personal"
          : progress === null
            ? `Presupuesto ${eur(budget)}`
            : `${progress.toLocaleString("es-ES", { style: "percent", maximumFractionDigits: 0 })} consumido de ${eur(budget)}`,
      income: income > 0 ? { label: `+${eur(income)}`, open: openIncome } : undefined,
    },
  };
}

function ExtraIncome({
  m,
  personal,
  see,
  onClose,
}: {
  m: Month;
  personal: PersonalMonth;
  see: (p: Payment) => void;
  onClose: () => void;
}) {
  const ids = new Set(personal.income_payment_ids);
  const payments = m.payments.filter(p => ids.has(p.id));
  return (
    <Sheet title="Ingresos extra" onClose={onClose}>
      {payments.length ? (
        <ul className="rows">
          {payments.map(p => (
            <Row key={p.id} p={p} date onOpen={see} />
          ))}
        </ul>
      ) : (
        <p className="meta">El desglose aún no está disponible.</p>
      )}
    </Sheet>
  );
}

function compared(m: Month, figures: Pick<Month, "spent_cents" | "previous_cents"> = m) {
  if (figures.previous_cents === null || hidden()) return null;
  const more = figures.spent_cents - figures.previous_cents,
    before = monthName(shiftMonth(m.month, -1));
  return `${more === 0 ? "Lo mismo que" : `${eur(Math.abs(more))} ${more > 0 ? "más" : "menos"} que`} en ${before}${m.month === m.today.slice(0, 7) ? " a estas alturas" : ""}`;
}

function PersonalFigures({ personal, comparison }: { personal: PersonalMonth; comparison: string | null }) {
  return (
    <section className="block" aria-label="Comparativa y facturas">
      {comparison && <p className="facts-line">Gasto personal · {comparison}</p>}
      <dl className="legend">
        <div>
          <dt>Facturas · Cuenta Nómina</dt>
          <dd>
            {personal.bills_spent_cents === null
              ? `${eur(personal.bills_budget_cents)} de presupuesto`
              : `${eur(personal.bills_spent_cents)} de ${eur(personal.bills_budget_cents)}`}
          </dd>
        </div>
      </dl>
      {personal.bills_spent_cents === null && <p className="facts-line">Sin datos de gasto en facturas</p>}
    </section>
  );
}

/** One line of "where it goes": the bar is only drawing, against the biggest one. */
export function Share({
  of,
  cents,
  top,
  over,
  children,
  onClick,
  href,
}: {
  of: Category | null;
  cents: number;
  top: number;
  over?: boolean;
  children: ReactNode;
  href: string;
  onClick?: () => void;
}) {
  const key = of ?? "none";
  return (
    <li>
      <a className={`row spend c-${key}`} href={href} onClick={onClick}>
        <span className="chip">
          <Art of={key} />
        </span>
        <span className="spend-main">
          <span className="spend-top">
            <b>{NAME[key]}</b>
            <b className="spend-money">{eur(cents)}</b>
          </span>
          {!hidden() && (
            <span className="spend-bar" aria-hidden="true">
              <span
                className={over ? "over" : ""}
                style={{ transform: `scaleX(${top > 0 ? Math.max(0, Math.min(1, cents / top)) : 0})` }}
              />
            </span>
          )}
          <span className={"meta" + (over ? " over" : "")}>{children}</span>
        </span>
      </a>
    </li>
  );
}

export const countOf = (n: number) => (n === 0 ? "Sin pagos" : n === 1 ? "Un pago" : `${n} pagos`);

type Used = Month["pockets"];

export function DiningSubtotal({
  categories,
}: {
  categories: Pick<Used[number], "category" | "spent_cents" | "count">[];
}) {
  const dining = categories.filter(c => c.category === "fuera" || c.category === "tomar");
  if (!dining.some(c => c.count > 0)) return null;
  return (
    <dl className="legend dining-subtotal">
      <div>
        <dt>
          Consumir fuera <span className="meta">Comer fuera y Tomar algo</span>
        </dt>
        <dd>{eur(dining.reduce((sum, c) => sum + c.spent_cents, 0))}</dd>
      </div>
    </dl>
  );
}
function Where({ used, global = false }: { used: Used; global?: boolean }) {
  return (
    <section className="block" aria-labelledby="where">
      <h2 id="where">{global ? "Gasto total por categoría" : "En qué se te va"}</h2>
      <ul className="rows">
        {used.map(p => {
          const over = isOver({ spent: p.spent_cents, cap: p.cap_cents });
          return (
            <Share
              key={p.category ?? "none"}
              of={p.category}
              cents={p.spent_cents}
              top={p.cap_cents ?? used[0].spent_cents}
              over={over}
              href={`#/mes/${p.category ?? "sin"}`}
            >
              {p.cap_cents === null || hidden()
                ? countOf(p.count)
                : over
                  ? `Pasa ${eur(p.spent_cents - p.cap_cents)} del tope`
                  : `Quedan ${eur(p.cap_cents - p.spent_cents)}`}
            </Share>
          );
        })}
      </ul>
      <DiningSubtotal categories={used} />
    </section>
  );
}

const Nothing = ({ m, setOpen }: { m: Month; setOpen: (o: Opened) => void }) => (
  <Empty art={<Coin />} title={`Nada apuntado en ${monthName(m.month)}`}>
    <p>Los pagos del iPhone aparecen solos. Si falta alguno, apúntalo tú.</p>
    <button className="btn pri" onClick={() => setOpen({ mode: "new" })}>
      Añadir un pago
    </button>
  </Empty>
);

/** `aside`: under the wallet, where the list scrolls on its own and the way to the rest stays on top. */
function Latest({
  m,
  setOpen,
  see,
  selected,
  aside = false,
  global = false,
}: {
  m: Month;
  setOpen: (o: Opened) => void;
  see: (p: Payment, button: HTMLButtonElement) => void;
  selected?: number | null;
  aside?: boolean;
  global?: boolean;
}) {
  const latest = m.payments.slice(0, aside ? SIDE_PAYMENTS : 6),
    all = (
      <a className="link" href="#/historial">
        Ver todos<span className={aside ? "sr" : undefined}> los pagos</span>
      </a>
    );
  return (
    <section className="block" aria-labelledby="latest">
      {aside ? (
        <div className="block-head">
          <h2 id="latest">{global ? "Últimos pagos de todos los métodos" : "Últimos pagos"}</h2>
          {latest.length > 0 && all}
        </div>
      ) : (
        <h2 id="latest">{global ? "Últimos pagos de todos los métodos" : "Últimos pagos"}</h2>
      )}
      {latest.length ? (
        <>
          <ul className="rows">
            {latest.map(p => (
              <Row
                key={p.id}
                p={p}
                date
                onOpen={see}
                detail={selected === undefined ? undefined : { id: DETAIL, selected: selected === p.id }}
              />
            ))}
          </ul>
          {!aside && <div>{all}</div>}
        </>
      ) : aside ? (
        <p className="meta">Aquí irán saliendo los pagos del mes.</p>
      ) : (
        <Nothing m={m} setOpen={setOpen} />
      )}
    </section>
  );
}

function Overview({
  ctx,
  m,
  than,
  setOpen,
  see,
  roomy,
}: {
  ctx: Ctx;
  m: Month;
  roomy: boolean;
  than: string | null;
  setOpen: (o: Opened) => void;
  see: (p: Payment) => void;
}) {
  const used = byMoney(m.pockets.filter(p => p.count > 0));
  return (
    <>
      {m.personal && <PersonalFigures personal={m.personal} comparison={than} />}
      <Dues ctx={ctx} due={m.due} setOpen={setOpen} />
      {m.review_count > 0 && (
        <ul className="rows">
          <li>
            <a className="row to-review" href="#/revisar">
              <span className="count" aria-hidden="true">
                {m.review_count}
              </span>
              <span className="row-main">
                <b>
                  <span className="sr">{m.review_count} </span>
                  {m.review_count === 1 ? "Pago por revisar" : "Pagos por revisar"}
                </b>
                {m.uncounted_cents > 0 && !hidden() && (
                  <span className="meta">
                    {eur(m.uncounted_cents)} de {monthName(m.month)} sin contar en el total
                  </span>
                )}
              </span>
              <Icon of="right" />
            </a>
          </li>
        </ul>
      )}
      {!m.personal && (than || m.income_cents > 0) && (
        <div>
          {than && <p className="facts-line">{than}</p>}
          {m.income_cents > 0 && <p className="facts-line in">Han entrado {eur(m.income_cents)} en total</p>}
        </div>
      )}
      {used.length > 0 && <Where used={used} global />}
      <ul className="rows to-pay">
        <li>
          <a className="row" href={`#/nomina/${m.month}`}>
            <span className="chip">
              <Icon of="pay" />
            </span>
            <span className="row-main">
              <b>Tu nómina</b>
              <span className="meta">Reparte lo que cobras cada mes</span>
            </span>
            <Icon of="right" />
          </a>
        </li>
      </ul>
      {!roomy ? (
        <Latest m={m} setOpen={setOpen} see={see} global />
      ) : (
        !m.payments.length && <Nothing m={m} setOpen={setOpen} />
      )}
      {m.plan.salary_cents !== null && m.allowance_cents !== null && <Split m={m} />}
    </>
  );
}

/** Where the salary goes. Widths are only drawing; every figure shown comes from the server. */
function Split({ m }: { m: Month }) {
  const allowance = m.allowance_cents!,
    salary = m.plan.salary_cents!;
  const parts = m.plan.allocations.map((a, i) => ({ key: "a" + i, name: a.name, cents: a.cents, cls: a.kind }));
  const has = Math.max(0, allowance) + m.income_cents,
    spent = Math.max(0, Math.min(m.spent_cents, has));
  const bar = [
    ...parts,
    { key: "spent", name: "Gastado", cents: spent, cls: "spent" },
    { key: "free", name: "Libre", cents: has - spent, cls: "free" },
  ].filter(x => x.cents > 0);
  return (
    <section className="split" aria-labelledby="split">
      <div className="split-head">
        <h2 id="split">Nómina</h2>
        <b>{eur(salary)}</b>
      </div>
      {!m.personal && !hidden() && (
        <div className="split-bar" aria-hidden="true">
          {bar.map(x => (
            <span key={x.key} className={"seg-" + x.cls} style={{ flexGrow: x.cents }} />
          ))}
        </div>
      )}
      <dl className="legend">
        {parts.map(x => (
          <div key={x.key}>
            <dt>
              <i className={"seg-" + x.cls} />
              {x.name}
            </dt>
            <dd>{eur(x.cents)}</dd>
          </div>
        ))}
        <div>
          <dt>
            <i className="seg-free" />
            {m.personal ? "Después del reparto" : "Paga personal"}
          </dt>
          <dd>{eur(allowance)}</dd>
        </div>
        {!m.personal && m.income_cents > 0 && (
          <div>
            <dt>
              <i className="seg-free" />
              Ha entrado
            </dt>
            <dd>+{eur(m.income_cents)}</dd>
          </div>
        )}
        {!m.personal && (
          <div className="strong">
            <dt>
              <i className="seg-spent" />
              Gasto total
            </dt>
            <dd>{eur(m.spent_cents)}</dd>
          </div>
        )}
      </dl>
      <a className="link" href="#/ajustes">
        Cambiar el reparto
      </a>
    </section>
  );
}
