import { useEffect, useId, useRef, useState, type ReactNode } from "react";
import { api } from "../api";
import { Art, Icon } from "../art";
import type { Card, Category, Kind, Payment, PaymentEdit, Settings, Year } from "../contract";
import { asText, CATEGORIES, cents, dayTitle, eur, hidden, masked, merchantName, money, NAME, received, SOURCE, time, today, whyNot } from "../format";
import { fly, Sheet } from "../layers";
import { Failure, Form, Loading, useLoad, useOnce, Revealed, type Ctx } from "../ui";
import { AccountField, AccountName, PurchasePicker, type Paid } from "./received";

const came = (p: Payment) => p.kind === "refund" || received(p);
const label = (p: Payment) => (received(p) ? KIND[p.kind] : NAME[p.category ?? "none"]);

/** The amount as it reads in a list: what comes in carries its sign. */
export const worth = (p: Payment) => (came(p) ? "+" : "") + (p.eur_cents !== null ? eur(p.eur_cents) : p.amount_cents !== null ? money(p.amount_cents, p.currency) : "Sin importe");

export function Row({ p, onOpen, date }: { p: Payment; onOpen: (p: Payment) => void; date?: boolean }) {
  const why = whyNot(p), plus = came(p), arrived = received(p);
  const amount = p.eur_cents !== null ? eur(p.eur_cents) : p.amount_cents !== null ? money(p.amount_cents, p.currency) : "Sin importe";
  const meta = [date ? dayTitle(p.occurred_at) : time(p.occurred_at), arrived ? "" : p.card_last4 ? `Tarjeta ${p.card_last4}` : p.receipts.some(r => r.source === "manual") ? "Sin tarjeta" : "", p.purchase ? `Su parte de ${merchantName(p.purchase)}` : label(p)].filter(Boolean);
  return (
    <li>
      <button className={"row" + (why ? " out" : "")} onClick={() => onOpen(p)}>
        <span className={`chip c-${arrived ? "in" : p.category ?? "none"}`}><Art of={arrived ? "in" : p.category ?? "none"} /></span>
        <span className="row-main">
          <b>{merchantName(p)}</b>
          <span className="meta">{meta.join(", ")}</span>
          {why && <span className="why">{why}</span>}
        </span>
        <span className="row-money">
          <b className={plus ? "plus" : ""}>{plus && <span className="sr">{arrived ? "Han entrado " : "Devolución de "}</span>}{plus ? "+" : ""}{amount}</b>
          {p.currency !== "EUR" && p.amount_cents !== null && p.eur_cents !== null && <span className="meta">{money(p.amount_cents, p.currency)}</span>}
          {p.back_cents > 0 && p.own_cents !== null ? <span className="meta">Te cuenta {eur(p.own_cents)}</span> : p.mine_cents !== null && <span className="meta">Tu parte {eur(p.mine_cents)}</span>}
          {p.kind === "refund" && <span className="meta">Devolución</span>}
        </span>
      </button>
    </li>
  );
}

export type Opened = { mode: "view" | "edit"; p: Payment } | { mode: "new"; purchase?: Payment } | null;

