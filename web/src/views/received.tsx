import { useEffect, useId, useState } from "react";
import { api } from "../api";
import { Art, Icon } from "../art";
import type { NetWorth, Payment } from "../contract";
import { dayTitle, eur, look, merchantName } from "../format";
import { Failure, useLoad, type Ctx } from "../ui";

type Page = { items: Payment[]; next: string | null };
export type Paid = Payment["purchase"];
const line = (p: { occurred_at: string; eur_cents: number | null }) =>
  `${dayTitle(p.occurred_at)}, ${eur(p.eur_cents ?? 0)}`;

/** Finds the purchase somebody pays back: only those that still have room for the amount, newest first. `keep`: the one it already has. */
export function PurchasePicker({
  ctx,
  cents,
  chosen,
  keep,
  shut,
  onPick,
}: {
  ctx: Ctx;
  cents: number | null;
  chosen: Paid;
  keep?: number;
  shut?: boolean;
  onPick: (p: Paid) => void;
}) {
  const [text, setText] = useState("");
  const [q, setQ] = useState("");
  const label = useId();
  useEffect(() => {
    const t = setTimeout(() => setQ(text.trim()), 250);
    return () => clearTimeout(t);
  }, [text]);
  const { data, error, reload } = useLoad(ctx, `purchases-${q}`, () =>
    api<Page>("GET", `/payments?flow=out&q=${encodeURIComponent(q)}`),
  );
  if (chosen)
    return (
      <div className="chosen">
        <span className="row-main">
          <b>{merchantName(chosen)}</b>
          <span className="meta">{line(chosen)}</span>
        </span>
        <button type="button" className="btn" onClick={() => onPick(null)}>
          Cambiar
        </button>
      </div>
    );
  const fit =
    data?.items.filter(
      p => p.eur_cents !== null && (p.id === keep || p.eur_cents - p.back_cents >= Math.max(1, cents ?? 0)),
    ) ?? [];
  return (
    <div className="finder" role="group" aria-labelledby={label}>
      <span id={label} className="finder-label">
        ¿Qué compra te pagan?
      </span>
      <div className="search">
        <Icon of="search" />
        <input
          type="search"
          aria-label="Buscar la compra"
          placeholder="Buscar comercio"
          autoComplete="off"
          value={text}
          onChange={e => setText(e.target.value)}
          onKeyDown={e => {
            if (e.key === "Enter") e.preventDefault();
          }}
        />
      </div>
      {error && <Failure text={error} retry={reload} />}
      {data &&
        (fit.length ? (
          <ul className="rows">
            {fit.slice(0, 5).map(p => (
              <li key={p.id}>
                <button type="button" className="row" aria-disabled={shut} onClick={() => !shut && onPick(p)}>
                  <span className={`chip c-${look(p)}`}>
                    <Art of={look(p)} />
                  </span>
                  <span className="row-main">
                    <b>{merchantName(p)}</b>
                    <span className="meta">{dayTitle(p.occurred_at)}</span>
                  </span>
                  <span className="row-money">
                    <b>{eur(p.eur_cents!)}</b>
                  </span>
                </button>
              </li>
            ))}
          </ul>
        ) : (
          <p className="meta" role="status">
            {q ? "Ninguna compra coincide." : "No hay compras de ese importe o más."}
          </p>
        ))}
    </div>
  );
}

/** The account the money went into. Its estimated balance rises with it. */
export function AccountField({ ctx, value, outgoing = false }: { ctx: Ctx; value: number | null; outgoing?: boolean }) {
  const { data } = useLoad(ctx, "accounts", () => api<NetWorth>("GET", "/networth?days=1"));
  const [id, setId] = useState(value === null ? "" : String(value));
  const open = data?.accounts.filter(a => a.money && (!a.closed || a.id === value)) ?? [];
  if (!open.length && value === null) return null;
  return (
    <label>
      {outgoing ? "Cuenta del cargo (opcional)" : "¿En qué cuenta ha entrado? (opcional)"}
      <select name="account" value={id} onChange={e => setId(e.target.value)}>
        <option value="">{outgoing ? "Ninguna, efectivo" : "Sin decir"}</option>
        {!data && value !== null && <option value={value}>Cargando</option>}
        {open.map(a => (
          <option key={a.id} value={a.id}>
            {a.name}
          </option>
        ))}
      </select>
      <span className="meta">
        {outgoing
          ? "El cargo se descuenta de esta cuenta en Ahorro."
          : "Su saldo en Ahorro sube solo. Si ya lo habías puesto al día con este dinero, déjalo sin decir."}
      </span>
    </label>
  );
}

export function AccountName({ ctx, id }: { ctx: Ctx; id: number }) {
  const { data } = useLoad(ctx, "accounts", () => api<NetWorth>("GET", "/networth?days=1"));
  return <>{data?.accounts.find(a => a.id === id)?.name ?? "…"}</>;
}
