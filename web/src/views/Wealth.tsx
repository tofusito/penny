import { useState } from "react";
import { api } from "../api";
import { GroupArt, Icon } from "../art";
import type { Account, Group, NetWorth } from "../contract";
import { decimal, eur, hidden, MASK, shortDate } from "../format";
import { HoldingLogo, KIND, kindOf, KINDS } from "../holdings";
import { Amount, Empty, Failure, Loading, useLoad, type Ctx } from "../ui";
import { AccountSheet, NewAccount } from "./accounts";
import { History } from "./Evolution";
import { Goals } from "./goals";

export const MONEY: Group[] = ["daily", "savings", "reserve", "bills", "emergency"];
export const GROUP: Record<Group, string> = { daily: "Día a día", savings: "Ahorro", reserve: "Apartado para facturas", bills: "Donde se cobran las facturas", emergency: "Emergencia", investment: "Inversiones" };
const invested = (p: { groups: Record<Group, number> }) => p.groups.investment;
const saved = (p: { groups: Record<Group, number> }) => MONEY.reduce((t, g) => t + p.groups[g], 0);

/** What the market did, in words and with an arrow: colour is never the only sign. */
function Market({ cents, since = "" }: { cents: number; since?: string }) {
  const way = hidden() ? "flat" : cents > 0 ? "up" : cents < 0 ? "down" : "flat";
  return (
    <span className={"market " + way}>
      <Icon of={way} />
      {hidden() ? `Mercado: ${MASK} €` : cents > 0 ? `El mercado ha sumado ${eur(cents)}` : cents < 0 ? `El mercado ha restado ${eur(-cents)}` : "El mercado no lo ha movido"}{since}
    </span>
  );
}

const PRICE_TAG = { ok: "", waiting: "Esperando precio", stale: "Precio atrasado", check: "Precio por confirmar" } as const;

/** `brief` is the list: what was put in stays for the sheet. */
export function AccountFacts({ a, brief = false }: { a: Account; brief?: boolean }) {
  if (a.money) return (
    <>
      <span className="meta">{a.money.estimated ? "Desde el saldo del " : "Saldo del "}{shortDate(a.money.reading.at)}</span>
      {a.money.estimated && <span className="why">Saldo estimado</span>}
    </>
  );
  const v = a.investment!;
  return (
    <>
      <span className="meta">{v.price !== null && v.price_date !== null ? `Precio ${decimal(v.price)} € del ${shortDate(v.price_date)}` : v.price_state === "waiting" ? "Aún sin precio. El primero puede tardar hasta una hora." : "Aún sin precio"}</span>
      {v.price !== null && <Market cents={v.market_cents} />}
      {!brief && <span className="meta">Al empezar {eur(v.start_cents)}. Aportado después {eur(v.added_cents)}.</span>}
      {v.price_state !== "ok" && <span className={"why" + (v.price_state === "check" ? " ask" : "")}>{PRICE_TAG[v.price_state]}</span>}
      {v.units_estimated && <span className="why">Participaciones estimadas</span>}
    </>
  );
}

function AccountRow({ a, onOpen }: { a: Account; onOpen: () => void }) {
  const below = a.value_cents < 0 && !hidden();
  return (
    <li>
      <button className={"account" + (a.investment ? " holding" : "") + (a.closed ? " out" : "")} onClick={onOpen}>
        {a.investment && <HoldingLogo a={a} />}
        <span className="account-main">
          <span className="account-top"><b>{a.name}</b><b className={"account-value" + (below ? " below" : "")}>{eur(a.value_cents)}</b></span>
          {below && <span className="why">En descubierto</span>}
          {!a.closed && <AccountFacts a={a} brief />}
        </span>
      </button>
    </li>
  );
}

const worth = (of: Account[]) => of.reduce((t, a) => t + a.value_cents, 0);
const percent = (part: number, whole: number) => {
  const p = (part / whole) * 100;
  return p > 0 && p < 1 ? "menos del 1 %" : p > 99 && p < 100 ? "más del 99 %" : `${Math.round(p)} %`;
};

/** Funds, stocks and gold apart, each with its total and its weight in the whole. */
function Holdings({ live, rows }: { live: Account[]; rows: Rows }) {
  const all = worth(live);
  return KINDS.map(kind => {
    const of = live.filter(a => kindOf(a) === kind).sort((a, b) => (hidden() ? a.id - b.id : b.value_cents - a.value_cents)), sum = worth(of);
    return of.length > 0 && (
      <div key={kind} className={"account-group kind " + kind}>
        <div className="kind-top"><h3>{KIND[kind]}</h3><b>{eur(sum)}</b></div>
        {all > 0 && !hidden() && <div className="kind-weight"><span className="share-bar" aria-hidden="true"><span style={{ transform: `scaleX(${sum / all})` }} /></span><span className="meta">{percent(sum, all)}<span className="sr"> de tus inversiones</span></span></div>}
        {rows(of)}
      </div>
    );
  });
}

const RANGES = [[90, "3 meses"], [365, "1 año"], [3660, "Todo"]] as const;

export const Investments = ({ ctx }: { ctx: Ctx }) => <Worth ctx={ctx} invest />;
export const Savings = ({ ctx }: { ctx: Ctx }) => <Worth ctx={ctx} invest={false} />;

type Rows = (of: Account[]) => React.ReactNode;

