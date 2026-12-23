import { flushSync } from "react-dom";
import { api } from "../api";
import { Art, Icon } from "../art";
import type { Category, Month } from "../contract";
import { CATEGORIES, eur, hidden, monthName, NAME } from "../format";
import { Empty, Failure, Loading, useLoad, type Ctx } from "../ui";
import { MonthPicker } from "./MonthView";
import { Row, type Opened } from "./payments";

export type PocketId = Category | "sin";
const ids: PocketId[] = [...CATEGORIES, "sin"];

/** Morphs one pocket into its detail where the browser can; otherwise just goes. */
export function go(hash: string) {
  const move = () => { location.hash = hash; };
  const doc = document as Document & { startViewTransition?: (f: () => Promise<void> | void) => unknown };
  if (!doc.startViewTransition || matchMedia("(prefers-reduced-motion: reduce)").matches) return move();
  doc.startViewTransition(() => new Promise<void>(done => {
    addEventListener("hashchange", () => { flushSync(() => {}); requestAnimationFrame(() => done()); }, { once: true });
    move();
    setTimeout(done, 200);
  }));
}

export function Pockets({ ctx, month, setMonth, open: asked, setOpen }: { ctx: Ctx; month: string; setMonth: (m: string) => void; open: string | null; setOpen: (o: Opened) => void }) {
  const open = ids.find(x => x === asked) ?? null;
  const { data, stale, error, reload } = useLoad(ctx, month, () => api<Month>("GET", `/month/${month}`));
  const pocket = (id: PocketId) => {
    const category = id === "sin" ? null : id;
    const p = data?.pockets.find(x => x.category === category);
    return { key: category ?? ("none" as const), spent: p?.spent_cents ?? 0, cap: p?.cap_cents ?? (category ? data?.plan.caps[category] ?? null : null), count: p?.count ?? 0 };
  };
  const card = (id: PocketId) => {
    const p = pocket(id), over = p.cap !== null && p.spent > p.cap;
    return (
      <>
        <span className="pocket-art" style={{ viewTransitionName: "art-" + id }}><Art of={p.key} /></span>
        <span className="pocket-front">
          <span className="pocket-name">{NAME[p.key]}</span>
          <b style={{ "--len": eur(p.spent).length } as React.CSSProperties}>{eur(p.spent)}</b>
          {p.cap !== null ? <>
            {!hidden() && <span className="cap-bar" aria-hidden="true"><span style={{ transform: `scaleX(${p.cap ? Math.min(1, p.spent / p.cap) : p.spent ? 1 : 0})` }} /></span>}
            <span className={"meta" + (over ? " over" : "")}>{over ? "Pasa del tope de " : "Tope "}{eur(p.cap)}</span>
          </> : <span className="meta">{p.count === 0 ? "Vacío" : p.count === 1 ? "Un pago" : `${p.count} pagos`}</span>}
        </span>
      </>
    );
  };
  const payments = open && data ? data.payments.filter(p => (p.category ?? "sin") === open) : [];
  return (
    <>
      <div className="title">
        {open ? <div className="back"><button className="icon-btn" aria-label="Volver a los bolsillos" onClick={e => { if (e.detail === 0) location.hash = "#/bolsillos"; else go("#/bolsillos"); }}><Icon of="left" /></button><h1 tabIndex={-1}>{NAME[open === "sin" ? "none" : open]}</h1></div> : <h1 tabIndex={-1}>Bolsillos</h1>}
        <MonthPicker month={month} setMonth={setMonth} />
      </div>
      {error && <Failure text={error} retry={reload} />}
      {!data ? !error && <Loading /> : <div className={stale ? "stale" : ""}>
        {open ? (
          <div className="pocket-detail">
            <div className={`pocket big c-${pocket(open).key}`}>{card(open)}</div>
            {payments.length ? <ul className="rows">{payments.map(p => <Row key={p.id} p={p} date onOpen={p => setOpen({ mode: "view", p })} />)}</ul>
              : <Empty art={<Art of={pocket(open).key} />} title={`Sin pagos en ${monthName(month)}`} />}
          </div>
        ) : (
          <ul className="pockets">{ids.map((id, i) => <li key={id} style={{ "--n": i } as React.CSSProperties}>
            <a className={`pocket c-${pocket(id).key}`} href={`#/bolsillos/${id}`} onClick={e => { if (e.metaKey || e.ctrlKey || e.detail === 0) return; e.preventDefault(); go(`#/bolsillos/${id}`); }}>{card(id)}</a>
          </li>)}</ul>
        )}
      </div>}
    </>
  );
}
