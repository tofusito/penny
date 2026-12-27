import { Art } from "../art";
import type { Category, Month } from "../contract";
import { CATEGORIES, eur, hidden, monthName, NAME } from "../format";
import { Sheet } from "../layers";
import { Empty } from "../ui";
import { Bubbles, href, isOver, usedOf, type Item } from "./Bubbles";
import { countOf, DiningSubtotal } from "./MonthView";
import { Row, type Opened } from "./payments";

export type PocketId = Category | "sin";
const ids: PocketId[] = [...CATEGORIES, "sin"];
export const asPocket = (sub: string | null) => ids.find(x => x === sub) ?? null;
const pocketOf = (m: Month, id: PocketId): Item => {
  const category = id === "sin" ? null : id,
    p = m.pockets.find(x => x.category === category);
  return {
    id,
    key: category ?? "none",
    spent: p?.spent_cents ?? 0,
    cap: p?.cap_cents ?? (category ? (m.plan.caps[category] ?? null) : null),
    count: p?.count ?? 0,
  };
};

export function Pockets({ m }: { m: Month }) {
  // Only what has something in it takes room; the rest waits folded below.
  const all = ids.map(id => pocketOf(m, id));
  const used = all.filter(i => i.count > 0 || i.spent !== 0);
  if (!hidden()) used.sort((a, b) => b.spent - a.spent);
  const unused = all.filter(i => !used.includes(i) && i.id !== "sin"),
    over = used.filter(isOver);
  return (
    <>
      {over.length > 0 && (
        <p className="over-note">
          {over.map(i => (
            <a key={i.id} href={href(i)}>
              <b>{NAME[i.key]}</b> pasa del tope de {eur(i.cap!)}
            </a>
          ))}
        </p>
      )}
      {used.length ? (
        <Bubbles items={used} />
      ) : (
        <Empty art={<Art of="none" />} title={`Sin gastos en ${monthName(m.month)}`} />
      )}
      <DiningSubtotal categories={m.pockets} />
      {unused.length > 0 && (
        <details className="unused" open={!used.length}>
          <summary>{unused.length === 1 ? "Una categoría sin gasto" : `${unused.length} categorías sin gasto`}</summary>
          <ul>
            {unused.map(i => (
              <li key={i.id}>
                <a href={href(i)}>
                  <span className={`chip c-${i.key}`}>
                    <Art of={i.key} />
                  </span>
                  <span>
                    {NAME[i.key]}
                    {i.cap !== null && <span className="meta">Tope {eur(i.cap)}</span>}
                  </span>
                </a>
              </li>
            ))}
          </ul>
        </details>
      )}
    </>
  );
}

/** One category, opened out of its row or its bubble. */
export function PocketSheet({
  id,
  m,
  onClose,
  setOpen,
}: {
  id: PocketId;
  m: Month;
  onClose: () => void;
  setOpen: (o: Opened) => void;
}) {
  const p = pocketOf(m, id),
    over = isOver(p),
    of = m.payments.filter(x => (x.category ?? "sin") === id);
  return (
    <Sheet
      lift
      tall
      title={`${NAME[p.key]}, ${hidden() ? "cifra oculta" : eur(p.spent)}`}
      onClose={onClose}
      head={
        <span className="head-line">
          <span className="head-row">
            <span className={`chip c-${p.key}`}>
              <Art of={p.key} />
            </span>
            <span className="row-main">
              <b>{NAME[p.key]}</b>
              <span className="meta">
                {countOf(p.count)} en {monthName(m.month)}
              </span>
            </span>
            <span className="big-money">{eur(p.spent)}</span>
          </span>
          {p.cap !== null && !hidden() && (
            <span className="spend-bar" aria-hidden="true">
              <span className={over ? "over" : ""} style={{ transform: `scaleX(${usedOf(p.spent, p.cap)})` }} />
            </span>
          )}
        </span>
      }
    >
      {p.cap !== null ? (
        <p className={"meta" + (over ? " over" : "")}>
          {over ? `Pasa del tope de ${eur(p.cap)}` : `Tope de ${eur(p.cap)} al mes`}
        </p>
      ) : (
        id !== "sin" && (
          <p className="meta">
            Sin tope. <a href="#/ajustes">Ponle uno en Ajustes</a>
          </p>
        )
      )}
      {of.length ? (
        <ul className="rows">
          {of.map(p => (
            <Row key={p.id} p={p} date onOpen={p => setOpen({ mode: "view", p })} />
          ))}
        </ul>
      ) : (
        <Empty art={<Art of={p.key} />} title={`Sin pagos en ${monthName(m.month)}`} />
      )}
    </Sheet>
  );
}
