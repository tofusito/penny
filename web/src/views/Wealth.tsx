import { useState } from "react";
import { api } from "../api";
import { GroupArt, Icon } from "../art";
import type { Account, DirectDebit, Group, NetWorth, Settings } from "../contract";
import { decimal, eur, hidden, MASK, shortDate } from "../format";
import { Page, Wallet, type Slip } from "../frame";
import { HoldingLogo, KIND, kindOf, KINDS, type Kind } from "../holdings";
import { Sheet, useRoomy } from "../layers";
import { Empty, Failure, Loading, useLoad, type Ctx } from "../ui";
import { AccountCards } from "./accountCards";
import { AccountDebits, AccountMovements } from "./accountActivity";
import type { Opened } from "./payments";
import { AccountSheet, NewAccount } from "./accounts";
import { History } from "./Evolution";
import { Goals, type OpenGoal } from "./goals";
import { Transfers } from "./transfers";

export const MONEY: Group[] = ["daily", "savings", "reserve", "bills", "emergency"];
export const GROUP: Record<Group, string> = {
  daily: "Día a día",
  savings: "Ahorro",
  reserve: "Apartado para facturas",
  bills: "Donde se cobran las facturas",
  emergency: "Emergencia",
  investment: "Inversiones",
};
const invested = (p: { groups: Record<Group, number> }) => p.groups.investment;
const saved = (p: { groups: Record<Group, number> }) => MONEY.reduce((t, g) => t + p.groups[g], 0);

/** What the market did, in words and with an arrow: colour is never the only sign. */
function Market({ cents, since = "" }: { cents: number; since?: string }) {
  const way = hidden() ? "flat" : cents > 0 ? "up" : cents < 0 ? "down" : "flat";
  return (
    <span className={"market " + way}>
      <Icon of={way} />
      {hidden()
        ? `Mercado: ${MASK} €`
        : cents > 0
          ? `El mercado ha sumado ${eur(cents)}`
          : cents < 0
            ? `El mercado ha restado ${eur(-cents)}`
            : "El mercado no lo ha movido"}
      {since}
    </span>
  );
}

const PRICE_TAG = {
  ok: "",
  waiting: "Esperando precio",
  stale: "Precio atrasado",
  check: "Precio por confirmar",
} as const;

