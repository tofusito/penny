/* Adding and editing a payment or money that has come in. */
import { useEffect, useId, useRef, useState, type ReactNode } from "react";
import { api } from "../api";
import { Art, Icon } from "../art";
import type { Card, Category, Kind, NetWorth, Payment, PaymentEdit, Settings, Year } from "../contract";
import { asText, billCard, CATEGORIES, cents, eur, hidden, NAME, received, time, today, usualCard } from "../format";
import { fly } from "../flights";
import { Sheet } from "../layers";
import { Failure, Form, Loading, useLoad, Revealed, type Ctx } from "../ui";
import { accountMethod, accountOfMethod, BankOptions } from "./paymentMethods";
import type { DirectCharge } from "./payments";
import { AccountField, PurchasePicker, type Paid } from "./received";

export const came = (p: Payment) => p.kind === "refund" || received(p);

export const KIND: Record<Kind, string> = {
  purchase: "Compra",
  refund: "Devolución",
  settlement: "Liquidación de la tarjeta",
  transfer: "Traspaso entre cuentas",
  payback: "Te pagan su parte",
  income: "Ingreso",
};
const OUT: Kind[] = ["purchase", "settlement", "transfer"];
const IN: [Kind, string, string][] = [
  ["refund", "Me devuelven una compra", "Resta de lo gastado en su categoría"],
  ["payback", "Me pagan su parte", "Eliges la compra y cuenta solo lo tuyo"],
  ["income", "Un ingreso", "Una venta, un regalo… No toca lo gastado"],
];
const now = () =>
  new Intl.DateTimeFormat("es-ES", { timeZone: "Europe/Madrid", hour: "2-digit", minute: "2-digit" }).format(
    new Date(),
  );
export const CURRENCIES = ["EUR", "USD", "GBP", "CHF", "JPY", "PLN", "MXN"];

export function Editor({
  ctx,
  p,
  purchase,
  bill,
  charge,
  onPaid,
  onClose,
}: {
  ctx: Ctx;
  p?: Payment;
  purchase?: Payment;
  /** A credit card whose monthly bill is being written. */
  bill?: { last4: string; name: string };
  charge?: DirectCharge;
  /** Editing a purchase, "Me pagan su parte" adds that money instead of turning the purchase into it. */
  onPaid?: () => void;
  onClose: () => void;
}) {
  const settings = useLoad(ctx, "settings", () => api<Settings>("GET", "/settings"));
  const [arrives, setArrives] = useState(!!purchase || (!!p && came(p)));
  const [amount, setAmount] = useState(asText(p?.amount_cents ?? charge?.debit?.cents ?? null));
  const [currency, setCurrency] = useState(p?.currency ?? "EUR");
  const form = useId(),
    quick = !p && !arrives && !charge;
  return (
    <Sheet
      title={charge ? "Apuntar cargo" : `${p ? "Editar" : "Añadir"} ${arrives ? "cobro" : "pago"}`}
      tall={quick}
      onClose={onClose}
      above={quick && <Draft form={form} {...{ amount, setAmount, currency }} />}
    >
      {(p || charge?.debit?.cents != null) && hidden() ? (
        <Revealed show={ctx.reveal}>{null}</Revealed>
      ) : settings.data || charge ? (
        <Fields
          {...{ ctx, p, purchase, bill, charge, arrives, setArrives, amount, setAmount }}
          {...{ currency, setCurrency, form, quick, onPaid, onClose }}
          cards={settings.data?.cards ?? []}
        />
      ) : settings.error ? (
        <Failure text={settings.error} retry={settings.reload} />
      ) : (
        <Loading />
      )}
    </Sheet>
  );
}

