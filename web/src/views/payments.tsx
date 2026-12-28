import { api } from "../api";
import { Art } from "../art";
import type { Account, DirectDebit, Payment } from "../contract";
import { dayTitle, eur, inCash, masked, merchantName, money, NAME, received, SOURCE, time, whyNot } from "../format";
import { Sheet } from "../layers";
import { useOnce, type Ctx } from "../ui";
import { AccountName } from "./received";
import { came, Editor, KIND } from "./editor";

const label = (p: Payment) => (received(p) ? KIND[p.kind] : NAME[p.category ?? "none"]);

export function Row({ p, onOpen, date }: { p: Payment; onOpen: (p: Payment) => void; date?: boolean }) {
  const why = whyNot(p),
    plus = came(p),
    arrived = received(p);
  const amount =
    p.eur_cents !== null
      ? eur(p.eur_cents)
      : p.amount_cents !== null
        ? money(p.amount_cents, p.currency)
        : "Sin importe";
  const meta = [
    date ? dayTitle(p.occurred_at) : time(p.occurred_at),
    !arrived && !p.card_last4 && p.account_id !== null
      ? "Cargo en cuenta"
      : arrived
        ? ""
        : p.card_last4
          ? `Tarjeta ${p.card_last4}`
          : inCash(p)
            ? "Efectivo"
            : p.receipts.some(r => r.source === "manual")
              ? "Sin tarjeta"
              : "",
    p.purchase ? `Su parte de ${merchantName(p.purchase)}` : label(p),
  ].filter(Boolean);
  return (
    <li>
      <button className={"row" + (why ? " out" : "")} onClick={() => onOpen(p)}>
        <span className={`chip c-${arrived ? "in" : (p.category ?? "none")}`}>
          <Art of={arrived ? "in" : (p.category ?? "none")} />
        </span>
        <span className="row-main">
          <b>{merchantName(p)}</b>
          <span className="meta">{meta.join(", ")}</span>
          {why && <span className="why">{why}</span>}
        </span>
        <span className="row-money">
          <b className={plus ? "plus" : ""}>
            {plus && <span className="sr">{arrived ? "Han entrado " : "Devolución de "}</span>}
            {plus ? "+" : ""}
            {amount}
          </b>
          {p.currency !== "EUR" && p.amount_cents !== null && p.eur_cents !== null && (
            <span className="meta">{money(p.amount_cents, p.currency)}</span>
          )}
          {p.back_cents > 0 && p.own_cents !== null ? (
            <span className="meta">Te cuenta {eur(p.own_cents)}</span>
          ) : (
            p.mine_cents !== null && <span className="meta">Tu parte {eur(p.mine_cents)}</span>
          )}
          {p.kind === "refund" && <span className="meta">Devolución</span>}
        </span>
      </button>
    </li>
  );
}

export type DirectCharge = { account: Account; debit?: DirectDebit };

export type Opened =
  | { mode: "view" | "edit"; p: Payment }
  | { mode: "new"; purchase?: Payment; bill?: { last4: string; name: string }; charge?: DirectCharge }
  | null;

