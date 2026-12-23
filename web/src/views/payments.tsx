import { useState } from "react";
import { api } from "../api";
import { Art } from "../art";
import type { Card, Category, Kind, Payment, PaymentEdit, Settings } from "../contract";
import { asText, CATEGORIES, cents, dayTitle, eur, hidden, masked, merchantName, money, NAME, SOURCE, time, today, whyNot } from "../format";
import { Failure, Form, Loading, Sheet, useLoad, useOnce, Revealed, type Ctx } from "../ui";

export function Row({ p, onOpen, date }: { p: Payment; onOpen: (p: Payment) => void; date?: boolean }) {
  const why = whyNot(p), refund = p.kind === "refund";
  const amount = p.eur_cents !== null ? eur(p.eur_cents) : p.amount_cents !== null ? money(p.amount_cents, p.currency) : "Sin importe";
  const meta = [date ? dayTitle(p.occurred_at) : time(p.occurred_at), p.card_last4 ? `Tarjeta ${p.card_last4}` : p.receipts.some(r => r.source === "manual") ? "Sin tarjeta" : "", p.category ? NAME[p.category] : NAME.none].filter(Boolean);
  return (
    <li>
      <button className={"row" + (p.counts ? "" : " out")} onClick={() => onOpen(p)}>
        <span className={`chip c-${p.category ?? "none"}`}><Art of={p.category ?? "none"} /></span>
        <span className="row-main">
          <b>{merchantName(p)}</b>
          <span className="meta">{meta.join(", ")}</span>
          {why && <span className="why">{why}</span>}
        </span>
        <span className="row-money">
          <b className={refund ? "plus" : ""}>{refund && <span className="sr">Devolución de </span>}{refund ? "+" : ""}{amount}</b>
          {p.currency !== "EUR" && p.amount_cents !== null && p.eur_cents !== null && <span className="meta">{money(p.amount_cents, p.currency)}</span>}
          {p.mine_cents !== null && <span className="meta">Tu parte {eur(p.mine_cents)}</span>}
          {refund && <span className="meta">Devolución</span>}
        </span>
      </button>
    </li>
  );
}

export type Opened = { mode: "view" | "edit"; p: Payment } | { mode: "new" } | null;

export function PaymentSheet({ ctx, open, setOpen }: { ctx: Ctx; open: Exclude<Opened, null>; setOpen: (o: Opened) => void }) {
  const close = () => setOpen(null);
  const [busy, once] = useOnce();
  if (open.mode !== "view") return <Editor ctx={ctx} p={open.mode === "edit" ? open.p : undefined} onClose={close} />;
  const p = open.p, why = whyNot(p);
  const remove = () => once(async () => {
    try {
      await api("DELETE", `/payments/${p.id}`);
      // The row that opened this is about to go: send focus to the title instead.
      const dialog = document.querySelector<HTMLElement>("dialog[open]");
      if (dialog) dialog.dataset.return = "title";
      close();
      ctx.changed({ text: `Borrado: ${merchantName(p)}`, undo: () => api("POST", `/payments/${p.id}/restore`) });
    } catch (e) { ctx.say({ text: ctx.fail(e), bad: true }); }
  });
  const mine = () => once(async () => {
    try { await api("POST", `/payments/${p.id}/mine`); close(); ctx.changed({ text: `${merchantName(p)} vuelve a ser tuyo` }); }
    catch (e) { ctx.say({ text: ctx.fail(e), bad: true }); }
  });
  return (
    <Sheet title={merchantName(p)} onClose={close}>
      <div className={`ticket c-${p.category ?? "none"}`}>
        <Art of={p.category ?? "none"} />
        <b>{p.eur_cents !== null ? eur(p.eur_cents) : p.amount_cents !== null ? money(p.amount_cents, p.currency) : "Sin importe"}</b>
        <span>{p.category ? NAME[p.category] : NAME.none}</span>
      </div>
      {why && <p className="notice">{why}</p>}
      <dl>
        <dt>Cuándo</dt><dd>{dayTitle(p.occurred_at)} {time(p.occurred_at)}</dd>
        {p.kind !== "purchase" && <><dt>Tipo</dt><dd>{KIND[p.kind]}</dd></>}
        {p.currency !== "EUR" && p.amount_cents !== null && <><dt>Original</dt><dd>{money(p.amount_cents, p.currency)}</dd><dt>En euros</dt><dd>{p.eur_cents === null ? "Falta el cambio" : eur(p.eur_cents)}</dd></>}
        {p.mine_cents !== null && <><dt>Tu parte</dt><dd>{eur(p.mine_cents)}{p.eur_cents !== null && ` de ${eur(p.eur_cents)}`}</dd></>}
        <dt>Tarjeta</dt><dd>{p.card_last4 ? `Acabada en ${p.card_last4}` : "Sin tarjeta"}</dd>
        {p.note && <><dt>Nota</dt><dd>{masked(p.note)}</dd></>}
      </dl>
      {p.receipts.length > 0 && <details><summary>Lo que llegó ({p.receipts.length})</summary>
        <ul className="receipts">{p.receipts.map((r, i) => <li key={i}><span className="meta">{SOURCE[r.source]}, {dayTitle(r.received_at)} {time(r.received_at)}</span>{r.text && <q>{masked(r.text)}</q>}</li>)}</ul></details>}
      <div className="actions">
        <button className="btn pri" onClick={() => setOpen({ mode: "edit", p })}>Editar</button>
        <button className="btn danger" aria-disabled={busy} onClick={remove}>Borrar</button>
        {p.excluded === "person" && <button className="btn" aria-disabled={busy} onClick={mine}>Sí es mío</button>}
      </div>
    </Sheet>
  );
}