type Amounts = { amount: string; setAmount: (v: string | ((v: string) => string)) => void; currency: string };
/** The paper ticket being written: it goes into the wallet once saved. */
function Draft({ form, amount, setAmount, currency }: Amounts & { form: string }) {
  const input = useRef<HTMLInputElement>(null),
    touch = !matchMedia("(hover: hover) and (pointer: fine)").matches;
  // With a real keyboard there is nothing to tap first. On a phone the keypad is already in sight.
  useEffect(() => {
    if (!touch) input.current?.focus();
    // eslint-disable-next-line react-hooks/exhaustive-deps -- focus only on mount
  }, []);
  return (
    <div className="draft">
      <label>
        Importe
        <span className="draft-money">
          <input
            ref={input}
            form={form}
            name="amount"
            inputMode={touch ? "none" : "decimal"}
            autoComplete="off"
            value={amount}
            onChange={e => setAmount(e.target.value)}
            placeholder="0,00"
          />
          <span aria-hidden="true">{currency === "EUR" ? "€" : currency}</span>
        </span>
      </label>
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
    {[..."123456789,0"].map(k => (
      <button
        type="button"
        key={k}
        aria-label={k === "," ? "Coma" : undefined}
        onClick={() => setAmount(v => press(v, k))}
      >
        {k}
      </button>
    ))}
    <button type="button" aria-label="Borrar la última cifra" onClick={() => setAmount(v => v.slice(0, -1))}>
      <Icon of="back" />
    </button>
  </div>
);

/** One tap for the category, the most used first. None is taken for granted. */
function Categories({ ctx, first }: { ctx: Ctx; first?: Category }) {
  const [chosen, setChosen] = useState<Category | "">(first ?? "");
  const use = useLoad(ctx, "use", () => api<Year>("GET", `/year/${today().slice(0, 4)}`));
  const count = (c: Category) => use.data?.categories.find(x => x.category === c)?.count ?? 0;
  const order =
    use.data || use.error
      ? [...CATEGORIES].sort((a, b) => Number(b === first) - Number(a === first) || count(b) - count(a))
      : [];
  return (
    <div className="strip-cats" role="group" aria-label="Categoría">
      <input type="hidden" name="category" value={chosen} />
      {order.map(c => (
        <button
          type="button"
          key={c}
          className={`coin c-${c}`}
          aria-pressed={chosen === c}
          onClick={() => setChosen(chosen === c ? "" : c)}
        >
          <span className="coin-disc">
            <Art of={c} />
          </span>
          <span>{NAME[c]}</span>
        </button>
      ))}
    </div>
  );
}

type Split = "half" | "percent" | "euros";
const SPLITS: [Split, string, string][] = [
  ["half", "Mitad", "Mitad"],
  ["percent", "%", "Porcentaje"],
  ["euros", "€", "Euros"],
];
/** "33,3" to hundredths of a percent. Null when it is not between 0 and 100. */
const percent = (text: string) => {
  const t = text.replace(/[\s%]/g, "").replace(",", ".");
  return /^\d{1,3}(\.\d{1,2})?$/.test(t) && +t <= 100 ? Math.round(+t * 100) : null;
};
/** The person's part in cents. An odd half cent is theirs. Null while something is missing. */
function partOf(total: number | null, split: Split, rate: string, mine: string) {
  if (split === "euros") return cents(mine);
  const h = split === "half" ? 5000 : percent(rate);
  return total === null || h === null ? null : Math.round((total * h) / 10000);
}

type FieldsProps = Amounts & {
  ctx: Ctx;
  p?: Payment;
  purchase?: Payment;
  bill?: { last4: string; name: string };
  charge?: DirectCharge;
  arrives: boolean;
  setArrives: (v: boolean) => void;
  setCurrency: (c: string) => void;
  form: string;
  quick: boolean;
  cards: Card[];
  onPaid?: () => void;
  onClose: () => void;
};
function Fields({
  ctx,
  p,
  purchase,
  bill,
  charge,
  arrives,
  setArrives,
  amount,
  setAmount,
  currency,
  setCurrency,
  form,
  quick,
  cards,
  onPaid,
  onClose,
}: FieldsProps) {
  const [more, setMore] = useState(false);
  const [shared, setShared] = useState(p?.mine_cents != null);
  // Only the euros are stored, so a saved part opens in euros.
  const [split, setSplit] = useState<Split>(p?.mine_cents != null ? "euros" : "half");
  const [rate, setRate] = useState("");
  const [mine, setMine] = useState(asText(p?.mine_cents ?? null));
  const [inEuros, setInEuros] = useState(asText(p?.eur_cents ?? null));
  const total = cents(currency === "EUR" ? amount : inEuros),
    part = partOf(total, split, rate, mine);
  const [out, setOut] = useState<Kind>(p && !came(p) ? p.kind : "purchase");
  const [into, setInto] = useState<Kind | null>(purchase ? "payback" : p && came(p) ? p.kind : null);
  const [of, setOf] = useState<Paid>(purchase ?? p?.purchase ?? null);
  const [method, setMethod] = useState(() => {
    if (charge) return "";
    if (bill) return billCard(cards, bill.last4) ?? "";
    if (p && !p.card_last4 && p.account_id !== null && !received(p)) return accountMethod(p.account_id);
    return p?.card_last4 ?? (p && !p.issues.includes("card") ? "" : (usualCard(cards) ?? ""));
  });
  const [at, setAt] = useState(p ? time(p.occurred_at) : purchase || bill || charge ? now() : "");
  const kind = arrives ? into : out,
    arrived = kind !== null && received({ kind });
  const bank = kind === "purchase" || kind === "refund";
  const selectedMethod = !bank && accountOfMethod(method) !== null ? "" : method;
  const currencies = CURRENCIES.includes(currency) ? CURRENCIES : [...CURRENCIES, currency];
  const turn = (v: boolean) => {
    setArrives(v);
    // Money goes into an account at an hour: without it, a balance set today would not know which came first.
    if (!p) setAt(t => (v ? t || now() : ""));
  };
  async function save(f: FormData) {
    try {
      await store(f);
    } catch (e) {
      // Whatever is wrong besides the amount is under "Más detalles".
      if (quick && cents(amount)) setMore(true);
      throw e;
    }
  }
  async function store(f: FormData) {
    const text = (n: string) => String(f.get(n) ?? "").trim();
    const need = (n: string, message: string) => {
      const v = cents(text(n));
      if (v === null || v === 0) throw new Error(message);
      return v;
    };
    if (!kind) throw new Error("Elige qué es lo que ha entrado");
    const amount_cents = need("amount", "Escribe el importe, por ejemplo 12,50");
    if (kind === "payback" && !of) throw new Error("Elige qué compra te están pagando");
    if (!text("date")) throw new Error(arrives ? "Pon el día en que entró" : "Pon el día del pago");
    const eur_cents =
      currency === "EUR" ? amount_cents : text("eur") ? need("eur", "Revisa el importe en euros") : null;
    let mine_cents: number | null = null;
    if (shared && !arrived) {
      if (eur_cents === null) throw new Error("Escribe el importe en euros para saber tu parte");
      mine_cents = partOf(eur_cents, split, rate, mine);
      if (mine_cents === null)
        throw new Error(split === "percent" ? "Escribe un porcentaje entre 0 y 100" : "Escribe tu parte en euros");
      if (mine_cents > eur_cents) throw new Error("Tu parte no puede ser mayor que el total");
    }
    const method = text("card"),
      bankId = accountOfMethod(method),
      atTime = text("time") || (!p && bankId !== null && text("date") === today() ? now() : "");
    const body: PaymentEdit = {
      occurred_at: atTime ? `${text("date")}T${atTime}:00` : text("date"),
      merchant: text("merchant"),
      kind,
      amount_cents,
      currency,
      eur_cents,
      mine_cents,
      card_last4: bankId === null ? method || null : null,
      category: (text("category") || null) as Category | null,
      note: text("note"),
      remember: f.has("remember"),
      purchase_id: kind === "payback" ? of!.id : null,
      account_id: charge?.account.id ?? (arrived ? +text("account") || null : bankId),
    };
    await api(p ? "PUT" : "POST", p ? `/payments/${p.id}` : "/payments", body);
    const draft = document.querySelector<HTMLElement>("dialog .draft");
    if (draft && /^(#\/(mes|bolsillos|historial).*)?$/.test(location.hash)) fly(draft).catch(() => {});
    onClose();
    ctx.changed({ text: p ? "Cambios guardados" : arrives ? "Cobro añadido" : "Pago añadido" });
  }
  const name = (
    <label>
      {kind === "payback" ? "Quién te paga (opcional)" : kind === "income" ? "De qué es" : "Comercio"}
      <input
        name="merchant"
        autoComplete="off"
        maxLength={120}
        defaultValue={p?.merchant ?? charge?.debit?.merchant ?? ""}
        placeholder={kind === "income" ? "Venta de la bici" : undefined}
      />
    </label>
  );
  const coin = (
    <label>
      Moneda
      <select value={currency} onChange={e => setCurrency(e.target.value)}>
        {currencies.map(c => (
          <option key={c}>{c}</option>
        ))}
      </select>
    </label>
  );
  const euros = currency !== "EUR" && (
    <label>
      En euros
      <input
        name="eur"
        inputMode="decimal"
        autoComplete="off"
        value={inEuros}
        onChange={e => setInEuros(e.target.value)}
      />
      <span className="meta">
        {shared && !arrived ? "Hace falta para saber tu parte." : "Si no lo sabes, déjalo vacío y quedará por revisar."}
      </span>
    </label>
  );
  const when = (
    <div className="pair">
      <label className="grow">
        Día
        <input type="date" name="date" defaultValue={p?.occurred_at.slice(0, 10) ?? today()} />
      </label>
      <label>
        Hora (opcional)
        <input type="time" name="time" value={at} onChange={e => setAt(e.target.value)} />
      </label>
    </div>
  );
  const remember = (
    <label className="check">
      <input type="checkbox" name="remember" />
      Recordar la categoría para este comercio
    </label>
  );
  const paidWith = !arrived && !charge && (
    <PaymentMethod
      ctx={ctx}
      cards={cards}
      previousCard={p?.card_last4}
      previousAccount={p?.account_id}
      allowBank={bank}
      value={selectedMethod}
      onChange={setMethod}
    />
  );
  const rest: ReactNode = (
    <>
      {!arrived && !charge && (
        <>
          {!arrives && (
            <label>
              Tipo
              <select value={out} onChange={e => setOut(e.target.value as Kind)}>
                {OUT.map(k => (
                  <option key={k} value={k}>
                    {KIND[k]}
                  </option>
                ))}
              </select>
            </label>
          )}
          <label className="check">
            <input type="checkbox" checked={shared} onChange={e => setShared(e.target.checked)} />
            {arrives ? "Solo una parte es mía" : "Es un gasto compartido"}
          </label>
          {shared && (
            <>
              <div className="seg way" role="group" aria-label="Tu parte">
                {SPLITS.map(([s, face, name]) => (
                  <button
                    type="button"
                    key={s}
                    aria-label={name}
                    aria-pressed={split === s}
                    onClick={() => setSplit(s)}
                  >
                    {face}
                  </button>
                ))}
              </div>
              {split === "percent" && (
                <label>
                  Tu porcentaje
                  <input
                    name="rate"
                    inputMode="decimal"
                    autoComplete="off"
                    placeholder="30"
                    value={rate}
                    onChange={e => setRate(e.target.value)}
                  />
                </label>
              )}
              {split === "euros" && (
                <label>
                  Tu parte en euros
                  <input
                    name="mine"
                    inputMode="decimal"
                    autoComplete="off"
                    value={mine}
                    onChange={e => setMine(e.target.value)}
                  />
                </label>
              )}
              {total !== null && part !== null && part <= total && (
                <p className="meta" role="status">
                  {arrives ? "Te tocan" : "Pagas"} <b>{eur(part)}</b> de {eur(total)}
                </p>
              )}
            </>
          )}
        </>
      )}
      {arrived && !charge && <AccountField ctx={ctx} value={p?.account_id ?? null} />}
      <label>
        Nota
        <textarea name="note" rows={2} maxLength={500} defaultValue={p?.note ?? ""} />
      </label>
    </>
  );
  return (
    <Form
      ctx={ctx}
      id={form}
      stay={quick}
      submit={charge ? "Guardar cargo" : p ? "Guardar cambios" : arrives ? "Añadir cobro" : "Añadir pago"}
      onSubmit={save}
    >
      {charge ? (
        <p className="meta">Se carga en {charge.account.name}.</p>
      ) : (
        <div className="seg way" role="group" aria-label="¿Ha salido o ha entrado?">
          {[false, true].map(v => (
            <button type="button" key={String(v)} aria-pressed={arrives === v} onClick={() => turn(v)}>
              {v ? "Ha entrado" : "Ha salido"}
            </button>
          ))}
        </div>
      )}
      {arrives && (
        <fieldset className="options">
          <legend>¿Qué es?</legend>
          {IN.map(([k, name, does]) => (
            <label key={k} className="option">
              <input
                type="radio"
                name="into"
                checked={into === k}
                onChange={() => (k === "payback" && onPaid ? onPaid() : setInto(k))}
              />
              <span>
                <b>{name}</b>
                <span className="meta">{does}</span>
              </span>
            </label>
          ))}
        </fieldset>
      )}
      {quick ? (
        <div className="quick">
          {bill && !arrives && <p className="meta">Recibo de {bill.name}: pon lo que te han cobrado.</p>}
          <Categories ctx={ctx} first={bill && "credito"} />
          <Keys setAmount={setAmount} />
          {name}
          {paidWith}
          <details open={more} onToggle={e => setMore(e.currentTarget.open)}>
            <summary>Más detalles</summary>
            <div className="stack">
              {coin}
              {euros}
              {when}
              {remember}
              {rest}
            </div>
          </details>
        </div>
      ) : (
        kind && (
          <>
            <div className="pair">
              <label className="grow">
                Importe
                <input
                  name="amount"
                  inputMode="decimal"
                  autoComplete="off"
                  value={amount}
                  onChange={e => setAmount(e.target.value)}
                  placeholder="0,00"
                  className="huge"
                />
              </label>
              {(!arrived || currency !== "EUR") && coin}
            </div>
            {euros}
            {kind === "payback" && (
              <PurchasePicker
                ctx={ctx}
                cents={currency === "EUR" ? cents(amount) : null}
                chosen={of}
                keep={p?.purchase?.id}
                self={p?.id}
                onPick={setOf}
              />
            )}
            {name}
            {when}
            {!arrived && (
              <>
                <label>
                  Categoría
                  <select name="category" defaultValue={p?.category ?? charge?.debit?.category ?? ""}>
                    <option value="">{NAME.none}</option>
                    {CATEGORIES.map(c => (
                      <option key={c} value={c}>
                        {NAME[c]}
                      </option>
                    ))}
                  </select>
                </label>
                {remember}
              </>
            )}
            {paidWith}
            {rest}
          </>
        )
      )}
    </Form>
  );
}

function PaymentMethod({
  ctx,
  cards,
  previousCard,
  previousAccount,
  allowBank,
  value,
  onChange,
}: {
  ctx: Ctx;
  cards: Card[];
  previousCard?: string | null;
  previousAccount?: number | null;
  allowBank: boolean;
  value: string;
  onChange: (value: string) => void;
}) {
  const { data, error, reload } = useLoad(ctx, String(allowBank), () =>
    allowBank ? api<NetWorth>("GET", "/networth?days=1") : Promise.resolve(null),
  );
  const usable = cards.filter(c => !c.archived || c.last4 === previousCard);
  const accounts = (data?.accounts ?? []).filter(a => a.money && (!a.closed || a.id === previousAccount));
  const historicalAccount = previousAccount ?? accountOfMethod(value);
  return (
    <div className="stack">
      <label>
        Método de pago
        <select name="card" value={value} onChange={e => onChange(e.target.value)}>
          {usable.map(c => (
            <option key={c.last4} value={c.last4}>
              {c.name}, {c.last4}
              {c.archived ? " (caducada)" : ""}
            </option>
          ))}
          {previousCard && !usable.some(c => c.last4 === previousCard) && (
            <option value={previousCard}>No seguida, {previousCard}</option>
          )}
          {allowBank && <BankOptions accounts={accounts} keep={historicalAccount} />}
          <option value="">{allowBank ? "Efectivo" : "Sin tarjeta"}</option>
        </select>
        {allowBank && !data && !error && (
          <span className="meta" role="status">
            Cargando cuentas…
          </span>
        )}
      </label>
      {allowBank && error && (
        <div className="notice bad" role="alert">
          <p>No se han podido cargar las cuentas.</p>
          <button type="button" className="btn" onClick={reload}>
            Reintentar
          </button>
        </div>
      )}
    </div>
  );
}
