import { useEffect, useState } from "react";
import { api } from "../api";
import { Art, Icon } from "../art";
import type { Category, HistoryMonth, Payment } from "../contract";
import { CATEGORIES, cap, dayTitle, eur, hidden, monthName, monthTitle, NAME } from "../format";
import { Empty, Failure, Loading, useLoad, type Ctx } from "../ui";
import { Row, type Opened } from "./payments";

type Page = { items: Payment[]; next: string | null };

export function History({ ctx, setOpen }: { ctx: Ctx; setOpen: (o: Opened) => void }) {
  const [text, setText] = useState("");
  const [q, setQ] = useState("");
  const [month, setMonth] = useState("");
  const [category, setCategory] = useState<Category | "">("");
  useEffect(() => { const t = setTimeout(() => setQ(text.trim()), 250); return () => clearTimeout(t); }, [text]);
  const query = `q=${encodeURIComponent(q)}&month=${month}&category=${category}`;
  const months = useLoad(ctx, "history", () => api<HistoryMonth[]>("GET", "/history?months=12"));
  const first = useLoad(ctx, query, () => api<Page>("GET", `/payments?${query}`));
  const [more, setMore] = useState<{ query: string; items: Payment[]; next: string | null; busy?: boolean; error?: string } | null>(null);
  useEffect(() => setMore(null), [first.data]);
  const items = [...(first.data?.items ?? []), ...(more?.items ?? [])];
  const next = more ? more.next : first.data?.next ?? null;
  const loadMore = async () => {
    if (!next || more?.busy) return;
    const have = more?.items ?? [];
    setMore({ query, items: have, next, busy: true });
    try {
      const page = await api<Page>("GET", `/payments?${query}&before=${encodeURIComponent(next)}`);
      setMore(m => (m?.query === query ? { query, items: [...have, ...page.items], next: page.next } : m));
    } catch (e) { const error = ctx.fail(e); setMore(m => (m?.query === query ? { query, items: have, next, error } : m)); }
  };
  const days = new Map<string, Payment[]>();
  for (const p of items) { const d = p.occurred_at.slice(0, 10); days.set(d, [...(days.get(d) ?? []), p]); }
  const filtered = q || month || category;
  return (
    <>
      <div className="title"><h1 tabIndex={-1}>Historial</h1><button className="btn pri wide-only" onClick={() => setOpen({ mode: "new" })}>Añadir pago</button></div>
      <div className="history">
        <aside aria-label="Comparación entre meses">
          {months.error ? <Failure text={months.error} retry={months.reload} /> : months.data && <Compare months={months.data} month={month} setMonth={setMonth} />}
        </aside>
        <div>
          <div className="filters" role="search">
            <label className="search"><span className="sr">Buscar por comercio o nota</span><Icon of="search" /><input type="search" placeholder="Buscar comercio o nota" value={text} onChange={e => setText(e.target.value)} /></label>
            <select aria-label="Mes" value={month} onChange={e => setMonth(e.target.value)}><option value="">Todos los meses</option>{[...(months.data ?? [])].reverse().map(m => <option key={m.month} value={m.month}>{monthTitle(m.month)}</option>)}</select>
            <select aria-label="Categoría" value={category} onChange={e => setCategory(e.target.value as Category | "")}><option value="">Categorías</option>{CATEGORIES.map(c => <option key={c} value={c}>{NAME[c]}</option>)}</select>
          </div>
          {first.error && <Failure text={first.error} retry={first.reload} />}
          {!first.data ? !first.error && <Loading /> : <div className={first.stale ? "stale" : ""} aria-busy={first.stale}>
            {!items.length && !first.stale && <Empty art={<Art of="none" />} title={filtered ? "Nada coincide" : "Aún no hay pagos"}>
              {filtered ? <button className="btn" onClick={() => { setText(""); setQ(""); setMonth(""); setCategory(""); }}>Quitar filtros</button>
                : <button className="btn pri" onClick={() => setOpen({ mode: "new" })}>Añadir un pago</button>}
            </Empty>}
            {[...days].map(([d, list]) => <section key={d} className="day"><h2>{dayTitle(d)}</h2><ul className="rows">{list.map(p => <Row key={p.id} p={p} onOpen={p => setOpen({ mode: "view", p })} />)}</ul></section>)}
            {more?.error && <p className="form-error" role="alert">{more.error}</p>}
            {next && <button className="btn more" aria-disabled={more?.busy} onClick={loadMore}>{more?.busy ? "Cargando" : "Ver pagos anteriores"}</button>}
          </div>}
        </div>
      </div>
    </>
  );
}

/** Spending month by month against each month's allowance. Picking one filters the list and compares it with the one before. */
function Compare({ months, month, setMonth }: { months: HistoryMonth[]; month: string; setMonth: (m: string) => void }) {
  const shown = months.slice(-6);
  const max = Math.max(1, ...shown.flatMap(m => [m.spent_cents, m.allowance_cents ?? 0]));
  const at = month ? months.findIndex(m => m.month === month) : months.length - 1;
  const now = months[at], before = months[at - 1];
  if (!now || months.every(m => !m.spent_cents)) return null;
  const keys = [...CATEGORIES, "none" as const].filter(c => now.by_category[c] || before?.by_category[c]);
  return (
    <div className="compare">
      <h2>Mes a mes</h2>
      <div className="columns" role="group" aria-label="Elegir mes">
        {shown.map(m => (
          <button key={m.month} aria-pressed={month === m.month} onClick={() => setMonth(month === m.month ? "" : m.month)}
            aria-label={`${monthTitle(m.month)}: gastado ${eur(m.spent_cents)}${m.allowance_cents !== null ? `, paga ${eur(m.allowance_cents)}` : ""}`}>
            <span className="column">
              {!hidden() && <><span className={"fill" + (m.allowance_cents !== null && m.spent_cents > m.allowance_cents ? " over" : "")} style={{ height: `${(Math.max(0, m.spent_cents) / max) * 100}%` }} />
              {m.allowance_cents !== null && <span className="goal" style={{ bottom: `${(Math.max(0, m.allowance_cents) / max) * 100}%` }} />}</>}
            </span>
            <span>{monthName(m.month).slice(0, 3)}</span>
          </button>
        ))}
      </div>
      <p className="meta">{hidden() ? "Gráfico oculto." : "La raya marca la paga de cada mes."}</p>
      {before && <div className="table-scroll" tabIndex={0} role="region" aria-label="Tabla de gasto por categoría"><table>
        <caption className="sr">Gasto por categoría</caption>
        <thead><tr><th><span className="sr">Categoría</span></th><th>{cap(monthName(before.month))}</th><th>{cap(monthName(now.month))}</th></tr></thead>
        <tbody>
          {keys.map(c => <tr key={c}><th>{NAME[c]}</th><td>{eur(before.by_category[c] ?? 0)}</td><td>{eur(now.by_category[c] ?? 0)}</td></tr>)}
          <tr className="total"><th>Total</th><td>{eur(before.spent_cents)}</td><td>{eur(now.spent_cents)}</td></tr>
        </tbody>
      </table></div>}
    </div>
  );
}