export function PaymentSheet({ ctx, open, setOpen }: { ctx: Ctx; open: Exclude<Opened, null>; setOpen: (o: Opened) => void }) {
  const close = () => setOpen(null);
  const [busy, once] = useOnce();
  if (open.mode !== "view") return <Editor ctx={ctx} p={open.mode === "edit" ? open.p : undefined} purchase={open.mode === "new" ? open.purchase : undefined} onClose={close} />;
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
    <Sheet lift title={merchantName(p)} onClose={close}>
      <div className={`ticket c-${received(p) ? "in" : p.category ?? "none"}`}>
        <Art of={received(p) ? "in" : p.category ?? "none"} />
        <b>{came(p) && "+"}{p.eur_cents !== null ? eur(p.eur_cents) : p.amount_cents !== null ? money(p.amount_cents, p.currency) : "Sin importe"}</b>
        <span>{label(p)}</span>
      </div>
      {why && <p className="notice">{why}</p>}
      <dl>
        <dt>Cuándo</dt><dd>{dayTitle(p.occurred_at)} {time(p.occurred_at)}</dd>
        {p.kind !== "purchase" && !received(p) && <><dt>Tipo</dt><dd>{KIND[p.kind]}</dd></>}
        {p.currency !== "EUR" && p.amount_cents !== null && <><dt>Original</dt><dd>{money(p.amount_cents, p.currency)}</dd><dt>En euros</dt><dd>{p.eur_cents === null ? "Falta el cambio" : eur(p.eur_cents)}</dd></>}
        {p.mine_cents !== null && <><dt>Tu parte</dt><dd>{eur(p.mine_cents)}{p.eur_cents !== null && ` de ${eur(p.eur_cents)}`}</dd></>}
        {p.back_cents > 0 && <><dt>Te han pagado</dt><dd>{eur(p.back_cents)}</dd><dt>Te cuenta</dt><dd>{eur(p.own_cents ?? 0)}</dd></>}
        {p.purchase && <><dt>De la compra</dt><dd>{merchantName(p.purchase)}, {dayTitle(p.purchase.occurred_at)}{p.purchase.eur_cents !== null && `, ${eur(p.purchase.eur_cents)}`}</dd></>}
        {!received(p) && <><dt>Tarjeta</dt><dd>{p.card_last4 ? `Acabada en ${p.card_last4}` : "Sin tarjeta"}</dd></>}
        {p.account_id !== null && <><dt>Entró en</dt><dd><AccountName ctx={ctx} id={p.account_id} /></dd></>}
        {p.note && <><dt>Nota</dt><dd>{masked(p.note)}</dd></>}
      </dl>
      {p.receipts.length > 0 && <details><summary>Lo que llegó ({p.receipts.length})</summary>
        <ul className="receipts">{p.receipts.map((r, i) => <li key={i}><span className="meta">{SOURCE[r.source]}, {dayTitle(r.received_at)} {time(r.received_at)}</span>{r.text && <q>{masked(r.text)}</q>}</li>)}</ul></details>}
      <div className="actions">
        <button className="btn pri" onClick={() => setOpen({ mode: "edit", p })}>Editar</button>
        <button className="btn danger" aria-disabled={busy} onClick={remove}>Borrar</button>
        {p.kind === "purchase" && p.counts && p.eur_cents! > p.back_cents && <button className="btn" onClick={() => setOpen({ mode: "new", purchase: p })}>Me pagan su parte</button>}
        {p.excluded === "person" && <button className="btn" aria-disabled={busy} onClick={mine}>Sí es mío</button>}
      </div>
    </Sheet>
  );
}

const KIND: Record<Kind, string> = { purchase: "Compra", refund: "Devolución", settlement: "Liquidación de la tarjeta", transfer: "Traspaso entre cuentas", payback: "Te pagan su parte", income: "Ingreso" };
const OUT: Kind[] = ["purchase", "settlement", "transfer"];
const IN: [Kind, string, string][] = [["refund", "Me devuelven una compra", "Resta de lo gastado en su categoría"], ["payback", "Me pagan su parte", "Eliges la compra y cuenta solo lo tuyo"], ["income", "Un ingreso", "Una venta, un regalo… No toca lo gastado"]];
const now = () => new Intl.DateTimeFormat("es-ES", { timeZone: "Europe/Madrid", hour: "2-digit", minute: "2-digit" }).format(new Date());
export const CURRENCIES = ["EUR", "USD", "GBP", "CHF", "JPY", "PLN", "MXN"];