/** The accounts by what they are for. A purpose without accounts is not drawn. */
function Purposes({ live, rows }: { live: Account[]; rows: Rows }) {
  const of = (...groups: Group[]) => live.filter(a => groups.includes(a.group));
  const byGroup = (groups: Group[]) => groups.filter(g => of(g).length).map(g => <div key={g} className="account-group"><h3>{GROUP[g]}</h3>{rows(of(g))}</div>);
  const mine = of("daily", "savings"), bills = of("reserve", "bills"), safe = of("emergency");
  return (
    <>
      {mine.length > 0 && <section aria-labelledby="yours"><h2 id="yours">Para ti</h2>{byGroup(["daily", "savings"])}</section>}
      {bills.length > 0 && <section aria-labelledby="bills">
        <div className="purpose"><span className="purpose-art c-bills"><GroupArt of="bills" /></span><h2 id="bills">Facturas</h2><b>{eur(worth(bills))}</b></div>
        {byGroup(["reserve", "bills"])}
      </section>}
      {safe.length > 0 && <section aria-labelledby="safe">
        <div className="purpose"><span className="purpose-art c-emergency"><GroupArt of="emergency" /></span><h2 id="safe">Emergencia</h2><span className="why">No se toca</span></div>
        {rows(safe)}
      </section>}
    </>
  );
}

/** Two halves that never mix, except in "Ver todo junto". */
function Worth({ ctx, invest }: { ctx: Ctx; invest: boolean }) {
  const [days, setDays] = useState(90);
  const { data, stale, error, reload } = useLoad(ctx, "worth" + days, () => api<NetWorth>("GET", `/networth?days=${days}`));
  const [open, setOpen] = useState<number | "new" | null>(null);
  const of = invest ? invested : saved, add = invest ? "Añadir inversión" : "Añadir cuenta";
  const mine = data?.accounts.filter(a => (a.group === "investment") === invest) ?? [];
  const opened = mine.find(a => a.id === open);
  const live = mine.filter(a => !a.closed), closed = mine.filter(a => a.closed);
  const priced = live.filter(a => a.investment?.price != null);
  const rows: Rows = of => <ul className="rows">{of.map(a => <AccountRow key={a.id} a={a} onOpen={() => setOpen(a.id)} />)}</ul>;
  const evolution = data && <History history={data.history} of={of} today={data.today}>
    <div className="seg" role="group" aria-label="Periodo">{RANGES.map(([n, label]) => <button key={n} aria-pressed={days === n} onClick={() => setDays(n)}>{label}</button>)}</div>
  </History>;
  return (
    <>
      <div className="title"><h1 tabIndex={-1}>{invest ? "Inversiones" : "Ahorro"}</h1>{mine.length > 0 && <button className="btn pri" onClick={() => setOpen("new")}>{add}</button>}</div>
      {error && <Failure text={error} retry={reload} />}
      {!data ? !error && <Loading /> : !mine.length ? (
        <Empty art={<GroupArt of={invest ? "investment" : "savings"} />} title={invest ? "Aún no hay inversiones" : "Aún no hay cuentas"}><p>{invest ? "Añade tus fondos, acciones u oro. El precio se actualiza solo." : "Añade dónde tienes el dinero: el banco del día a día, el ahorro, lo de las facturas y el fondo de emergencia."}</p><button className="btn pri" onClick={() => setOpen("new")}>{add}</button></Empty>
      ) : (
        <div className={"wealth" + (stale ? " stale" : "")} aria-busy={stale}>
          <div className="summary">
            <section className="hero total" aria-labelledby="total">
              <div className="hero-art"><GroupArt of={invest ? "investment" : "savings"} /></div>
              <div className="hero-front">
                <p id="total">{invest ? "Tus inversiones valen" : "Disponible para ti"}</p>
                <Amount cents={invest ? of(data) : data.available_cents} />
                {!invest && <p className="hero-sub">Día a día y ahorro sin objetivo. Sin facturas ni emergencia.</p>}
                {priced.length > 0 && <Market cents={priced.reduce((t, a) => t + a.investment!.market_cents, 0)} since={hidden() ? "" : " desde que las apuntaste"} />}
              </div>
            </section>
            {invest ? evolution : (data.goals.length > 0 || live.some(a => a.group === "savings")) && <Goals ctx={ctx} data={data} />}
          </div>
          <div className="side">
            {invest ? <section aria-labelledby="accounts"><h2 id="accounts">Lo que tienes</h2><Holdings live={live} rows={rows} /></section> : <Purposes live={live} rows={rows} />}
            {!live.length && <p className="meta">{invest ? "Todas las inversiones están cerradas." : "Todas las cuentas están cerradas."}</p>}
            {closed.length > 0 && <details className="closed"><summary>{invest ? "Inversiones cerradas" : "Cuentas cerradas"} ({closed.length})</summary>{rows(closed)}</details>}
            {!invest && <details className="together"><summary>Ver todo junto</summary>
              <dl className="legend">
                <div><dt>En tus cuentas</dt><dd>{eur(saved(data))}</dd></div>
                <div><dt>Inversiones</dt><dd>{eur(invested(data))}</dd></div>
                <div className="strong"><dt>En total</dt><dd>{eur(data.total_cents)}</dd></div>
              </dl>
              <p className="meta">Abajo, lo que suman todas tus cuentas, sin inversiones.</p>
              {evolution}
            </details>}
          </div>
        </div>
      )}
      {open === "new" && <NewAccount ctx={ctx} invest={invest} onClose={() => setOpen(null)} />}
      {opened && <AccountSheet ctx={ctx} a={opened} onClose={() => setOpen(null)} />}
    </>
  );
}
