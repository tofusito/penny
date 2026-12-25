/* What opens over the house: noting a bill, correcting a balance and setting it all up. */
import { useRef, useState } from "react";
import { api } from "../../api";
import type { House, HouseItem, HouseKey, HousePot } from "../../contract";
import { asText, cents, monthName, monthTitle, shiftMonth, signedCents } from "../../format";
import { Sheet } from "../../layers";
import { Form, Revealed, useOnce, type Ctx } from "../../ui";
import { ITEM, KEYS, Tile } from "./art";
import { FixedForm } from "./FixedForm";
import { EVERY, list, money, named, prev, tone, used, words, type Bills } from "./rules";

const text = (f: FormData, name: string) => String(f.get(name) ?? "").trim();
const MAX_POTS = 6;

/** The same list as in Settings, at hand while looking at next month. */
export function FixedSheet({ ctx, data, onClose }: { ctx: Ctx; data: House; onClose: () => void }) {
  return (
    <Sheet title="Recibos fijos" onClose={onClose}>
      <p className="h-hint">
        Valen desde {monthName(shiftMonth(data.today.slice(0, 7), 1))}, todos los meses. Lo que dejes vacío lo apuntas a
        mano cuando llegue.
      </p>
      <Revealed show={ctx.reveal}>
        <FixedForm ctx={ctx} data={data} onSaved={onClose} />
      </Revealed>
    </Sheet>
  );
}

export function BillSheet({
  ctx,
  data,
  bills,
  month,
  item,
  onClose,
}: {
  ctx: Ctx;
  data: House;
  bills: Bills;
  month: string;
  item: HouseKey;
  onClose: (noted: boolean) => void;
}) {
  const [typed, setTyped] = useState("");
  const same = useRef(false);
  const set = data.items.find(i => i.key === item)!;
  const pot = data.pots.find(p => p.id === set.pot_id);
  const now = bills.get(item)?.get(month),
    was = prev(bills, item, month);
  const value = cents(typed) || null;
  const d = value && was ? value - was.cents : null;
  const path = `/house/bills/${month}/${item}`;
  const { name } = ITEM[item];
  const current = month === data.today.slice(0, 7);
  const sub = [
    used(month, set.lag_months),
    current ? "" : monthTitle(month),
    pot ? `Se paga desde ${pot.name}` : "Sin cuenta: no se resta de ningún saldo",
  ]
    .filter(Boolean)
    .join(". ");
  return (
    <Sheet
      title={name}
      onClose={() => onClose(false)}
      head={
        <span className="h-head">
          <Tile of={item} />
          <span>
            <b>{name}</b>
            <small>{sub}</small>
          </span>
        </span>
      }
    >
      <Form
        ctx={ctx}
        submit="Apuntar"
        onSubmit={async () => {
          const again = same.current && was;
          same.current = false;
          const amount = again ? was.cents : cents(typed);
          if (!amount) throw new Error("Escribe un importe, por ejemplo 48,20.");
          await api("PUT", path, { cents: amount });
          onClose(true);
          ctx.changed({
            text: `${name}: ${money(amount)}.` + (was ? ` ${words(amount - was.cents, was.month, month)}.` : ""),
          });
        }}
      >
        <label className="h-field">
          <span className="sr">Cuánto ha costado</span>
          <input
            inputMode="decimal"
            autoComplete="off"
            placeholder="0,00"
            value={typed}
            onChange={e => setTyped(e.target.value)}
          />
          <span aria-hidden="true">€</span>
        </label>
        <p className={"h-live " + (d === null ? "" : tone(d))} role="status">
          {d !== null
            ? words(d, was!.month, month)
            : value && !was
              ? "Es el primer recibo que apuntas aquí."
              : now !== undefined
                ? `Apuntado: ${money(now)}`
                : ""}
        </p>
        <div className="h-quiet">
          {was && (
            <button
              type="button"
              className="btn"
              onClick={e => {
                same.current = true;
                e.currentTarget.form!.requestSubmit();
              }}
            >
              Como en {named(was.month, month)}, {money(was.cents)}
            </button>
          )}
          {now !== undefined ? (
            <Remove ctx={ctx} path={path} cents={now} name={name} done={() => onClose(false)} />
          ) : (
            <button type="button" className="btn" onClick={() => onClose(false)}>
              Este mes no toca
            </button>
          )}
        </div>
      </Form>
    </Sheet>
  );
}

