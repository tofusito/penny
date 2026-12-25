/* Money between two of their accounts: neither spending nor income. */
import { useRef, useState } from "react";
import { api, ApiError } from "../api";
import { Icon } from "../art";
import type { Account, Transfer, TransferNew } from "../contract";
import { cents, eur, shortDate, today } from "../format";
import { Sheet } from "../layers";
import { Form, useOnce, type Ctx } from "../ui";

/** One per form, so that a retry is the same transfer. `randomUUID` needs HTTPS, and a home server may lack it. */
const newKey = () => [...crypto.getRandomValues(new Uint8Array(16))].map(b => b.toString(16).padStart(2, "0")).join("");

function TransferSheet({ ctx, open, onClose }: { ctx: Ctx; open: Account[]; onClose: () => void }) {
  const [key] = useState(newKey);
  const first = open.find(a => a.group === "daily") ?? open[0];
  const [from, setFrom] = useState(first.id);
  const [to, setTo] = useState(
    (open.find(a => a.group === "savings" && a !== first) ?? open.find(a => a !== first)!).id,
  );
  const [day, setDay] = useState(today());
  const options = open.map(a => (
    <option key={a.id} value={a.id}>
      {a.name}
    </option>
  ));
  return (
    <Sheet title="Pasar dinero" onClose={onClose}>
      <Form
        ctx={ctx}
        submit="Pasar dinero"
        onSubmit={async f => {
          const amount = cents(String(f.get("cents") ?? ""));
          if (!amount) throw new Error("Escribe cuánto pasas, por ejemplo 200,00");
          if (day > today()) throw new Error("La fecha no puede ser futura");
          const body: TransferNew = {
            key,
            from_account_id: from,
            to_account_id: to,
            cents: amount,
            on: !day || day === today() ? null : day,
          };
          try {
            await api("POST", "/transfers", body);
          } catch (e) {
            if (!(e instanceof ApiError) || e.status !== 409) throw e;
            ctx.changed();
            throw new Error(
              "Este traspaso ya se había apuntado con otros datos. Cierra y míralo en Últimos traspasos.",
              { cause: e },
            );
          }
          onClose();
          ctx.changed({ text: "Dinero pasado" });
        }}
      >
        <label>
          Cuánto, en euros
          <input name="cents" inputMode="decimal" autoComplete="off" placeholder="0,00" className="huge" />
        </label>
        <label>
          Desde
          <select
            value={from}
            onChange={e => {
              // Never twice the same: picking the other side's account swaps them.
              if (+e.target.value === to) setTo(from);
              setFrom(+e.target.value);
            }}
          >
            {options}
          </select>
        </label>
        <label>
          A
          <select
            value={to}
            onChange={e => {
              if (+e.target.value === from) setFrom(to);
              setTo(+e.target.value);
            }}
          >
            {options}
          </select>
        </label>
        <label>
          Fecha
          <input type="date" value={day} max={today()} onChange={e => setDay(e.target.value)} />
        </label>
        <p className="meta">No cuenta como gasto ni como ingreso.</p>
      </Form>
    </Sheet>
  );
}

/** The button that opens the form, and the last transfers with their way out. */
export function Transfers({
  ctx,
  accounts,
  transfers,
  children,
}: {
  ctx: Ctx;
  accounts: Account[];
  transfers: Transfer[];
  /** What goes between the button and the list: the accounts themselves. */
  children: React.ReactNode;
}) {
  const [adding, setAdding] = useState(false);
  const [busy, once] = useOnce();
  const button = useRef<HTMLButtonElement>(null),
    title = useRef<HTMLHeadingElement>(null);
  const open = accounts.filter(a => a.money && !a.closed);
  const name = (id: number) => accounts.find(a => a.id === id)?.name ?? "otra cuenta";
  const remove = (t: Transfer) =>
    void once(async () => {
      try {
        await api("DELETE", `/transfers/${t.id}`);
      } catch (e) {
        return ctx.say({ text: ctx.fail(e), bad: true });
      }
      (transfers.length > 1 ? title.current : button.current)?.focus({ preventScroll: true });
      ctx.changed({ text: "Traspaso borrado", undo: () => api("POST", `/transfers/${t.id}/restore`) });
    });
  const rows = (of: Transfer[]) => (
    <ul className="rows">
      {of.map(t => (
        <li key={t.id} className="transfer">
          <span className="row-main">
            <b>A {name(t.to_account_id)}</b>
            <span className="meta">
              {shortDate(t.at)} · desde {name(t.from_account_id)}
            </span>
          </span>
          <b className="transfer-money">{eur(t.cents)}</b>
          <button
            type="button"
            className="icon-btn"
            aria-label={`Borrar el traspaso a ${name(t.to_account_id)} del ${shortDate(t.at)}`}
            aria-disabled={busy}
            onClick={() => remove(t)}
          >
            <Icon of="close" />
          </button>
        </li>
      ))}
    </ul>
  );
  return (
    <>
      {open.length > 1 && (
        <button type="button" ref={button} className="btn move" onClick={() => setAdding(true)}>
          <Icon of="move" />
          Pasar dinero
        </button>
      )}
      {children}
      {transfers.length > 0 && (
        <section className="block" aria-labelledby="transfers">
          <h2 id="transfers" tabIndex={-1} ref={title}>
            Últimos traspasos
          </h2>
          {rows(transfers.slice(0, 4))}
          {transfers.length > 4 && (
            <details className="older">
              <summary>Ver {transfers.length - 4} más</summary>
              {rows(transfers.slice(4))}
            </details>
          )}
        </section>
      )}
      {adding && open.length > 1 && <TransferSheet ctx={ctx} open={open} onClose={() => setAdding(false)} />}
    </>
  );
}