function Editor({ ctx, p, purchase, onClose }: { ctx: Ctx; p?: Payment; purchase?: Payment; onClose: () => void }) {
  const settings = useLoad(ctx, "settings", () => api<Settings>("GET", "/settings"));
  const [arrives, setArrives] = useState(!!purchase || (!!p && came(p)));
  const [amount, setAmount] = useState(asText(p?.amount_cents ?? null));
  const [currency, setCurrency] = useState(p?.currency ?? "EUR");
  const form = useId(), quick = !p && !arrives;
  return (
    <Sheet title={`${p ? "Editar" : "Añadir"} ${arrives ? "cobro" : "pago"}`} tall={quick} onClose={onClose} above={quick && <Draft form={form} {...{ amount, setAmount, currency }} />}>
      {p && hidden() ? <Revealed show={ctx.reveal}>{null}</Revealed>
        : settings.data ? <Fields {...{ ctx, p, purchase, arrives, setArrives, amount, setAmount, currency, setCurrency, form, quick, onClose }} cards={settings.data.cards} />
        : settings.error ? <Failure text={settings.error} retry={settings.reload} /> : <Loading />}
    </Sheet>
  );
}

type Amounts = { amount: string; setAmount: (v: string | ((v: string) => string)) => void; currency: string };
/** The paper ticket being written: it goes into the wallet once saved. */
function Draft({ form, amount, setAmount, currency }: Amounts & { form: string }) {
  const input = useRef<HTMLInputElement>(null), touch = !matchMedia("(hover: hover) and (pointer: fine)").matches;
  // With a real keyboard there is nothing to tap first. On a phone the keypad is already in sight.
  useEffect(() => { if (!touch) input.current?.focus(); }, []);
  return (
    <div className="draft">
      <label>Importe<span className="draft-money"><input ref={input} form={form} name="amount" inputMode={touch ? "none" : "decimal"} autoComplete="off" value={amount} onChange={e => setAmount(e.target.value)} placeholder="0,00" />
        <span aria-hidden="true">{currency === "EUR" ? "€" : currency}</span></span></label>
    </div>
  );
}

/** What a key adds: one comma, two decimals and nothing that is not an amount. */
const press = (v: string, k: string) => {
  if (k === ",") return v.includes(",") ? v : (v || "0") + ",";
  const next = v === "0" ? k : v + k;
  return /^\d{0,7}(,\d{0,2})?$/.test(next) ? next : v;
};
const Keys = ({ setAmount }: Pick<Amounts, "setAmount">) => (
  <div className="keys" role="group" aria-label="Teclado del importe">
    {[..."123456789,0"].map(k => <button type="button" key={k} aria-label={k === "," ? "Coma" : undefined} onClick={() => setAmount(v => press(v, k))}>{k}</button>)}
    <button type="button" aria-label="Borrar la última cifra" onClick={() => setAmount(v => v.slice(0, -1))}><Icon of="back" /></button>
  </div>
);

/** One tap for the category, the most used first. None is taken for granted. */
function Categories({ ctx }: { ctx: Ctx }) {
  const [chosen, setChosen] = useState<Category | "">("");
  const use = useLoad(ctx, "use", () => api<Year>("GET", `/year/${today().slice(0, 4)}`));
  const count = (c: Category) => use.data?.categories.find(x => x.category === c)?.count ?? 0;
  const order = use.data || use.error ? [...CATEGORIES].sort((a, b) => count(b) - count(a)) : [];
  return (
    <div className="strip-cats" role="group" aria-label="Categoría">
      <input type="hidden" name="category" value={chosen} />
      {order.map(c => <button type="button" key={c} className={`coin c-${c}`} aria-pressed={chosen === c} onClick={() => setChosen(chosen === c ? "" : c)}><span className="coin-disc"><Art of={c} /></span><span>{NAME[c]}</span></button>)}
    </div>
  );
}

