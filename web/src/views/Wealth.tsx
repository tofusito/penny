import { useState } from "react";
import { api } from "../api";
import { GroupArt, Icon } from "../art";
import type { Account, Group, NetWorth } from "../contract";
import { decimal, eur, hidden, MASK, shortDate } from "../format";
import { Amount, Empty, Failure, Loading, useLoad, type Ctx } from "../ui";
import { AccountSheet, NewAccount } from "./accounts";
import { History } from "./Evolution";

export const GROUPS: Group[] = ["daily", "savings", "emergency", "investment"];
export const GROUP: Record<Group, string> = { daily: "Día a día", savings: "Ahorro", emergency: "Emergencia", investment: "Inversiones" };

/** Only a drawing of the server's group totals; overdrawn groups have no width. Names and figures live next to it. */
export function GroupBar({ groups }: { groups: Record<Group, number> }) {
  if (hidden() || !GROUPS.some(g => groups[g] > 0)) return null;
  return <span className="bar" aria-hidden="true">{GROUPS.filter(g => groups[g] > 0).map(g => <span key={g} className={"seg-" + g} style={{ flexGrow: groups[g] }} />)}</span>;
}

/** What the market did, in words and with an arrow: colour is never the only sign. */
export function Market({ cents }: { cents: number }) {
  const way = hidden() ? "flat" : cents > 0 ? "up" : cents < 0 ? "down" : "flat";
  return (
    <span className={"market " + way}>
      <Icon of={way} />
      {hidden() ? `Mercado: ${MASK} €` : cents > 0 ? `El mercado ha sumado ${eur(cents)}` : cents < 0 ? `El mercado ha restado ${eur(-cents)}` : "El mercado no lo ha movido"}
    </span>
  );
}

const PRICE_TAG = { ok: "", waiting: "Esperando precio", stale: "Precio atrasado", check: "Precio por confirmar" } as const;

export function AccountFacts({ a }: { a: Account }) {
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
      <span className="meta">Al empezar {eur(v.start_cents)}. Aportado después {eur(v.added_cents)}.</span>
      {v.price_state !== "ok" && <span className={"why" + (v.price_state === "check" ? " ask" : "")}>{PRICE_TAG[v.price_state]}</span>}
      {v.units_estimated && <span className="why">Participaciones estimadas</span>}
    </>
  );
}

function AccountRow({ a, onOpen }: { a: Account; onOpen: () => void }) {
  return (
    <li>
      <button className={"account" + (a.closed ? " out" : "")} onClick={onOpen}>
        <span className="account-top"><b>{a.name}</b><b className={"account-value" + (a.value_cents < 0 ? " below" : "")}>{eur(a.value_cents)}</b></span>
        {a.value_cents < 0 && <span className="why">En descubierto</span>}
        {!a.closed && <AccountFacts a={a} />}
      </button>
    </li>
  );
}

function Months({ months, has }: { months: number | null; has: boolean }) {
  let text: string;
  if (!has) text = "Aún no hay fondo de emergencia apuntado.";
  else if (months === null) text = "Aún no se puede calcular: hacen falta 3 meses completos con gastos apuntados.";
  else if (hidden()) text = `Cubre ${MASK} meses de tus gastos.`;
  else text = `Cubre ${months.toLocaleString("es-ES", { maximumFractionDigits: 1 })} ${months === 1 ? "mes" : "meses"} de tus gastos.`;
  // Six slots, one per month; a longer cushion fills them all and the sentence carries the figure.
  return (
    <section className="cushion" aria-labelledby="cushion">
      <span className="cushion-art"><GroupArt of="emergency" /></span>
      <div>
        <h2 id="cushion">Fondo de emergencia</h2>
        <p>{text}</p>
        {has && months !== null && !hidden() && <span className="slots" aria-hidden="true">{[0, 1, 2, 3, 4, 5].map(i => <i key={i}><span style={{ transform: `scaleX(${Math.max(0, Math.min(1, months - i))})` }} /></i>)}</span>}
      </div>
    </section>
  );
}