function Remove({
  ctx,
  path,
  cents,
  name,
  done,
}: {
  ctx: Ctx;
  path: string;
  cents: number;
  name: string;
  done: () => void;
}) {
  const [busy, once] = useOnce();
  const [error, setError] = useState("");
  return (
    <>
      <button
        type="button"
        className="btn"
        aria-disabled={busy}
        onClick={() =>
          once(async () => {
            setError("");
            try {
              await api("DELETE", path);
              done();
              ctx.changed({ text: `Quitado: ${name}`, undo: () => api("PUT", path, { cents }) });
            } catch (e) {
              setError(ctx.fail(e));
            }
          })
        }
      >
        Quitar lo apuntado
      </button>
      {error && (
        <p className="form-error h-full" role="alert">
          {error}
        </p>
      )}
    </>
  );
}

export function BalanceSheet({
  ctx,
  data,
  pot,
  onClose,
}: {
  ctx: Ctx;
  data: House;
  pot: HousePot;
  onClose: () => void;
}) {
  const now = data.today.slice(0, 7);
  // Fixed bills are taken off when the month begins, maybe before the bank charges them.
  const taken = data.fixed
    .filter(f => data.items.some(i => i.key === f.key && i.pot_id === pot.id))
    .filter(f => data.bills.some(b => b.key === f.key && b.month === now))
    .map(f => ITEM[f.key].name.toLowerCase());
  return (
    <Sheet
      title={pot.name}
      onClose={onClose}
      head={
        <span className="h-head">
          <span>
            <b>{pot.name}</b>
            <small>
              {pot.monthly_cents
                ? `Entran ${money(pot.monthly_cents)} el día ${pot.day} de cada mes, sin que hagas nada`
                : "No entra dinero solo cada mes"}
            </small>
          </span>
        </span>
      }
    >
      <Form
        ctx={ctx}
        submit="Corregir saldo"
        onSubmit={async f => {
          const value = signedCents(text(f, "cents"));
          if (value === null) throw new Error("Escribe el saldo, por ejemplo 1.200,00");
          await api("POST", `/house/pots/${pot.id}/reading`, { cents: value });
          onClose();
          ctx.changed({ text: `Saldo corregido en ${pot.name}` });
        }}
      >
        <label>
          Saldo real de la cuenta
          <input name="cents" inputMode="text" autoComplete="off" placeholder="0,00" />
        </label>
        <p className="h-hint">Si no cuadra con el banco, escribe el saldo real. Ahora pone {money(pot.cents)}.</p>
        {taken.length > 0 && (
          <p className="h-hint">
            Ya está restado lo fijo de {monthName(now)}: {list(taken)}. Si el banco aún no ha cobrado algo, réstalo del
            saldo que escribas.
          </p>
        )}
      </Form>
    </Sheet>
  );
}

/** "new" for another account, the account to change it, or an item. */
type Inner = "new" | HousePot | HouseKey | null;

