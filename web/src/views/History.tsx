import { useEffect, useState } from "react";
import { api } from "../api";
import { Art, Icon } from "../art";
import type { Category, Payment } from "../contract";
import { CATEGORIES, dayTitle, monthTitle, NAME, shiftMonth, today } from "../format";
import { Empty, Failure, Loading, useLoad, type Ctx } from "../ui";
import { Row, type Opened } from "./payments";

type Page = { items: Payment[]; next: string | null };

export function History({ ctx, search, setOpen }: { ctx: Ctx; search: string; setOpen: (o: Opened) => void }) {
  const [text, setText] = useState(search);
  const [q, setQ] = useState(search);
  const [month, setMonth] = useState("");
  const [category, setCategory] = useState<Category | "">("");
  const [came, setCame] = useState(false);
  useEffect(() => {
    const t = setTimeout(() => setQ(text.trim()), 250);
    return () => clearTimeout(t);
  }, [text]);
  const query = `q=${encodeURIComponent(q)}&month=${month}&category=${category}&flow=${came ? "in" : ""}`;
  const first = useLoad(ctx, query, () => api<Page>("GET", `/payments?${query}`));
  const [more, setMore] = useState<{
    query: string;
    items: Payment[];
    next: string | null;
    busy?: boolean;
    error?: string;
  } | null>(null);
  // eslint-disable-next-line react-hooks/set-state-in-effect -- fresh first page drops the extra pages
  useEffect(() => setMore(null), [first.data]);
  const items = [...(first.data?.items ?? []), ...(more?.items ?? [])];
  const next = more ? more.next : (first.data?.next ?? null);
  const loadMore = async () => {
    if (!next || more?.busy) return;
    const have = more?.items ?? [];
    setMore({ query, items: have, next, busy: true });
    try {
      const page = await api<Page>("GET", `/payments?${query}&before=${encodeURIComponent(next)}`);
      setMore(m => (m?.query === query ? { query, items: [...have, ...page.items], next: page.next } : m));
    } catch (e) {
      const error = ctx.fail(e);
      setMore(m => (m?.query === query ? { query, items: have, next, error } : m));
    }
  };
  const days = new Map<string, Payment[]>();
  for (const p of items) {
    const d = p.occurred_at.slice(0, 10);
    days.set(d, [...(days.get(d) ?? []), p]);
  }
  const months = Array.from({ length: 24 }, (_, i) => shiftMonth(today().slice(0, 7), -i));
  const filtered = q || month || category || came;
  return (
    <>
      <div className="filters" role="search">
        <label className="search">
          <span className="sr">Buscar por comercio o nota</span>
          <Icon of="search" />
          <input
            type="search"
            placeholder="Buscar comercio o nota"
            value={text}
            onChange={e => setText(e.target.value)}
          />
        </label>
        <select aria-label="Mes" value={month} onChange={e => setMonth(e.target.value)}>
          <option value="">Meses</option>
          {months.map(m => (
            <option key={m} value={m}>
              {monthTitle(m)}
            </option>
          ))}
        </select>
        <select aria-label="Categoría" value={category} onChange={e => setCategory(e.target.value as Category | "")}>
          <option value="">Categorías</option>
          {CATEGORIES.map(c => (
            <option key={c} value={c}>
              {NAME[c]}
            </option>
          ))}
        </select>
        <div className="seg" role="group" aria-label="Qué pagos ver">
          {[false, true].map(v => (
            <button key={String(v)} aria-pressed={came === v} onClick={() => setCame(v)}>
              {v ? "Lo que ha entrado" : "Todo"}
            </button>
          ))}
        </div>
      </div>
      {first.error && <Failure text={first.error} retry={first.reload} />}
      {!first.data ? (
        !first.error && <Loading />
      ) : (
        <div className={"month" + (first.stale ? " stale" : "")} aria-busy={first.stale}>
          {!items.length && !first.stale && (
            <Empty art={<Art of="none" />} title={filtered ? "Nada coincide" : "Aún no hay pagos"}>
              {filtered ? (
                <button
                  className="btn"
                  onClick={() => {
                    setText("");
                    setQ("");
                    setMonth("");
                    setCategory("");
                    setCame(false);
                  }}
                >
                  Quitar filtros
                </button>
              ) : (
                <button className="btn pri" onClick={() => setOpen({ mode: "new" })}>
                  Añadir un pago
                </button>
              )}
            </Empty>
          )}
          {[...days].map(([d, list]) => (
            <section key={d} className="day">
              <h2>{dayTitle(d)}</h2>
              <ul className="rows">
                {list.map(p => (
                  <Row key={p.id} p={p} onOpen={p => setOpen({ mode: "view", p })} />
                ))}
              </ul>
            </section>
          ))}
          {more?.error && (
            <p className="form-error" role="alert">
              {more.error}
            </p>
          )}
          {next && (
            <button className="btn more" aria-disabled={more?.busy} onClick={loadMore}>
              {more?.busy ? "Cargando" : "Ver pagos anteriores"}
            </button>
          )}
        </div>
      )}
    </>
  );
}