/** `brief` is the list: what was put in stays for the sheet. */
export function AccountFacts({ a, brief = false }: { a: Account; brief?: boolean }) {
  if (a.money)
    return (
      <>
        <span className="meta">
          {a.money.estimated ? "Desde el saldo del " : "Saldo del "}
          {shortDate(a.money.reading.at)}
        </span>
        {a.money.estimated && <span className="why">Saldo estimado</span>}
      </>
    );
  const v = a.investment!;
  return (
    <>
      <span className="meta">
        {v.price !== null && v.price_date !== null
          ? `Precio ${decimal(v.price)} € del ${shortDate(v.price_date)}`
          : v.price_state === "waiting"
            ? "Aún sin precio. El primero puede tardar hasta una hora."
            : "Aún sin precio"}
      </span>
      {v.price !== null && <Market cents={v.market_cents} />}
      {!brief && (
        <span className="meta">
          Al empezar {eur(v.start_cents)}. Aportado después {eur(v.added_cents)}.
        </span>
      )}
      {v.price_state !== "ok" && (
        <span className={"why" + (v.price_state === "check" ? " ask" : "")}>{PRICE_TAG[v.price_state]}</span>
      )}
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
          <span className="account-top">
            <b>{a.name}</b>
            <b className={"account-value" + (below ? " below" : "")}>{eur(a.value_cents)}</b>
          </span>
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

const byKind = (live: Account[], kind: Kind) =>
  live.filter(a => kindOf(a) === kind).sort((a, b) => (hidden() ? a.id - b.id : b.value_cents - a.value_cents));

/** Funds, stocks and gold apart, each with its total and its weight in the whole. */
function Holdings({ live, rows }: { live: Account[]; rows: Rows }) {
  const all = worth(live);
  return KINDS.map(kind => {
    const of = byKind(live, kind),
      sum = worth(of);
    return (
      of.length > 0 && (
        <div key={kind} className={"account-group kind " + kind}>
          <div className="kind-top">
            <h3>{KIND[kind]}</h3>
            <b>{eur(sum)}</b>
          </div>
          {all > 0 && !hidden() && (
            <div className="kind-weight">
              <span className="spend-bar" aria-hidden="true">
                <span style={{ transform: `scaleX(${sum / all})` }} />
              </span>
              <span className="meta">
                {percent(sum, all)}
                <span className="sr"> de tus inversiones</span>
              </span>
            </div>
          )}
          {rows(of)}
        </div>
      )
    );
  });
}

const slip = (
  key: string,
  look: string,
  name: string,
  value: string,
  sub: React.ReactNode,
  open: () => void,
): Slip => ({
  key,
  look,
  open,
  face: (
    <>
      <span className="slip-top">
        <span>{name}</span>
        <span className="slip-money">{value}</span>
      </span>
      <span className="slip-sub">
        <span className="sr">, </span>
        {sub}
      </span>
    </>
  ),
});

const RANGES = [
  [90, "3 meses"],
  [365, "1 año"],
  [3660, "Todo"],
] as const;

export const Investments = ({ ctx }: { ctx: Ctx }) => <Worth ctx={ctx} invest />;
export function Savings({ ctx, sub, setOpen }: { ctx: Ctx; sub: string | null; setOpen: (o: Opened) => void }) {
  const settings = useLoad(ctx, "settings", () => api<Settings>("GET", "/settings"));
  const debits = useLoad(ctx, "direct-debits", () => api<DirectDebit[]>("GET", "/direct-debits"));
  return <Worth ctx={ctx} invest={false} banking={{ settings, debits, sub, setOpen }} />;
}

type Banking = {
  settings: Parameters<typeof AccountCards>[0]["settings"];
  debits: Parameters<typeof AccountDebits>[0]["debits"];
  sub: string | null;
  setOpen: (o: Opened) => void;
};

type Rows = (of: Account[]) => React.ReactNode;

/** The accounts by what they are for. A purpose without accounts is not drawn. */
function Purposes({ live, rows }: { live: Account[]; rows: Rows }) {
  const of = (...groups: Group[]) => live.filter(a => groups.includes(a.group));
  const byGroup = (groups: Group[]) =>
    groups
      .filter(g => of(g).length)
      .map(g => (
        <div key={g} className="account-group">
          <h3>{GROUP[g]}</h3>
          {rows(of(g))}
        </div>
      ));
  const mine = of("daily", "savings"),
    bills = of("reserve", "bills"),
    safe = of("emergency");
  return (
    <>
      {mine.length > 0 && (
        <section className="block" aria-labelledby="yours">
          <h2 id="yours">Para ti</h2>
          {byGroup(["daily", "savings"])}
        </section>
      )}
      {bills.length > 0 && (
        <section className="block" aria-labelledby="bills">
          <div className="purpose">
            <span className="purpose-art c-bills">
              <GroupArt of="bills" />
            </span>
            <h2 id="bills">Facturas</h2>
            <b>{eur(worth(bills))}</b>
          </div>
          {byGroup(["reserve", "bills"])}
        </section>
      )}
      {safe.length > 0 && (
        <section className="block" aria-labelledby="safe">
          <div className="purpose">
            <span className="purpose-art c-emergency">
              <GroupArt of="emergency" />
            </span>
            <h2 id="safe">Emergencia</h2>
            <span className="why">No se toca</span>
          </div>
          {rows(safe)}
        </section>
      )}
    </>
  );
}

/** Two halves that never mix, except in "Ver todo junto". */
function Worth({ ctx, invest, banking }: { ctx: Ctx; invest: boolean; banking?: Banking }) {
  const [days, setDays] = useState(90);
  const { data, stale, error, reload } = useLoad(ctx, "worth" + days, () =>
    api<NetWorth>("GET", `/networth?days=${days}`),
  );
  const [open, setOpen] = useState<number | "new" | null>(null);
  const of = invest ? invested : saved,
    add = invest ? "Añadir inversión" : "Añadir cuenta";
  const mine = data?.accounts.filter(a => (a.group === "investment") === invest) ?? [];
  const [goal, setGoal] = useState<OpenGoal>(null);
  const [kind, setKind] = useState<Kind | null>(null);
  const opened = mine.find(a => a.id === open);
  const live = mine.filter(a => !a.closed),
    closed = mine.filter(a => a.closed);
  const priced = live.filter(a => a.investment?.price != null);
  const rows: Rows = of => (
    <ul className="rows">
      {of.map(a => (
        <AccountRow key={a.id} a={a} onOpen={() => setOpen(a.id)} />
      ))}
    </ul>
  );
  const evolution = data && (
    <History history={data.history} of={of} today={data.today}>
      <div className="seg" role="group" aria-label="Periodo">
        {RANGES.map(([n, label]) => (
          <button key={n} aria-pressed={days === n} onClick={() => setDays(n)}>
            {label}
          </button>
        ))}
      </div>
    </History>
  );
  const total = !data ? null : invest ? of(data) : data.available_cents,
    all = worth(live);
  // What the wallet holds: kinds of investment, or what the savings are put aside for.
  const kinds = invest ? KINDS.filter(k => byKind(live, k).length) : [],
    own = live.filter(a => a.group === "daily" || a.group === "savings");
  const slips = !data
    ? []
    : invest
      ? kinds.map(k => {
          const of = byKind(live, k),
            sum = worth(of);
          return slip(
            k,
            "tint c-" + k,
            KIND[k],
            eur(sum),
            <>
              <span>{of.length === 1 ? of[0].name : `${of.length} posiciones`}</span>
              {all > 0 && !hidden() && <span>{percent(sum, all)}</span>}
            </>,
            () => setKind(k),
          );
        })
      : data.goals.length
        ? data.goals.slice(0, 6).map(g =>
            slip(
              "g" + g.id,
              "tint c-viajes",
              g.name,
              eur(g.saved_cents),
              <>
                <span>Objetivo</span>
                {g.target_cents !== null && <span>de {eur(g.target_cents)}</span>}
              </>,
              () => setGoal(g.id),
            ),
          )
        : own
            .slice(0, 6)
            .map(a =>
              slip("a" + a.id, "paper", a.name, eur(a.value_cents), <span>{GROUP[a.group]}</span>, () => setOpen(a.id)),
            );
  const roomy = useRoomy();
  const goals = data && <Goals ctx={ctx} data={data} open={goal} setOpen={setGoal} />;
  const inKind = kind ? byKind(live, kind) : [];
  return (
    <Page
      ctx={ctx}
      side={roomy && data && <div className={"month" + (stale ? " stale" : "")}>{invest ? evolution : goals}</div>}
      left={<h1 tabIndex={-1}>{invest ? "Inversiones" : "Ahorro"}</h1>}
      mini={mine.length ? total : null}
      hero={
        !data || mine.length ? (
          <Wallet
            label={invest ? "Tus inversiones valen" : "Disponible para ti"}
            cents={total}
            slips={slips}
            sub={
              !data ? null : !invest ? (
                "Sin facturas, emergencia ni objetivos"
              ) : priced.length > 0 ? (
                <Market
                  cents={priced.reduce((t, a) => t + a.investment!.market_cents, 0)}
                  since={hidden() ? "" : " desde que las apuntaste"}
                />
              ) : null
            }
          />
        ) : undefined
      }
    >
      {banking?.sub === "tarjetas" && data && (
        <AccountCards ctx={ctx} settings={banking.settings} accounts={mine} target />
      )}
      {error && <Failure text={error} retry={reload} />}
      {!data ? (
        !error && <Loading />
      ) : !mine.length ? (
        <Empty
          art={<GroupArt of={invest ? "investment" : "savings"} />}
          title={invest ? "Aún no hay inversiones" : "Aún no hay cuentas"}
        >
          <p>
            {invest
              ? "Añade tus fondos, acciones u oro. El precio se actualiza solo."
              : "Añade dónde tienes el dinero: el banco del día a día, el ahorro, lo de las facturas y el fondo de emergencia."}
          </p>
          <button className="btn pri" onClick={() => setOpen("new")}>
            {add}
          </button>
        </Empty>
      ) : (
        <div className={"month" + (stale ? " stale" : "")} aria-busy={stale}>
          {!roomy && (invest ? evolution : (data.goals.length > 0 || live.some(a => a.group === "savings")) && goals)}
          {invest ? (
            <section className="block" aria-labelledby="accounts">
              <h2 id="accounts">Lo que tienes</h2>
              <Holdings live={live} rows={rows} />
            </section>
          ) : (
            <Transfers ctx={ctx} accounts={data.accounts} transfers={data.transfers}>
              <Purposes live={live} rows={rows} />
            </Transfers>
          )}
          {!live.length && (
            <p className="meta">
              {invest ? "Todas las inversiones están cerradas." : "Todas las cuentas están cerradas."}
            </p>
          )}
          <button className="btn more" onClick={() => setOpen("new")}>
            {add}
          </button>
          {closed.length > 0 && (
            <details className="closed">
              <summary>
                {invest ? "Inversiones cerradas" : "Cuentas cerradas"} ({closed.length})
              </summary>
              {rows(closed)}
            </details>
          )}
          {!invest && (
            <details className="together">
              <summary>Ver todo junto</summary>
              <dl className="legend">
                <div>
                  <dt>En tus cuentas</dt>
                  <dd>{eur(saved(data))}</dd>
                </div>
                <div>
                  <dt>Inversiones</dt>
                  <dd>{eur(invested(data))}</dd>
                </div>
                <div className="strong">
                  <dt>En total</dt>
                  <dd>{eur(data.total_cents)}</dd>
                </div>
              </dl>
              <p className="meta">Abajo, lo que suman todas tus cuentas, sin inversiones.</p>
              {evolution}
            </details>
          )}
        </div>
      )}
      {kind && inKind.length > 0 && (
        <Sheet
          lift
          tall
          title={`${KIND[kind]}, ${hidden() ? "cifra oculta" : eur(worth(inKind))}`}
          onClose={() => setKind(null)}
          head={
            <span className="head-line">
              <span className="head-row">
                <span className="row-main">
                  <b>{KIND[kind]}</b>
                </span>
                <span className="big-money">{eur(worth(inKind))}</span>
              </span>
            </span>
          }
        >
          {rows(inKind)}
        </Sheet>
      )}
      {open === "new" && <NewAccount ctx={ctx} invest={invest} onClose={() => setOpen(null)} />}
      {banking && banking.sub !== "tarjetas" && data && (
        <AccountCards ctx={ctx} settings={banking.settings} accounts={mine} />
      )}
      {opened && (
        <AccountSheet ctx={ctx} a={opened} onClose={() => setOpen(null)}>
          {banking && opened.money && (
            <div className="account-tools">
              <AccountCards ctx={ctx} settings={banking.settings} accounts={mine} account={opened} />
              <AccountDebits
                ctx={ctx}
                debits={banking.debits}
                accounts={mine}
                account={opened}
                setOpen={banking.setOpen}
              />
              <AccountMovements ctx={ctx} id={opened.id} setOpen={banking.setOpen} />
            </div>
          )}
        </AccountSheet>
      )}
    </Page>
  );
}