const KIND: Record<Kind, string> = { purchase: "Compra", refund: "Devolución", settlement: "Liquidación de la tarjeta", transfer: "Traspaso entre cuentas" };
export const CURRENCIES = ["EUR", "USD", "GBP", "CHF", "JPY", "PLN", "MXN"];

function Editor({ ctx, p, onClose }: { ctx: Ctx; p?: Payment; onClose: () => void }) {
  const settings = useLoad(ctx, "settings", () => api<Settings>("GET", "/settings"));
  return (
    <Sheet title={p ? "Editar pago" : "Añadir pago"} onClose={onClose}>
      {p && hidden() ? <Revealed show={ctx.reveal}>{null}</Revealed>
        : settings.data ? <Fields ctx={ctx} p={p} cards={settings.data.cards} onClose={onClose} />
        : settings.error ? <Failure text={settings.error} retry={settings.reload} /> : <Loading />}
    </Sheet>
  );
}

function Fields({ ctx, p, cards, onClose }: { ctx: Ctx; p?: Payment; cards: Card[]; onClose: () => void }) {
  const [currency, setCurrency] = useState(p?.currency ?? "EUR");
  const [shared, setShared] = useState(p?.mine_cents != null);
  const [kind, setKind] = useState<Kind>(p?.kind ?? "purchase");
  const currencies = CURRENCIES.includes(currency) ? CURRENCIES : [...CURRENCIES, currency];
  async function save(f: FormData) {
    const text = (n: string) => String(f.get(n) ?? "").trim();
    const need = (n: string, message: string) => { const v = cents(text(n)); if (v === null || v === 0) throw new Error(message); return v; };
    const amount_cents = need("amount", "Escribe el importe, por ejemplo 12,50");
    if (!text("date")) throw new Error("Pon el día del pago");
    const eur_cents = currency === "EUR" ? amount_cents : text("eur") ? need("eur", "Revisa el importe en euros") : null;
    let mine_cents: number | null = null;
    if (shared) {
      mine_cents = cents(text("mine"));
      if (mine_cents === null) throw new Error("Escribe tu parte en euros");
      if (eur_cents !== null && mine_cents > eur_cents) throw new Error("Tu parte no puede ser mayor que el total");
    }
    const body: PaymentEdit = {
      occurred_at: text("time") ? `${text("date")}T${text("time")}:00` : text("date"),
      merchant: text("merchant"), kind, amount_cents, currency, eur_cents, mine_cents,
      card_last4: text("card") || null, category: (text("category") || null) as Category | null, note: text("note"), remember: f.has("remember"),
    };
    await api(p ? "PUT" : "POST", p ? `/payments/${p.id}` : "/payments", body);
    onClose();
    ctx.changed({ text: p ? "Cambios guardados" : "Pago añadido" });
  }
  const unknownCard = p?.card_last4 && !cards.some(c => c.last4 === p.card_last4);
  return (
    <Form ctx={ctx} submit={p ? "Guardar cambios" : "Añadir pago"} onSubmit={save}>
      <div className="pair">
        <label className="grow">Importe<input name="amount" inputMode="decimal" autoComplete="off" defaultValue={asText(p?.amount_cents ?? null)} placeholder="0,00" className="huge" /></label>
        <label>Moneda<select value={currency} onChange={e => setCurrency(e.target.value)}>{currencies.map(c => <option key={c}>{c}</option>)}</select></label>
      </div>
      {currency !== "EUR" && <label>En euros<input name="eur" inputMode="decimal" autoComplete="off" defaultValue={asText(p?.eur_cents ?? null)} /><span className="meta">Si no lo sabes, déjalo vacío y quedará por revisar.</span></label>}
      <label>Comercio<input name="merchant" autoComplete="off" maxLength={120} defaultValue={p?.merchant ?? ""} /></label>
      <div className="pair">
        <label className="grow">Día<input type="date" name="date" defaultValue={p?.occurred_at.slice(0, 10) ?? today()} /></label>
        <label>Hora (opcional)<input type="time" name="time" defaultValue={p ? time(p.occurred_at) : ""} /></label>
      </div>
      <label>Categoría<select name="category" defaultValue={p?.category ?? ""}><option value="">{NAME.none}</option>{CATEGORIES.map(c => <option key={c} value={c}>{NAME[c]}</option>)}</select></label>
      <label className="check"><input type="checkbox" name="remember" />Recordar la categoría para este comercio</label>
      <label>Tarjeta<select name="card" defaultValue={p?.card_last4 ?? ""}><option value="">Sin tarjeta (efectivo)</option>{cards.map(c => <option key={c.last4} value={c.last4}>{c.name}, {c.last4}</option>)}{unknownCard && <option value={p.card_last4!}>No seguida, {p.card_last4}</option>}</select></label>
      <label>Tipo<select value={kind} onChange={e => setKind(e.target.value as Kind)}>{(Object.keys(KIND) as Kind[]).map(k => <option key={k} value={k}>{KIND[k]}</option>)}</select></label>
      <label className="check"><input type="checkbox" checked={shared} onChange={e => setShared(e.target.checked)} />Es un gasto compartido</label>
      {shared && <label>Tu parte en euros<input name="mine" inputMode="decimal" autoComplete="off" defaultValue={asText(p?.mine_cents ?? null)} /></label>}
      <label>Nota<textarea name="note" rows={2} maxLength={500} defaultValue={p?.note ?? ""} /></label>
    </Form>
  );
}