export function SettingsSheet({ ctx, data, onClose }: { ctx: Ctx; data: House; onClose: () => void }) {
  const [inner, setInner] = useState<Inner>(null);
  const full = data.pots.length >= MAX_POTS;
  const potName = (id: number | null) => data.pots.find(p => p.id === id)?.name;
  return (
    <Sheet title="Cuentas y recibos" tall onClose={onClose}>
      <section className="h-block" aria-labelledby="h-set-pots">
        <h3 id="h-set-pots">Cuentas</h3>
        {!data.pots.length && <p className="h-mut">Aún no hay ninguna.</p>}
        <ul className="h-rows">
          {data.pots.map(p => (
            <li key={p.id}>
              <button type="button" className="h-row h-plain" onClick={() => setInner(p)}>
                <span>
                  <b>{p.name}</b>
                  <span>
                    {p.monthly_cents ? `Entran ${money(p.monthly_cents)} el día ${p.day}` : "Sin ingreso mensual"}
                  </span>
                </span>
                <span className="h-amount">{money(p.cents)}</span>
              </button>
            </li>
          ))}
        </ul>
        <button type="button" className="btn" aria-disabled={full} onClick={() => !full && setInner("new")}>
          Añadir cuenta
        </button>
        {full && <p className="h-mut">Seis cuentas es el máximo.</p>}
      </section>
      <section className="h-block" aria-labelledby="h-set-items">
        <h3 id="h-set-items">Recibos</h3>
        <p className="h-mut">De qué cuenta sale cada uno y cada cuánto llega.</p>
        <ul className="h-rows">
          {KEYS.map(k => {
            const i = data.items.find(x => x.key === k)!;
            return (
              <li key={k}>
                <button type="button" className="h-row" onClick={() => setInner(k)}>
                  <Tile of={k} />
                  <span>
                    <b>{ITEM[k].name}</b>
                    <span>
                      {potName(i.pot_id) ?? "Sin cuenta"}. {EVERY[i.every]}
                      {i.lag_months ? `, ${i.lag_months} ${i.lag_months === 1 ? "mes" : "meses"} de retraso` : ""}
                    </span>
                  </span>
                </button>
              </li>
            );
          })}
        </ul>
      </section>
      {inner === "new" || (inner && typeof inner === "object") ? (
        <PotSheet ctx={ctx} pot={inner === "new" ? null : inner} onClose={() => setInner(null)} />
      ) : (
        inner && <ItemSheet ctx={ctx} data={data} item={inner} onClose={() => setInner(null)} />
      )}
    </Sheet>
  );
}

/** Name, what arrives each month, its day and the balance. */
export function PotSheet({
  ctx,
  pot,
  onClose,
  onSaved,
}: {
  ctx: Ctx;
  /** Null for a new one. */
  pot: HousePot | null;
  onClose: () => void;
  onSaved?: () => void;
}) {
  return (
    <Sheet title={pot ? pot.name : "Nueva cuenta"} onClose={onClose}>
      <Revealed show={ctx.reveal}>
        <Form
          ctx={ctx}
          submit={pot ? "Guardar" : "Poner la cuenta"}
          extra={pot && <RemovePot ctx={ctx} pot={pot} done={onClose} />}
          onSubmit={async f => {
            const name = text(f, "name"),
              monthly = text(f, "monthly"),
              balance = text(f, "cents"),
              day = +text(f, "day");
            if (!name) throw new Error("Pon un nombre");
            const monthly_cents = monthly ? cents(monthly) : 0;
            if (monthly_cents === null) throw new Error("Escribe cuánto entra al mes, por ejemplo 600,00");
            const now = balance ? signedCents(balance) : null;
            if (balance && now === null) throw new Error("Escribe el saldo, por ejemplo 1.200,00");
            const edit = { name, monthly_cents, day };
            if (pot) {
              await api("PUT", `/house/pots/${pot.id}`, edit);
              if (now !== null && now !== pot.cents) await api("POST", `/house/pots/${pot.id}/reading`, { cents: now });
            } else await api("POST", "/house/pots", { ...edit, cents: now ?? 0 });
            onClose();
            ctx.changed({ text: pot ? `Guardado: ${name}` : `Cuenta puesta: ${name}` });
            onSaved?.();
          }}
        >
          <label>
            Nombre
            <input name="name" maxLength={40} autoComplete="off" defaultValue={pot?.name} placeholder="Cuenta común" />
          </label>
          <div className="h-pair">
            <label>
              Entra al mes
              <input
                name="monthly"
                inputMode="decimal"
                autoComplete="off"
                defaultValue={pot?.monthly_cents ? asText(pot.monthly_cents) : ""}
                placeholder="0,00"
              />
            </label>
            <label>
              El día
              <select name="day" defaultValue={pot?.day ?? 1}>
                {Array.from({ length: 28 }, (_, i) => (
                  <option key={i} value={i + 1}>
                    {i + 1}
                  </option>
                ))}
              </select>
            </label>
          </div>
          <label>
            {pot ? "Saldo ahora" : "Saldo que tiene hoy"}
            <input
              name="cents"
              inputMode="text"
              autoComplete="off"
              defaultValue={pot ? asText(pot.cents) : ""}
              placeholder="0,00"
            />
          </label>
        </Form>
      </Revealed>
    </Sheet>
  );
}

