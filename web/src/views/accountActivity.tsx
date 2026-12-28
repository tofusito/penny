import { useState } from "react";
import { api } from "../api";
import type { Account, DirectDebit, Payment } from "../contract";
import { asText, CATEGORIES, cents, eur, NAME, today } from "../format";
import { Sheet } from "../layers";
import { Failure, Form, Loading, Revealed, useLoad, type Ctx } from "../ui";
import { MonthPicker } from "./MonthView";
import { Row, type Opened } from "./payments";

export function AccountDebits({
  ctx,
  account,
  accounts,
  debits,
  setOpen,
}: {
  ctx: Ctx;
  account: Account;
  accounts: Account[];
  debits: { data?: DirectDebit[]; error: string; reload: () => void };
  setOpen: (o: Opened) => void;
}) {
  const { data, error, reload } = debits;
  const [edit, setEdit] = useState<DirectDebit | "new" | null>(null);
  const items = data?.filter(d => d.account_id === account.id) ?? [];
  const charge = (debit?: DirectDebit) =>
    setOpen({
      mode: "new",
      charge: { account, debit },
    });
  return (
    <details className="account-fold">
      <summary>
        Domiciliaciones
        {data && <span className="account-count">{items.filter(d => d.active).length}</span>}
      </summary>
      <div className="account-fold-body">
        {error && <Failure text={error} retry={reload} />}
        {!data && !error && <Loading />}
        {data &&
          (items.length ? (
            <ul className="list debit-list">
              {items.map(d => (
                <li key={d.id}>
                  <button className="item" onClick={() => setEdit(d)}>
                    <span className="row-main">
                      <b>{d.merchant}</b>
                      <span className="meta">
                        Día {d.day} · {d.cents === null ? "Importe variable" : eur(d.cents)}
                        {d.active ? (d.automatic ? " · Automático" : "") : " · En pausa"}
                      </span>
                    </span>
                  </button>
                  {!account.closed && d.active && !d.automatic && (
                    <button className="btn" aria-label={`Apuntar cargo de ${d.merchant}`} onClick={() => charge(d)}>
                      Apuntar
                    </button>
                  )}
                </li>
              ))}
            </ul>
          ) : (
            <p className="meta">Esta cuenta no tiene domiciliaciones.</p>
          ))}
        {!account.closed && (
          <div className="actions">
            {data && (
              <button className="btn" onClick={() => setEdit("new")}>
                Añadir domiciliación
              </button>
            )}
            <button className="btn" onClick={() => charge()}>
              Apuntar cargo
            </button>
          </div>
        )}
      </div>
      {edit && (
        <DebitForm
          ctx={ctx}
          account={account}
          accounts={accounts}
          debit={edit === "new" ? undefined : edit}
          onClose={() => setEdit(null)}
        />
      )}
    </details>
  );
}

