import { useLayoutEffect, useRef, useState } from "react";
import { api } from "../api";
import { Art, Icon } from "../art";
import type { Account, DirectDebit, Payment } from "../contract";
import { dayTitle, eur, inCash, masked, merchantName, money, NAME, received, SOURCE, time, whyNot } from "../format";
import { Sheet } from "../layers";
import { useOnce, type Ctx } from "../ui";
import { AccountName } from "./received";
import { came, Editor, KIND } from "./editor";

const label = (p: Payment) => (received(p) ? KIND[p.kind] : NAME[p.category ?? "none"]);

export function Row({
  p,
  onOpen,
  date,
  detail,
}: {
  p: Payment;
  onOpen: (p: Payment, button: HTMLButtonElement) => void;
  date?: boolean;
  detail?: { id: string; selected: boolean };
}) {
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
      <button
        className={"row" + (why ? " out" : "") + (detail ? " payment-select" : "")}
        aria-expanded={detail?.selected}
        aria-controls={detail?.selected ? detail.id : undefined}
        onClick={e => onOpen(p, e.currentTarget)}
      >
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

/** Somebody can still pay the person a part of it. */
const canBePaid = (p: Payment) => p.kind === "purchase" && p.counts && p.eur_cents! > p.back_cents;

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
  if (open.mode !== "view")
    return (
      <Editor
        ctx={ctx}
        p={open.mode === "edit" ? open.p : undefined}
        purchase={open.mode === "new" ? open.purchase : undefined}
        bill={open.mode === "new" ? open.bill : undefined}
        charge={open.mode === "new" ? open.charge : undefined}
        onPaid={
          open.mode === "edit" && canBePaid(open.p) ? () => setOpen({ mode: "new", purchase: open.p }) : undefined
        }
        onClose={close}
      />
    );
  return (
    <Sheet lift title={merchantName(open.p)} onClose={close}>
      <PaymentDetails
        ctx={ctx}
        p={open.p}
        setOpen={setOpen}
        onClose={removed => {
          if (removed) {
            const dialog = document.querySelector<HTMLElement>("dialog[open]");
            if (dialog) dialog.dataset.return = "title";
          }
          close();
        }}
      />
    </Sheet>
  );
}

type DetailProps = {
  ctx: Ctx;
  p: Payment;
  setOpen: (o: Opened) => void;
  onClose: (removed?: boolean) => void;
};

export function PaymentPanel({ id, ctx, p, setOpen, onClose }: DetailProps & { id: string }) {
  const heading = useRef<HTMLHeadingElement>(null);
  useLayoutEffect(() => {
    heading.current?.closest(".board")?.scrollTo(0, 0);
    heading.current?.focus({ preventScroll: true });
  }, []);
  return (
    <section
      className="payment-panel"
      id={id}
      aria-labelledby={id + "-title"}
      onKeyDown={e => {
        if (e.key === "Escape") {
          e.preventDefault();
          onClose();
        }
      }}
    >
      <header>
        <h2 id={id + "-title"} tabIndex={-1} ref={heading}>
          {merchantName(p)}
        </h2>
        <button type="button" className="icon-btn" aria-label="Cerrar detalle" onClick={() => onClose()}>
          <Icon of="close" />
        </button>
      </header>
      <PaymentDetails ctx={ctx} p={p} setOpen={setOpen} onClose={removed => heading.current && onClose(removed)} />
    </section>
  );
}

function PaymentDetails({ ctx, p, setOpen, onClose }: DetailProps) {
  const [busy, once] = useOnce();
  const [asking, setAsking] = useState(false);
  const why = whyNot(p);
  /** A purchase somebody has paid back: its money goes with it or stays to be reviewed. */
  const paid = p.kind === "purchase" && p.back_cents > 0;
  const remove = (along: boolean) =>
    once(async () => {
      try {
        const gone = await api<{ paybacks: number[] } | undefined>(
          "DELETE",
          `/payments/${p.id}${along ? "?paybacks=all" : ""}`,
        );
        const back = gone?.paybacks.length ? `?paybacks=${gone.paybacks.join()}` : "";
        onClose(true);
        ctx.changed({
          text: `Borrado: ${merchantName(p)}${along ? " y su cobro" : paid ? ". El cobro queda por revisar" : ""}`,
          undo: () => api("POST", `/payments/${p.id}/restore${back}`),
        });
      } catch (e) {
        ctx.say({ text: ctx.fail(e), bad: true });
      }
    });
  const mine = () =>
    once(async () => {
      try {
        await api("POST", `/payments/${p.id}/mine`);
        onClose();
        ctx.changed({ text: `${merchantName(p)} vuelve a ser tuyo` });
      } catch (e) {
        ctx.say({ text: ctx.fail(e), bad: true });
      }
    });
  return (
    <>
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
      {asking ? (
        <div className="stack" role="group" aria-label="Borrar la compra">
          <p className="notice">
            Te han pagado {eur(p.back_cents)} de esta compra. Si borras solo la compra, ese cobro queda por revisar para
            que elijas otra.
          </p>
          <div className="actions">
            <button className="btn danger" aria-disabled={busy} onClick={() => remove(true)}>
              Borrar compra y cobro
            </button>
            <button className="btn danger" aria-disabled={busy} onClick={() => remove(false)}>
              Solo la compra
            </button>
            <button className="btn" autoFocus onClick={() => setAsking(false)}>
              Cancelar
            </button>
          </div>
        </div>
      ) : (
        <div className="actions">
          <button className="btn pri" onClick={() => setOpen({ mode: "edit", p })}>
            Editar
          </button>
          <button className="btn danger" aria-disabled={busy} onClick={() => (paid ? setAsking(true) : remove(false))}>
            Borrar
          </button>
          {canBePaid(p) && (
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
      )}
    </>
  );
}
