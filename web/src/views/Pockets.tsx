import { flushSync } from "react-dom";
import { api } from "../api";
import { Art, Icon } from "../art";
import type { Category, Month } from "../contract";
import { CATEGORIES, eur, hidden, monthName, NAME } from "../format";
import { Empty, Failure, Loading, useLoad, type Ctx } from "../ui";
import { MonthPicker } from "./MonthView";
import { Bubbles, href, isOver, usedOf, type Item } from "./Bubbles";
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
    const p = pocket(id), over = isOver(p);
    return (
      <>
        <span className="pocket-art" style={{ viewTransitionName: "art-" + id }}><Art of={p.key} /></span>
        <span className="pocket-front">
          <span className="pocket-name">{NAME[p.key]}</span>
          <b style={{ "--len": eur(p.spent).length } as React.CSSProperties}>{eur(p.spent)}</b>
          {p.cap !== null ? <>
            {!hidden() && <span className="cap-bar" aria-hidden="true"><span style={{ transform: `scaleX(${usedOf(p.spent, p.cap)})` }} /></span>}
            <span className={"meta" + (over ? " over" : "")}>{over ? "Pasa del tope de " : "Tope "}{eur(p.cap)}</span>
          </> : <span className="meta">{p.count === 0 ? "Vacío" : p.count === 1 ? "Un pago" : `${p.count} pagos`}</span>}
        </span>
      </>
    );
  };
  const payments = open && data ? data.payments.filter(p => (p.category ?? "sin") === open) : [];
  // Only what has something in it takes room; the rest waits folded below.
  const all: Item[] = ids.map(id => ({ id, ...pocket(id) }));
  const used = all.filter(i => i.count > 0 || i.spent !== 0);
  if (!hidden()) used.sort((a, b) => b.spent - a.spent);
  const unused = all.filter(i => !used.includes(i) && i.id !== "sin");
  const over = used.filter(isOver);
  const pick = (e: React.MouseEvent, id: PocketId) => { if (e.metaKey || e.ctrlKey || e.detail === 0) return; e.preventDefault(); go(`#/bolsillos/${id}`); };
  return (
    <>
      <div className="title">
        {open ? <div className="back"><button className="icon-btn" aria-label="Volver a las categorías" onClick={e => { if (e.detail === 0) location.hash = "#/bolsillos"; else go("#/bolsillos"); }}><Icon of="left" /></button><h1 tabIndex={-1}>{NAME[open === "sin" ? "none" : open]}</h1></div> : <h1 tabIndex={-1}>Categorías</h1>}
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
          <div className="overview">
            {over.length > 0 && <p className="over-note">{over.map(i => <a key={i.id} href={href(i)}><b>{NAME[i.key]}</b> pasa del tope de {eur(i.cap!)}</a>)}</p>}
            {used.length ? <Bubbles items={used} open={pick} />
              : <Empty art={<Art of="none" />} title={`Sin gastos en ${monthName(month)}`} />}
            {unused.length > 0 && <details className="unused" open={!used.length}>
              <summary>{unused.length === 1 ? "Una categoría sin gasto" : `${unused.length} categorías sin gasto`}</summary>
              <ul>{unused.map(i => <li key={i.id}><a href={href(i)} onClick={e => pick(e, i.id)}><span className={`chip c-${i.key}`}><Art of={i.key} /></span><span>{NAME[i.key]}{i.cap !== null && <span className="meta">Tope {eur(i.cap)}</span>}</span></a></li>)}</ul>
            </details>}
          </div>
        )}
      </div>}
    </>
  );
}