type FieldsProps = Amounts & { ctx: Ctx; p?: Payment; purchase?: Payment; arrives: boolean; setArrives: (v: boolean) => void; setCurrency: (c: string) => void; form: string; quick: boolean; cards: Card[]; onClose: () => void };
function Fields({ ctx, p, purchase, arrives, setArrives, amount, setAmount, currency, setCurrency, form, quick, cards, onClose }: FieldsProps) {
  const [more, setMore] = useState(false);
  const [shared, setShared] = useState(p?.mine_cents != null);
  const [out, setOut] = useState<Kind>(p && !came(p) ? p.kind : "purchase");
  const [into, setInto] = useState<Kind | null>(purchase ? "payback" : p && came(p) ? p.kind : null);
  const [of, setOf] = useState<Paid>(purchase ?? p?.purchase ?? null);
  const [card, setCard] = useState(p?.card_last4 ?? "");
  const [at, setAt] = useState(p ? time(p.occurred_at) : purchase ? now() : "");
  const kind = arrives ? into : out, arrived = kind !== null && received({ kind });
  const currencies = CURRENCIES.includes(currency) ? CURRENCIES : [...CURRENCIES, currency];
  const turn = (v: boolean) => {
    setArrives(v);
    // Money goes into an account at an hour: without it, a balance set today would not know which came first.
    if (!p) setAt(t => (v ? t || now() : ""));
  };
  async function save(f: FormData) {
    try { await store(f); }
    // Whatever is wrong besides the amount is under "Más detalles".
    catch (e) { if (quick && cents(amount)) setMore(true); throw e; }
  }
  async function store(f: FormData) {
    const text = (n: string) => String(f.get(n) ?? "").trim();
    const need = (n: string, message: string) => { const v = cents(text(n)); if (v === null || v === 0) throw new Error(message); return v; };
    if (!kind) throw new Error("Elige qué es lo que ha entrado");
    const amount_cents = need("amount", "Escribe el importe, por ejemplo 12,50");
    if (kind === "payback" && !of) throw new Error("Elige qué compra te están pagando");
    if (!text("date")) throw new Error(arrives ? "Pon el día en que entró" : "Pon el día del pago");
    const eur_cents = currency === "EUR" ? amount_cents : text("eur") ? need("eur", "Revisa el importe en euros") : null;
    let mine_cents: number | null = null;
    if (shared && !arrived) {
      mine_cents = cents(text("mine"));
      if (mine_cents === null) throw new Error("Escribe tu parte en euros");
      if (eur_cents !== null && mine_cents > eur_cents) throw new Error("Tu parte no puede ser mayor que el total");
    }
    const body: PaymentEdit = {
      occurred_at: text("time") ? `${text("date")}T${text("time")}:00` : text("date"),
      merchant: text("merchant"), kind, amount_cents, currency, eur_cents, mine_cents,
      card_last4: text("card") || null, category: (text("category") || null) as Category | null, note: text("note"), remember: f.has("remember"),
      purchase_id: kind === "payback" ? of!.id : null, account_id: +text("account") || null,
    };
    await api(p ? "PUT" : "POST", p ? `/payments/${p.id}` : "/payments", body);
    const draft = document.querySelector<HTMLElement>("dialog .draft");
    if (draft && /^(#\/(mes|bolsillos|historial).*)?$/.test(location.hash)) fly(draft).catch(() => {});
    onClose();
    ctx.changed({ text: p ? "Cambios guardados" : arrives ? "Cobro añadido" : "Pago añadido" });
  }
  const unknownCard = p?.card_last4 && !cards.some(c => c.last4 === p.card_last4);
  const name = <label>{kind === "payback" ? "Quién te paga (opcional)" : kind === "income" ? "De qué es" : "Comercio"}<input name="merchant" autoComplete="off" maxLength={120} defaultValue={p?.merchant ?? ""} placeholder={kind === "income" ? "Venta de la bici" : undefined} /></label>;
  const coin = <label>Moneda<select value={currency} onChange={e => setCurrency(e.target.value)}>{currencies.map(c => <option key={c}>{c}</option>)}</select></label>;
  const euros = currency !== "EUR" && <label>En euros<input name="eur" inputMode="decimal" autoComplete="off" defaultValue={asText(p?.eur_cents ?? null)} /><span className="meta">Si no lo sabes, déjalo vacío y quedará por revisar.</span></label>;
  const when = <div className="pair">
    <label className="grow">Día<input type="date" name="date" defaultValue={p?.occurred_at.slice(0, 10) ?? today()} /></label>
    <label>Hora (opcional)<input type="time" name="time" value={at} onChange={e => setAt(e.target.value)} /></label>
  </div>;
  const remember = <label className="check"><input type="checkbox" name="remember" />Recordar la categoría para este comercio</label>;
  const rest: ReactNode = <>
    {!arrived && <>
      <label>Tarjeta<select name="card" value={card} onChange={e => setCard(e.target.value)}><option value="">Sin tarjeta (efectivo)</option>{cards.map(c => <option key={c.last4} value={c.last4}>{c.name}, {c.last4}</option>)}{unknownCard && <option value={p.card_last4!}>No seguida, {p.card_last4}</option>}</select></label>
      {!arrives && <label>Tipo<select value={out} onChange={e => setOut(e.target.value as Kind)}>{OUT.map(k => <option key={k} value={k}>{KIND[k]}</option>)}</select></label>}
      <label className="check"><input type="checkbox" checked={shared} onChange={e => setShared(e.target.checked)} />{arrives ? "Solo una parte es mía" : "Es un gasto compartido"}</label>
      {shared && <label>Tu parte en euros<input name="mine" inputMode="decimal" autoComplete="off" defaultValue={asText(p?.mine_cents ?? null)} /></label>}
    </>}
    {arrives && (arrived || !card) && <AccountField ctx={ctx} value={p?.account_id ?? null} />}
    <label>Nota<textarea name="note" rows={2} maxLength={500} defaultValue={p?.note ?? ""} /></label>
  </>;
  return (
    <Form ctx={ctx} id={form} stay={quick} submit={p ? "Guardar cambios" : arrives ? "Añadir cobro" : "Añadir pago"} onSubmit={save}>
      <div className="seg way" role="group" aria-label="¿Ha salido o ha entrado?">
        {[false, true].map(v => <button type="button" key={String(v)} aria-pressed={arrives === v} onClick={() => turn(v)}>{v ? "Ha entrado" : "Ha salido"}</button>)}
      </div>
      {arrives && <fieldset className="options"><legend>¿Qué es?</legend>
        {IN.map(([k, name, does]) => <label key={k} className="option"><input type="radio" name="into" checked={into === k} onChange={() => setInto(k)} /><span><b>{name}</b><span className="meta">{does}</span></span></label>)}
      </fieldset>}
      {quick ? <div className="quick">
        <Categories ctx={ctx} />
        <Keys setAmount={setAmount} />
        {name}
        <details open={more} onToggle={e => setMore(e.currentTarget.open)}><summary>Más detalles</summary><div className="stack">{coin}{euros}{when}{remember}{rest}</div></details>
      </div> : kind && <>
        <div className="pair">
          <label className="grow">Importe<input name="amount" inputMode="decimal" autoComplete="off" value={amount} onChange={e => setAmount(e.target.value)} placeholder="0,00" className="huge" /></label>
          {(!arrived || currency !== "EUR") && coin}
        </div>
        {euros}
        {kind === "payback" && <PurchasePicker ctx={ctx} cents={currency === "EUR" ? cents(amount) : null} chosen={of} keep={p?.purchase?.id} onPick={setOf} />}
        {name}
        {when}
        {!arrived && <><label>Categoría<select name="category" defaultValue={p?.category ?? ""}><option value="">{NAME.none}</option>{CATEGORIES.map(c => <option key={c} value={c}>{NAME[c]}</option>)}</select></label>{remember}</>}
        {rest}
      </>}
    </Form>
  );
}
