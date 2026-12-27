import { useEffect, useRef, useState } from "react";
import { api } from "../api";
import type { Account, Card, Settings } from "../contract";
import { Sheet } from "../layers";
import { Failure, Form, Loading, type Ctx } from "../ui";
import { MiniCard } from "./cards";

type CardEdit = Card | "new" | "link";

export function AccountCards({
  ctx,
  settings,
  accounts,
  account,
  target = false,
}: {
  ctx: Ctx;
  settings: { data?: Settings; error: string; reload: () => void };
  accounts: Account[];
  account?: Account;
  target?: boolean;
}) {
  const [edit, setEdit] = useState<CardEdit | null>(null);
  const summary = useRef<HTMLElement>(null);
  useEffect(() => {
    if (!target) return;
    const frame = requestAnimationFrame(() => summary.current?.focus());
    return () => cancelAnimationFrame(frame);
  }, [target]);

  const all = settings.data?.cards ?? [];
  const active = all.filter(c => !c.archived);
  const shown = account
    ? active.filter(c => c.account_id === account.id)
    : active.filter(c => !accounts.some(a => a.id === c.account_id));
  const archived = account ? [] : all.filter(c => c.archived);
  const canLink = !!account && !account.closed && active.some(c => c.account_id !== account.id);
  const row = (c: Card) => (
    <li key={c.last4}>
      <button className="item" onClick={() => setEdit(c)}>
        <MiniCard c={c} />
        <span className="row-main">
          <b>{c.name}</b>
          <span className="meta">
            Acabada en {c.last4} · {c.by_bill ? "Crédito por recibo" : c.type === "credit" ? "Crédito" : "Débito"}
            {c.default && !c.archived && " · Por defecto"}
          </span>
        </span>
      </button>
    </li>
  );

  return (
    <details className="account-fold" open={target || undefined}>
      <summary ref={summary}>
        {account ? "Tarjetas" : "Tarjetas sin cuenta"}
        {settings.data && <span className="account-count">{shown.length}</span>}
      </summary>
      <div className="account-fold-body">
        {settings.error && <Failure text={settings.error} retry={settings.reload} />}
        {!settings.data && !settings.error && <Loading />}
        {settings.data && (
          <>
            {!account && <p className="meta">Para gestionar una tarjeta vinculada, abre su cuenta en Ahorro.</p>}
            {shown.length ? (
              <ul className="list">{shown.map(row)}</ul>
            ) : (
              <p className="meta">{account ? "Esta cuenta no tiene tarjetas." : "No hay tarjetas sin cuenta."}</p>
            )}
            {(!account || !account.closed) && (
              <div className="actions">
                {canLink && (
                  <button className="btn" onClick={() => setEdit("link")}>
                    Vincular existente
                  </button>
                )}
                <button className="btn" onClick={() => setEdit("new")}>
                  Añadir tarjeta
                </button>
              </div>
            )}
            {archived.length > 0 && (
              <details className="closed">
                <summary>Tarjetas caducadas ({archived.length})</summary>
                <ul className="list">{archived.map(row)}</ul>
              </details>
            )}
          </>
        )}
      </div>
      {edit && (
        <CardForm
          ctx={ctx}
          edit={edit}
          accounts={accounts}
          first={!all.length}
          account={account}
          available={active.filter(c => c.account_id !== account?.id)}
          onClose={() => {
            if (typeof edit !== "string") requestAnimationFrame(() => summary.current?.focus());
            setEdit(null);
          }}
        />
      )}
    </details>
  );
}