function RemovePot({ ctx, pot, done }: { ctx: Ctx; pot: HousePot; done: () => void }) {
  const [sure, setSure] = useState(false);
  const [busy, once] = useOnce();
  const [error, setError] = useState("");
  return (
    <>
      <button
        type="button"
        className="btn danger"
        aria-disabled={busy}
        onClick={() =>
          sure
            ? once(async () => {
                setError("");
                try {
                  await api("DELETE", `/house/pots/${pot.id}`);
                  done();
                  ctx.changed({ text: `Cuenta quitada: ${pot.name}` });
                } catch (e) {
                  setError(ctx.fail(e));
                  setSure(false);
                }
              })
            : setSure(true)
        }
      >
        {sure ? "Sí, quitarla" : "Quitar cuenta"}
      </button>
      {error && (
        <p className="form-error h-full" role="alert">
          {error}
        </p>
      )}
    </>
  );
}

function ItemSheet({ ctx, data, item, onClose }: { ctx: Ctx; data: House; item: HouseKey; onClose: () => void }) {
  const now = data.items.find(i => i.key === item)!;
  const fixed = data.fixed.find(f => f.key === item);
  return (
    <Sheet title={ITEM[item].name} onClose={onClose}>
      <Form
        ctx={ctx}
        submit="Guardar"
        onSubmit={async f => {
          const pot = text(f, "pot");
          const next: HouseItem = {
            key: item,
            pot_id: pot ? +pot : null,
            every: +text(f, "every") as HouseItem["every"],
            lag_months: +text(f, "lag"),
          };
          await api(
            "PUT",
            "/house/items",
            data.items.map(i => (i.key === item ? next : i)),
          );
          onClose();
          ctx.changed({ text: `Guardado: ${ITEM[item].name}` });
        }}
      >
        <label>
          Se paga desde
          <select name="pot" defaultValue={now.pot_id ?? ""}>
            <option value="">Sin cuenta</option>
            {data.pots.map(p => (
              <option key={p.id} value={p.id}>
                {p.name}
              </option>
            ))}
          </select>
        </label>
        <label>
          Cada cuánto llega
          <select name="every" defaultValue={now.every} aria-describedby={fixed ? "h-was-fixed" : undefined}>
            {Object.entries(EVERY).map(([v, label]) => (
              <option key={v} value={v}>
                {label}
              </option>
            ))}
          </select>
        </label>
        <label>
          Meses de retraso
          <select name="lag" defaultValue={now.lag_months}>
            {Array.from({ length: 13 }, (_, i) => (
              <option key={i} value={i}>
                {i === 0 ? "Ninguno" : i}
              </option>
            ))}
          </select>
        </label>
        {fixed && (
          <p className="h-hint" id="h-was-fixed">
            Es fijo, {money(fixed.cents)} al mes. Si deja de llegar cada mes, dejará de apuntarse solo.
          </p>
        )}
        <p className="h-hint">
          Con retraso 2, el recibo de {monthName(data.today)} se muestra como consumo de{" "}
          {monthName(shiftMonth(data.today.slice(0, 7), -2))}.
        </p>
      </Form>
    </Sheet>
  );
}
