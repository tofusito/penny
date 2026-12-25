/* "Ya he cobrado": the pay reaches the accounts when the person says so, and only then. */
import { useEffect, useRef, useState } from "react";
import { api } from "../api";
import { Icon } from "../art";
import type { Account, Payday, PaydayEdit } from "../contract";
import { eur, shortDate, today } from "../format";
import { useOnce, type Ctx } from "../ui";
import { NewAccount } from "./accounts";

type Sent = { id: number; cents: number };

export function PaydayBlock({
  ctx,
  month,
  payday,
  suggested,
  accounts,
  left,
  sent,
  quiet,
  flush,
}: {
  ctx: Ctx;
  month: string;
  payday: Payday | null;
  suggested: number | null;
  /** Every money account, closed ones too: a past payday may name one. */
  accounts: Account[];
  /** What is left for the person. Null while the month cannot be marked: nothing came in, or it lacks euros. */
  left: number | null;
  /** The parts that go to an account of theirs. */
  sent: Sent[];
  /** A past month: there to use, without asking for it. */
  quiet: boolean;
  /** Saves what is pending, and throws when it cannot. */
  flush: () => Promise<void>;
}) {
  const open = accounts.filter(a => !a.closed);
  const [choice, setChoice] = useState<{ account?: number; on?: string }>({});
  const [changing, setChanging] = useState(false);
  const [creating, setCreating] = useState(false);
  const [error, setError] = useState("");
  const [busy, once] = useOnce();
  /** Where the keyboard goes once the block has turned into the other one. */
  const next = useRef<"done" | "mark" | null>(null);
  const done = useRef<HTMLParagraphElement>(null),
    mark = useRef<HTMLButtonElement>(null);
  const [fresh, setFresh] = useState(false);
  const at = payday?.at.slice(0, 10) ?? null;
  useEffect(() => {
    const el = next.current === "done" ? (payday ? done.current : null) : !payday ? mark.current : null;
    if (!next.current || !el) return;
    next.current = null;
    el.focus();
  }, [payday]);

  const account = choice.account ?? payday?.account_id ?? suggested ?? open[0]?.id;
  const day = choice.on || at || today();
  const nameOf = (id: number) => {
    const a = accounts.find(a => a.id === id);
    return a ? a.name + (a.closed ? " (cerrada)" : "") : "otra cuenta";
  };
  const path = `/payroll/${month}/payday`;
  const put = (body: PaydayEdit) => api("PUT", path, body);
  /** The same day again: null when it is today, so that it keeps a time. */
  const again = (p: Payday): PaydayEdit => ({
    account_id: p.account_id,
    on: p.at.length > 10 && p.at.slice(0, 10) === today() ? null : p.at.slice(0, 10),
  });

  const run = (f: () => Promise<void>) =>
    void once(async () => {
      setError("");
      try {
        await f();
      } catch (e) {
        next.current = null;
        setError(ctx.fail(e));
      }
    });

  const save = () =>
    run(async () => {
      try {
        await flush();
      } catch {
        // The page already says that the month is not saved.
        return;
      }
      const before = payday;
      // With the day it already has, or today, the server keeps or takes the time.
      const on = day === (at ?? today()) ? null : day;
      await put({ account_id: account!, on });
      next.current = "done";
      setFresh(!before);
      setChanging(false);
      setChoice({});
      ctx.changed({
        text: before ? "Cobro cambiado" : `Cobro apuntado en ${nameOf(account!)}`,
        undo: () =>
          before ? put(on === null ? { account_id: before.account_id, on: null } : again(before)) : api("DELETE", path),
      });
    });

  const undo = () =>
    run(async () => {
      const before = payday!;
      await api("DELETE", path);
      next.current = "mark";
      setChanging(false);
      setChoice({});
      ctx.changed({ text: "Cobro deshecho", undo: () => put(again(before)) });
    });

  if (!payday && left === null) return null;
  if (!payday && !open.length)
    return (
      <div className="payday">
        <p>
          <b>Falta una cuenta de dinero.</b> Créala para que tu nómina llegue a tus saldos al cobrar.
        </p>
        <button type="button" className="btn pri" onClick={() => setCreating(true)}>
          Crear cuenta
        </button>
        {creating && <NewAccount ctx={ctx} invest={false} onClose={() => setCreating(false)} />}
      </div>
    );

  const totals = new Map<number, number>();
  if (!payday && account !== undefined) {
    if (left! > 0) totals.set(account, left!);
    for (const s of sent) totals.set(s.id, (totals.get(s.id) ?? 0) + s.cents);
  }
  const fields = (
    <div className="pair">
      <label>
        {payday ? "Cuenta" : "Lo que te queda va a"}
        <select value={account} onChange={e => setChoice(c => ({ ...c, account: +e.target.value }))}>
          {accounts
            .filter(a => !a.closed || a.id === account)
            .map(a => (
              <option key={a.id} value={a.id}>
                {nameOf(a.id)}
              </option>
            ))}
        </select>
      </label>
      <label>
        Día
        <input type="date" value={day} max={today()} onChange={e => setChoice(c => ({ ...c, on: e.target.value }))} />
      </label>
    </div>
  );
  const change = (
    <button type="button" className="link" aria-expanded={changing} onClick={() => setChanging(!changing)}>
      Cambiar cuenta o día
    </button>
  );
  const failed = error && (
    <p className="form-error" role="alert">
      {error}
    </p>
  );

  if (payday)
    return (
      <div className={"payday paid" + (fresh ? " fresh" : "")}>
        <p className="paid-line" tabIndex={-1} ref={done}>
          <span className="paid-mark">
            <Icon of="check" />
          </span>
          <span>
            <b>Cobrado</b>
            <span className="meta">
              El {shortDate(payday.at)} · en {nameOf(payday.account_id)}
            </span>
          </span>
        </p>
        <div className="payday-links">
          {change}
          <button type="button" className="link" aria-disabled={busy} onClick={undo}>
            Deshacer cobro
          </button>
        </div>
        {changing && (
          <>
            {fields}
            <button type="button" className="btn pri" aria-disabled={busy} onClick={save}>
              {busy ? "Guardando" : "Guardar cambio"}
            </button>
          </>
        )}
        {failed}
      </div>
    );

  return (
    <div className="payday">
      <ul className="payday-to" aria-label="Al marcarlo llega">
        {[...totals].map(([id, c]) => (
          <li key={id}>
            <span>A {nameOf(id)}</span>
            <b>{eur(c)}</b>
          </li>
        ))}
        {!totals.size && <li>Todo sale de tus cuentas: no sube ningún saldo.</li>}
      </ul>
      <button type="button" ref={mark} className={"btn" + (quiet ? "" : " pri")} aria-disabled={busy} onClick={save}>
        {busy ? "Guardando" : quiet ? "Marcar como cobrado" : "Ya he cobrado"}
      </button>
      <p className="meta">{day === today() ? "Con fecha de hoy" : `Con fecha del ${shortDate(day)}`}</p>
      {change}
      {changing && fields}
      {failed}
    </div>
  );
}