function CardForm({
  ctx,
  edit,
  first,
  accounts,
  account,
  available,
  onClose,
}: {
  ctx: Ctx;
  edit: CardEdit;
  first: boolean;
  accounts: Account[];
  account?: Account;
  available: Card[];
  onClose: () => void;
}) {
  const card = typeof edit === "string" ? null : edit;
  const link = edit === "link";
  const [archived, setArchived] = useState(!!card?.archived);
  const done = (text: string) => {
    onClose();
    ctx.changed({ text });
  };
  return (
    <Sheet title={link ? "Vincular tarjeta" : card ? "Editar tarjeta" : "Añadir tarjeta"} onClose={onClose}>
      <Form
        ctx={ctx}
        submit={link ? "Vincular tarjeta" : "Guardar tarjeta"}
        onSubmit={async f => {
          const text = (field: string) => String(f.get(field) ?? "").trim();
          const current = (await api<Settings>("GET", "/settings")).cards;
          if (link) {
            const last4 = text("existing");
            const existing = current.find(c => c.last4 === last4 && !c.archived);
            if (!existing || !account) throw new Error("Elige una tarjeta activa");
            await api(
              "PUT",
              "/settings/cards",
              current.map(c => (c.last4 === last4 ? { ...c, account_id: account.id } : c)),
            );
            done("Tarjeta vinculada");
            return;
          }
          const name = text("name");
          const last4 = card?.last4 ?? text("last4");
          if (!name) throw new Error("Pon un nombre a la tarjeta");
          if (!/^\d{4}$/.test(last4)) throw new Error("Escribe las cuatro últimas cifras");
          if (card && !current.some(c => c.last4 === last4)) throw new Error("La tarjeta ya no está disponible");
          const aliases = text("aliases")
            .split(/[\s,]+/)
            .filter(Boolean);
          const numbers = [last4, ...aliases];
          if (aliases.length > 30) throw new Error("Puedes añadir hasta 30 terminaciones de Apple Pay");
          if (aliases.some(n => !/^\d{4}$/.test(n)))
            throw new Error("Cada terminación de Apple Pay debe tener cuatro cifras");
          if (new Set(numbers).size !== numbers.length) throw new Error("Hay una terminación repetida");
          if (
            current.some(c => c.last4 !== card?.last4 && [c.last4, ...(c.aliases ?? [])].some(n => numbers.includes(n)))
          )
            throw new Error("Una de esas terminaciones ya pertenece a otra tarjeta");
          const saved: Card = {
            last4,
            name,
            type: text("type") === "debit" ? "debit" : "credit",
            by_bill: text("type") === "bill",
            account_id: Number(text("account")) || null,
            default: !archived && f.has("default"),
            aliases,
            archived,
          };
          const rest = current.map(c =>
            c.last4 === card?.last4 ? saved : saved.default ? { ...c, default: false } : c,
          );
          await api("PUT", "/settings/cards", card ? rest : [...rest, saved]);
          done(archived ? "Tarjeta marcada como caducada" : "Tarjeta guardada");
        }}
      >
        {link ? (
          <label>
            Tarjeta para {account?.name}
            <select name="existing" required defaultValue="">
              <option value="" disabled>
                Elige una tarjeta
              </option>
              {available.map(c => (
                <option key={c.last4} value={c.last4}>
                  {c.name}, {c.last4} · {accounts.find(a => a.id === c.account_id)?.name ?? "Sin cuenta"}
                </option>
              ))}
            </select>
          </label>
        ) : (
          <>
            <label>
              Nombre
              <input name="name" maxLength={40} autoComplete="off" defaultValue={card?.name} required />
              <span className="meta">Usa el nombre que ves en Cartera del iPhone.</span>
            </label>
            {card ? (
              <p className="meta">Acabada en {card.last4}</p>
            ) : (
              <label>
                Últimas cuatro cifras
                <input name="last4" inputMode="numeric" maxLength={4} pattern="[0-9]{4}" autoComplete="off" required />
              </label>
            )}
            <label>
              Tipo
              <select name="type" defaultValue={card?.by_bill ? "bill" : (card?.type ?? "debit")}>
                <option value="debit">Débito</option>
                <option value="credit">Crédito, cuenta cada compra</option>
                <option value="bill">Crédito, cuenta el recibo del mes</option>
              </select>
            </label>
            <label>
              Cuenta de la que sale
              <select name="account" defaultValue={card ? (card.account_id ?? "") : (account?.id ?? "")}>
                <option value="">Sin cuenta</option>
                {accounts
                  .filter(a => !a.closed || a.id === card?.account_id)
                  .map(a => (
                    <option key={a.id} value={a.id}>
                      {a.name}
                      {a.closed ? " (cerrada)" : ""}
                    </option>
                  ))}
                {card?.account_id != null && !accounts.some(a => a.id === card.account_id) && (
                  <option value={card.account_id}>Cuenta actual, no disponible</option>
                )}
              </select>
              <span className="meta">El cambio se aplica a los pagos nuevos.</span>
            </label>
            <label>
              Otras terminaciones de Apple Pay
              <input name="aliases" autoComplete="off" defaultValue={card?.aliases?.join(", ")} />
              <span className="meta">
                Pon solo las cuatro últimas cifras que ves en Cartera. Si hay varias, sepáralas con comas.
              </span>
            </label>
            <label className="check">
              <input type="checkbox" name="default" disabled={archived} defaultChecked={card?.default ?? first} />
              Usarla por defecto
            </label>
            {card && (
              <label className="check">
                <input type="checkbox" checked={archived} onChange={e => setArchived(e.target.checked)} />
                Tarjeta caducada
              </label>
            )}
          </>
        )}
      </Form>
    </Sheet>
  );
}