export function PaymentSheet({
  ctx,
  open,
  setOpen,
}: {
  ctx: Ctx;
  open: Exclude<Opened, null>;
  setOpen: (o: Opened) => void;
}) {
  const close = () => setOpen(null);
  const [busy, once] = useOnce();
  if (open.mode !== "view")
    return (
      <Editor
        ctx={ctx}
        p={open.mode === "edit" ? open.p : undefined}
        purchase={open.mode === "new" ? open.purchase : undefined}
        bill={open.mode === "new" ? open.bill : undefined}
        charge={open.mode === "new" ? open.charge : undefined}
        onClose={close}
      />
    );
  const p = open.p,
    why = whyNot(p);
  const remove = () =>
    once(async () => {
      try {
        await api("DELETE", `/payments/${p.id}`);
        // The row that opened this is about to go: send focus to the title instead.
        const dialog = document.querySelector<HTMLElement>("dialog[open]");
        if (dialog) dialog.dataset.return = "title";
        close();
        ctx.changed({ text: `Borrado: ${merchantName(p)}`, undo: () => api("POST", `/payments/${p.id}/restore`) });
      } catch (e) {
        ctx.say({ text: ctx.fail(e), bad: true });
      }
    });
  const mine = () =>
    once(async () => {
      try {
        await api("POST", `/payments/${p.id}/mine`);
        close();
        ctx.changed({ text: `${merchantName(p)} vuelve a ser tuyo` });
      } catch (e) {
        ctx.say({ text: ctx.fail(e), bad: true });
      }
    });
  return (
    <Sheet lift title={merchantName(p)} onClose={close}>
      <div className={`ticket c-${received(p) ? "in" : (p.category ?? "none")}`}>
        <Art of={received(p) ? "in" : (p.category ?? "none")} />
        <b>
          {came(p) && "+"}
          {p.eur_cents !== null
            ? eur(p.eur_cents)
            : p.amount_cents !== null
              ? money(p.amount_cents, p.currency)
              : "Sin importe"}
        </b>
        <span>{label(p)}</span>
      </div>
      {why && <p className="notice">{why}</p>}
      <dl>
        <dt>Cuándo</dt>
        <dd>
          {dayTitle(p.occurred_at)} {time(p.occurred_at)}
        </dd>
        {p.kind !== "purchase" && !received(p) && (
          <>
            <dt>Tipo</dt>
            <dd>{KIND[p.kind]}</dd>
          </>
        )}
        {p.currency !== "EUR" && p.amount_cents !== null && (
          <>
            <dt>Original</dt>
            <dd>{money(p.amount_cents, p.currency)}</dd>
            <dt>En euros</dt>
            <dd>{p.eur_cents === null ? "Falta el cambio" : eur(p.eur_cents)}</dd>
          </>
        )}
        {p.mine_cents !== null && (
          <>
            <dt>Tu parte</dt>
            <dd>
              {eur(p.mine_cents)}
              {p.eur_cents !== null && ` de ${eur(p.eur_cents)}`}
            </dd>
          </>
        )}
        {p.back_cents > 0 && (
          <>
            <dt>Te han pagado</dt>
            <dd>{eur(p.back_cents)}</dd>
            <dt>Te cuenta</dt>
            <dd>{eur(p.own_cents ?? 0)}</dd>
          </>
        )}
        {p.purchase && (
          <>
            <dt>De la compra</dt>
            <dd>
              {merchantName(p.purchase)}, {dayTitle(p.purchase.occurred_at)}
              {p.purchase.eur_cents !== null && `, ${eur(p.purchase.eur_cents)}`}
            </dd>
          </>
        )}
        {!received(p) && (
          <>
            <dt>Método de pago</dt>
            <dd>
              {p.card_last4 ? (
                `Tarjeta acabada en ${p.card_last4}`
              ) : p.account_id !== null ? (
                <AccountName ctx={ctx} id={p.account_id} />
              ) : inCash(p) ? (
                "Efectivo"
              ) : (
                "Sin tarjeta"
              )}
            </dd>
          </>
        )}
        {received(p) && p.account_id !== null && (
          <>
            <dt>Entró en</dt>
            <dd>
              <AccountName ctx={ctx} id={p.account_id} />
            </dd>
          </>
        )}
        {p.note && (
          <>
            <dt>Nota</dt>
            <dd>{masked(p.note)}</dd>
          </>
        )}
      </dl>
      {p.receipts.length > 0 && (
        <details>
          <summary>Lo que llegó ({p.receipts.length})</summary>
          <ul className="receipts">
            {p.receipts.map((r, i) => (
              <li key={i}>
                <span className="meta">
                  {SOURCE[r.source]}, {dayTitle(r.received_at)} {time(r.received_at)}
                </span>
                {r.text && <q>{masked(r.text)}</q>}
              </li>
            ))}
          </ul>
        </details>
      )}
      <div className="actions">
        <button className="btn pri" onClick={() => setOpen({ mode: "edit", p })}>
          Editar
        </button>
        <button className="btn danger" aria-disabled={busy} onClick={remove}>
          Borrar
        </button>
        {p.kind === "purchase" && p.counts && p.eur_cents! > p.back_cents && (
          <button className="btn" onClick={() => setOpen({ mode: "new", purchase: p })}>
            Me pagan su parte
          </button>
        )}
        {p.excluded === "person" && (
          <button className="btn" aria-disabled={busy} onClick={mine}>
            Sí es mío
          </button>
        )}
      </div>
    </Sheet>
  );
}