const RANGES = [[90, "3 meses"], [365, "1 año"], [3660, "Todo"]] as const;

export function Wealth({ ctx }: { ctx: Ctx }) {
  const [days, setDays] = useState(90);
  const { data, stale, error, reload } = useLoad(ctx, "worth" + days, () => api<NetWorth>("GET", `/networth?days=${days}`));
  const [open, setOpen] = useState<number | "new" | null>(null);
  const opened = typeof open === "number" ? data?.accounts.find(a => a.id === open) : undefined;
  const live = data?.accounts.filter(a => !a.closed) ?? [];
  const closed = data?.accounts.filter(a => a.closed) ?? [];
  return (
    <>
      <div className="title"><h1 tabIndex={-1}>Patrimonio</h1>{data && data.accounts.length > 0 && <button className="btn pri" onClick={() => setOpen("new")}>Añadir cuenta</button>}</div>
      {error && <Failure text={error} retry={reload} />}
      {!data ? !error && <Loading /> : !data.accounts.length ? (
        <Empty art={<GroupArt of="savings" />} title="Aún no hay cuentas"><p>Añade dónde tienes el dinero: el banco del día a día, el colchón, tus inversiones.</p><button className="btn pri" onClick={() => setOpen("new")}>Añadir la primera</button></Empty>
      ) : (
        <div className={"wealth" + (stale ? " stale" : "")} aria-busy={stale}>
          <div className="summary">
            <section className="hero total" aria-labelledby="total">
              <div className="hero-art"><GroupArt of="investment" /></div>
              <div className="hero-front">
                <p id="total">En total</p>
                <Amount cents={data.total_cents} />
                <p className="hero-sub">{live.length === 1 ? "en una cuenta" : `entre ${live.length} cuentas`}</p>
              </div>
            </section>
            <section aria-labelledby="split-groups">
              <h2 id="split-groups" className="sr">Reparto</h2>
              <GroupBar groups={data.groups} />
              <ul className="groups">{GROUPS.map(g => <li key={g} className={"pocket c-" + g}>
                <span className="pocket-art"><GroupArt of={g} /></span>
                <span className="pocket-front"><span className="pocket-name"><i className={"seg-" + g} />{GROUP[g]}</span><b style={{ "--len": eur(data.groups[g]).length } as React.CSSProperties}>{eur(data.groups[g])}</b></span>
              </li>)}</ul>
            </section>
            <Months months={data.emergency_months} has={live.some(a => a.group === "emergency")} />
          </div>
          <div className="side">
            <History history={data.history} today={data.today}>
              <div className="seg" role="group" aria-label="Periodo">{RANGES.map(([n, label]) => <button key={n} aria-pressed={days === n} onClick={() => setDays(n)}>{label}</button>)}</div>
            </History>
            <section aria-labelledby="accounts">
              <h2 id="accounts">Cuentas</h2>
              {GROUPS.filter(g => live.some(a => a.group === g)).map(g => <div key={g} className="account-group">
                <h3>{GROUP[g]}</h3>
                <ul className="rows">{live.filter(a => a.group === g).map(a => <AccountRow key={a.id} a={a} onOpen={() => setOpen(a.id)} />)}</ul>
              </div>)}
              {!live.length && <p className="meta">Todas las cuentas están cerradas.</p>}
              {closed.length > 0 && <details className="closed"><summary>Cuentas cerradas ({closed.length})</summary><ul className="rows">{closed.map(a => <AccountRow key={a.id} a={a} onOpen={() => setOpen(a.id)} />)}</ul></details>}
            </section>
          </div>
        </div>
      )}
      {open === "new" && <NewAccount ctx={ctx} onClose={() => setOpen(null)} />}
      {opened && <AccountSheet ctx={ctx} a={opened} onClose={() => setOpen(null)} />}
    </>
  );
}