function DebitForm({
  ctx,
  account,
  accounts,
  debit,
  onClose,
}: {
  ctx: Ctx;
  account: Account;
  accounts: Account[];
  debit?: DirectDebit;
  onClose: () => void;
}) {
  const [fixed, setFixed] = useState(debit?.cents != null);
  const [automatic, setAutomatic] = useState(!!debit?.automatic);
  return (
    <Sheet title={debit ? "Editar domiciliación" : "Añadir domiciliación"} onClose={onClose}>
      <Revealed show={ctx.reveal}>
        <Form
          ctx={ctx}
          submit="Guardar domiciliación"
          onSubmit={async f => {
            const merchant = String(f.get("merchant") ?? "").trim();
            if (!merchant) throw new Error("Pon el comercio tal como aparece en el cargo");
            const account_id = Number(f.get("account"));
            const category = CATEGORIES.find(c => c === f.get("category"));
            const day = Number(f.get("day"));
            const amount = fixed ? cents(String(f.get("cents") ?? "")) : null;
            const active = f.has("active");
            if (
              !accounts.some(
                a => a.money && a.id === account_id && (!a.closed || (!active && debit?.account_id === a.id)),
              )
            ) {
              throw new Error("Elige una cuenta abierta");
            }
            if (!category) throw new Error("Elige una categoría");
            if (!Number.isInteger(day) || day < 1 || day > 31) throw new Error("Escribe un día entre el 1 y el 31");
            if (fixed && !amount) throw new Error("Escribe un importe fijo mayor que cero");
            const body: Omit<DirectDebit, "id"> = {
              merchant,
              account_id,
              category,
              day,
              cents: amount,
              automatic: fixed && automatic,
              active,
            };
            await api(debit ? "PUT" : "POST", debit ? `/direct-debits/${debit.id}` : "/direct-debits", body);
            onClose();
            ctx.changed({ text: "Domiciliación guardada" });
          }}
        >
          <label>
            Comercio
            <input name="merchant" maxLength={120} autoComplete="off" defaultValue={debit?.merchant} required />
          </label>
          <label>
            Cuenta bancaria
            <select name="account" defaultValue={debit?.account_id ?? account.id} required>
              {accounts
                .filter(a => a.money && (!a.closed || a.id === debit?.account_id))
                .map(a => (
                  <option key={a.id} value={a.id}>
                    {a.name}
                    {a.closed ? " (cerrada)" : ""}
                  </option>
                ))}
            </select>
          </label>
          <label>
            Categoría
            <select name="category" defaultValue={debit?.category ?? ""} required>
              <option value="" disabled>
                Elige una categoría
              </option>
              {CATEGORIES.map(c => (
                <option key={c} value={c}>
                  {NAME[c]}
                </option>
              ))}
            </select>
          </label>
          <label>
            Día del mes
            <input name="day" type="number" min={1} max={31} step={1} defaultValue={debit?.day} required />
            <span className="meta">Si ese día no existe, se usa el último del mes.</span>
          </label>
          <label>
            Importe
            <select
              value={fixed ? "fixed" : "variable"}
              onChange={e => {
                setFixed(e.target.value === "fixed");
                if (e.target.value === "variable") setAutomatic(false);
              }}
            >
              <option value="variable">Variable, esperar al aviso</option>
              <option value="fixed">Fijo</option>
            </select>
          </label>
          {fixed && (
            <>
              <label>
                Importe fijo en euros
                <input
                  name="cents"
                  inputMode="decimal"
                  autoComplete="off"
                  defaultValue={asText(debit?.cents ?? null)}
                  required
                />
              </label>
              <label className="check">
                <input type="checkbox" checked={automatic} onChange={e => setAutomatic(e.target.checked)} />
                Apuntarlo automáticamente al vencer
              </label>
            </>
          )}
          <label className="check">
            <input type="checkbox" name="active" defaultChecked={debit?.active ?? true} />
            Domiciliación activa
          </label>
        </Form>
      </Revealed>
    </Sheet>
  );
}

export function AccountMovements({ ctx, id, setOpen }: { ctx: Ctx; id: number; setOpen: (o: Opened) => void }) {
  const [expanded, setExpanded] = useState(false);
  return (
    <details className="account-fold" onToggle={e => setExpanded(e.currentTarget.open)}>
      <summary>Movimientos del mes</summary>
      {expanded && <Movements ctx={ctx} id={id} setOpen={setOpen} />}
    </details>
  );
}

function Movements({ ctx, id, setOpen }: { ctx: Ctx; id: number; setOpen: (o: Opened) => void }) {
  const [month, setMonth] = useState(() => today().slice(0, 7));
  const { data, stale, error, reload } = useLoad(ctx, month, () =>
    api<Payment[]>("GET", `/accounts/${id}/movements?month=${month}`),
  );
  return (
    <div className="account-fold-body">
      <MonthPicker month={month} setMonth={setMonth} />
      {error && <Failure text={error} retry={reload} />}
      {!error && (!data || stale) && <Loading />}
      {data &&
        !stale &&
        (data.length ? (
          <ul className="rows">
            {data.map(p => (
              <Row key={p.id} p={p} date onOpen={p => setOpen({ mode: "view", p })} />
            ))}
          </ul>
        ) : (
          <p className="meta">No hay movimientos en este mes.</p>
        ))}
    </div>
  );
}
