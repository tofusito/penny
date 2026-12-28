import { useEffect, useState } from "react";
import { api } from "../api";
import { Art, Icon } from "../art";
import type { Category, NetWorth, Payment, Settings } from "../contract";
import { CATEGORIES, dayTitle, monthTitle, NAME, shiftMonth, today } from "../format";
import { Empty, Failure, Loading, useLoad, type Ctx } from "../ui";
import { accountOfMethod, BankOptions } from "./paymentMethods";
import { Row, type Opened } from "./payments";

type Page = { items: Payment[]; next: string | null };

async function readHistory(
  query: string,
  method: string,
  month: string,
  narrow: boolean,
  before: string | null = null,
) {
  const account = accountOfMethod(method);
  const movements =
    account === null ? null : await api<Payment[]>("GET", `/accounts/${account}/movements?month=${month}`);
  if (movements && (!narrow || !movements.length)) return { items: movements, next: null };
  const ids = movements && new Set(movements.map(p => p.id));
  let next = before;
  for (;;) {
    const suffix = next ? `&before=${encodeURIComponent(next)}` : "";
    const page = await api<Page>("GET", `/payments?${query}${suffix}`);
    const items = ids
      ? page.items.filter(p => ids.has(p.id))
      : method
        ? page.items.filter(p => p.card_last4 === method)
        : page.items;
    next = page.next;
    if (items.length || !next) return { items, next };
  }
}

export function History({ ctx, search, setOpen }: { ctx: Ctx; search: string; setOpen: (o: Opened) => void }) {
  const [text, setText] = useState(search);
  const [q, setQ] = useState(search);
  const [month, setMonth] = useState("");
  const [category, setCategory] = useState<Category | "">("");
  const [came, setCame] = useState(false);
  const [method, setMethod] = useState("");
  const settings = useLoad(ctx, "settings", () => api<Settings>("GET", "/settings"));
  const worth = useLoad(ctx, "bank-accounts", () => api<NetWorth>("GET", "/networth?days=1"));
  const account = accountOfMethod(method);
  const current = today().slice(0, 7);
  const chosenMonth = month || (account !== null ? current : "");
  useEffect(() => {
    const t = setTimeout(() => setQ(text.trim()), 250);
    return () => clearTimeout(t);
  }, [text]);
  const query = `q=${encodeURIComponent(q)}&month=${chosenMonth}&category=${category}&flow=${came ? "in" : ""}`;
  const key = `${query}|${method}`;
  const narrow = Boolean(q || category || came);
  const first = useLoad(ctx, key, () => readHistory(query, method, chosenMonth, narrow));
  const [more, setMore] = useState<{
    key: string;
    items: Payment[];
    next: string | null;
    busy?: boolean;
    error?: string;
  } | null>(null);
  // eslint-disable-next-line react-hooks/set-state-in-effect -- fresh first page drops the extra pages
  useEffect(() => setMore(null), [first.data]);
  const extra = more?.key === key ? more : null;
  const items = first.stale ? [] : [...(first.data?.items ?? []), ...(extra?.items ?? [])];
  const next = first.stale ? null : extra ? extra.next : (first.data?.next ?? null);
  const loadMore = async () => {
    if (!next || extra?.busy) return;
    const have = extra?.items ?? [];
    const loading = { key, items: have, next, busy: true };
    setMore(loading);
    try {
      const page = await readHistory(query, method, chosenMonth, narrow, next);
      setMore(m => (m === loading ? { key, items: [...have, ...page.items], next: page.next } : m));
    } catch (e) {
      const error = ctx.fail(e);
      setMore(m => (m === loading ? { key, items: have, next, error } : m));
    }
  };
  const days = new Map<string, Payment[]>();
  for (const p of items) {
    const d = p.occurred_at.slice(0, 10);
    days.set(d, [...(days.get(d) ?? []), p]);
  }
  const months = Array.from({ length: 24 }, (_, i) => shiftMonth(current, -i));
  const filtered = q || month || category || came || method;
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
        <select aria-label="Mes" value={chosenMonth} onChange={e => setMonth(e.target.value)}>
          {account === null && <option value="">Meses</option>}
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
        <select aria-label="Método de pago" value={method} onChange={e => setMethod(e.target.value)}>
          <option value="">Cualquier método</option>
          {settings.data?.cards.map(c => (
            <option key={c.last4} value={c.last4}>
              {c.name}, {c.last4}
              {c.archived ? " (caducada)" : ""}
            </option>
          ))}
          <BankOptions accounts={(worth.data?.accounts ?? []).filter(a => a.money)} keep={account} />
        </select>
        <div className="seg" role="group" aria-label="Qué pagos ver">
          {[false, true].map(v => (
            <button key={String(v)} aria-pressed={came === v} onClick={() => setCame(v)}>
              {v ? "Lo que ha entrado" : "Todo"}
            </button>
          ))}
        </div>
      </div>
      {settings.error && <Failure text={settings.error} retry={settings.reload} />}
      {worth.error && <Failure text={worth.error} retry={worth.reload} />}
      {first.error && <Failure text={first.error} retry={first.reload} />}
      {!first.data || first.stale ? (
        !first.error && <Loading />
      ) : (
        <div className="month">
          {!items.length && (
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
                    setMethod("");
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
          {extra?.error && (
            <p className="form-error" role="alert">
              {extra.error}
            </p>
          )}
          {next && (
            <button className="btn more" aria-disabled={extra?.busy} onClick={loadMore}>
              {extra?.busy ? "Cargando" : "Ver pagos anteriores"}
            </button>
          )}
        </div>
      )}
    </>
  );
}
