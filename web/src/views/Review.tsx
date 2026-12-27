import { useEffect, useRef, useState, type ReactNode } from "react";
import { api, ApiError } from "../api";
import { Art, Coin, Icon } from "../art";
import type { Category, Issue, NetWorth, Payment, Resolution, Settings, Year } from "../contract";
import {
  inCash,
  usualCard,
  asText,
  CATEGORIES,
  cents,
  dayTitle,
  eur,
  hidden,
  look,
  masked,
  merchantName,
  money,
  NAME,
  plain,
  received,
  shortDate,
  SOURCE,
  time,
  today,
  whyNot,
} from "../format";
import { Page } from "../frame";
import { toss } from "../flights";
import { Empty, Failure, Form, Loading, useLoad, useOnce, type Ctx } from "../ui";
import { MiniCard, MiniCash } from "./cards";
import { CURRENCIES } from "./editor";
import { type Opened } from "./payments";
import { Picker } from "./Picker";
import { PurchasePicker } from "./received";

type Listed = { items: Payment[]; next: string | null };
/** What was just answered, to show it and take it back. */
type Answered = { p: Payment; same: boolean };

const ORDER: Issue[] = ["duplicate", "amount", "fx", "card", "share", "purchase", "category"];
const ASK: Record<Issue, string> = {
  duplicate: "¿Es el mismo pago?",
  amount: "¿Cuánto fue?",
  fx: "¿Cuánto fue en euros?",
  card: "¿Con qué pagaste?",
  share: "¿Qué parte de la devolución es tuya?",
  purchase: "¿De qué compra es este dinero?",
  category: "¿En qué categoría va?",
};
const MISSING: Record<Issue, string> = {
  duplicate: "Puede estar repetido",
  amount: "Falta el importe",
  fx: "Faltan los euros",
  card: "Falta saber cómo se pagó",
  share: "Falta tu parte",
  purchase: "Falta la compra",
  category: "Falta la categoría",
};
const first = (p: Payment) => ORDER.find(i => p.issues.includes(i));
/** Card and pocket are asked together: two taps on one screen instead of two screens. */
const together = (p: Payment, s?: Settings) =>
  first(p) === "card" && p.issues.includes("category") && !!s?.cards.some(c => !c.archived);
const total = (p: Payment) =>
  p.eur_cents !== null ? eur(p.eur_cents) : p.amount_cents !== null ? money(p.amount_cents, p.currency) : "Sin importe";

export function Review({ ctx, setOpen }: { ctx: Ctx; setOpen: (o: Opened) => void }) {
  const { data, error, reload } = useLoad(ctx, "review", () => api<Payment[]>("GET", "/review"));
  const settings = useLoad(ctx, "settings", () => api<Settings>("GET", "/settings"));
  // The one on screen stays put when new payments arrive on top.
  const [at, setAt] = useState<number | null>(null);
  const [answered, setAnswered] = useState<Answered | null>(null);
  const [all, setAll] = useState(false);
  // Most used this year first. Read once per visit, so that nothing moves under the finger after an answer.
  const use = useLoad(ctx, "use", () => api<Year>("GET", `/year/${today().slice(0, 4)}`));
  const order = useRef<Category[]>(null);
  // eslint-disable-next-line react-hooks/refs -- order is computed once per visit so nothing moves under the finger
  if (!order.current && (use.data || use.error)) {
    const count = (c: Category) => use.data?.categories.find(x => x.category === c)?.count ?? 0;
    order.current = [...CATEGORIES].sort((a, b) => count(b) - count(a));
  }
  const p = data?.find(x => x.id === at) ?? data?.[0];
  // Only fresh data moves it: one just taken back is not in the old list yet.
  useEffect(() => {
    // eslint-disable-next-line react-hooks/set-state-in-effect -- keep the payment on screen when new ones arrive
    if (p) setAt(p.id);
    // eslint-disable-next-line react-hooks/exhaustive-deps -- only fresh data moves it
  }, [data]);
  const issue = p && first(p);
  // After answering, focus moves to the next question.
  const heading = useRef<HTMLHeadingElement>(null);
  const card = useRef<HTMLElement>(null);
  const deck = useRef<HTMLDivElement>(null);
  const seen = useRef("");
  const key = p ? `${p.id}-${issue}` : "";
  // eslint-disable-next-line react-hooks/refs -- order is written once, during render, above
  const ready = data && (settings.data || settings.error) && order.current;
  useEffect(() => {
    if (!ready) return;
    if (seen.current && key !== seen.current) {
      // The desktop sheet scrolls independently; on phones the document scrolls.
      deck.current?.closest(".board")?.scrollTo({ top: 0, behavior: "instant" });
      window.scrollTo({ top: 0, behavior: "instant" });
      (heading.current ?? deck.current?.querySelector<HTMLElement>(".empty h2"))?.focus({ preventScroll: true });
    }
    seen.current = key || "done";
    // eslint-disable-next-line react-hooks/refs, react-hooks/exhaustive-deps -- run only when the question changes or the view becomes ready
  }, [key, !ready]);
  const show = (id: number) => setAt(id);
  const rest = data?.filter(x => x !== p) ?? [];
  const short = rest.length > 6 && !all;

  return (
    <Page
      ctx={ctx}
      left={
        <>
          <h1 tabIndex={-1}>Por revisar</h1>
          {data && data.length > 0 && (
            <span className="meta">{data.length === 1 ? "Queda uno" : `Quedan ${data.length}`}</span>
          )}
        </>
      }
    >
      {error && <Failure text={error} retry={reload} />}
      <div className="deck" ref={deck}>
        {answered && data && !data.some(x => x.id === answered.p.id) && (
          <Last
            key={answered.p.id}
            ctx={ctx}
            of={answered}
            settings={settings.data}
            setOpen={setOpen}
            back={() => {
              setAnswered(null);
              show(answered.p.id);
            }}
          />
        )}
        {/* eslint-disable-next-line react-hooks/refs -- ready includes order, written once during render */}
        {!ready ? (
          !error && <Loading />
        ) : !p || !issue ? (
          <Empty art={<Coin />} title="Todo al día" focusable>
            <p>No hay nada que revisar.</p>
            <a className="btn" href="#/mes">
              Volver al mes
            </a>
          </Empty>
        ) : (
          <div className={"stacked" + (rest.length > 1 ? " three" : rest.length ? " two" : "")}>
            <article key={key} ref={card} className={`case c-${look(p)}`} aria-labelledby="ask">
              <div className="case-top" id={`payment-${p.id}`}>
                <Art of={look(p)} />
                <div>
                  <b>{merchantName(p)}</b>
                  <time dateTime={p.occurred_at}>
                    {shortDate(p.occurred_at)}
                    {time(p.occurred_at) && ` · ${time(p.occurred_at)}`}
                  </time>
                </div>
                <strong>
                  {look(p) === "in" && p.eur_cents !== null ? "+" : ""}
                  {total(p)}
                </strong>
              </div>
              <h2 id="ask" ref={heading} tabIndex={-1} aria-describedby={`payment-${p.id}`}>
                {together(p, settings.data) ? "¿Cómo lo apunto?" : ASK[issue]}
              </h2>
              <Answer
                ctx={ctx}
                // eslint-disable-next-line react-hooks/refs -- order is written once during render
                order={order.current!}
                p={p}
                issue={issue}
                settings={settings.data}
                settingsError={settings.error}
                onDone={same => {
                  if (card.current) toss(card.current);
                  setAnswered({ p, same });
                }}
              />
            </article>
          </div>
        )}
        {ready && rest.length > 0 && (
          <section className="waiting" aria-labelledby="waiting">
            <h2 id="waiting">También esperan</h2>
            <ul className="rows">
              {(short ? rest.slice(0, 5) : rest).map(x => (
                <li key={x.id}>
                  <button className="row" onClick={() => show(x.id)}>
                    <span className={`chip c-${look(x)}`}>
                      <Art of={look(x)} />
                    </span>
                    <span className="row-main">
                      <b>{merchantName(x)}</b>
                      <span className="meta">{dayTitle(x.occurred_at)}</span>
                      <span className="why">
                        {together(x, settings.data) ? "Faltan la tarjeta y la categoría" : MISSING[first(x)!]}
                      </span>
                    </span>
                    <span className="row-money">
                      <b>{total(x)}</b>
                    </span>
                  </button>
                </li>
              ))}
            </ul>
            {short && (
              <button className="btn more" onClick={() => setAll(true)}>
                Ver los {rest.length}
              </button>
            )}
          </section>
        )}
      </div>
    </Page>
  );
}

/** The payment just answered, read back from the server so it always tells what was really stored. */
function Last({
  ctx,
  of,
  settings,
  setOpen,
  back,
}: {
  ctx: Ctx;
  of: Answered;
  settings?: Settings;
  setOpen: (o: Opened) => void;
  back: () => void;
}) {
  const [busy, once] = useOnce();
  const { data: p } = useLoad(ctx, `last-${of.p.id}`, async () => {
    if (of.same) return null;
    // By its number: «Cambiar» may give it another shop or month.
    try {
      return await api<Payment>("GET", `/payments/${of.p.id}`);
    } catch (e) {
      if (e instanceof ApiError && e.status === 404) return null;
      throw e;
    }
  });
  const run = (f: () => Promise<unknown>) =>
    once(async () => {
      try {
        await f();
      } catch (e) {
        ctx.say({ text: ctx.fail(e), bad: true });
      }
    });
  if (of.same)
    return (
      <div className="last">
        <p role="status">
          <b>{merchantName(of.p)}</b>
          <span>Era el mismo: cuenta una sola vez</span>
        </p>
      </div>
    );
  const rule = p?.merchant ? settings?.rules.find(r => plain(r.merchant) === plain(p.merchant)) : undefined;
  const always = !!p?.category && rule?.category === p.category;
  const card = p && settings?.cards.find(c => c.last4 === p.card_last4)?.name;
  const how = card
    ? `, con ${card}`
    : p?.account_id != null && !p.card_last4
      ? ", con cargo en cuenta"
      : p && inCash(p)
        ? ", en efectivo"
        : "";
  return (
    <div className={`last c-${p ? look(p) : "none"}`}>
      {p && (
        <>
          <p role="status">
            <b>{merchantName(p)}</b>
            <span>
              {p.counts
                ? `${p.kind === "refund" ? "Devolución de " : ""}${eur(p.own_cents ?? 0)} en ${p.category ? NAME[p.category] : NAME.none}${how}`
                : whyNot(p) ||
                  (p.purchase
                    ? `Te pagan ${eur(p.eur_cents ?? 0)} de ${merchantName(p.purchase)}`
                    : `Han entrado ${eur(p.eur_cents ?? 0)}`)}
            </span>
          </p>
          <div>
            {p.counts && p.category && p.merchant && settings && (
              <button
                className={always ? "btn pri" : "btn"}
                aria-pressed={always}
                aria-disabled={busy}
                aria-label={`Siempre ${p.merchant} en ${NAME[p.category]}`}
                onClick={() =>
                  run(async () => {
                    await (always
                      ? api("DELETE", `/rules/${rule!.id}`)
                      : api("PUT", "/rules", { merchant: p.merchant, category: p.category }));
                    ctx.changed();
                  })
                }
              >
                {always && <Icon of="check" />}
                {always ? "Regla guardada" : "Siempre así"}
              </button>
            )}
            {p.excluded === "person" ? (
              <button
                className="btn"
                aria-disabled={busy}
                onClick={() =>
                  run(async () => {
                    await api("POST", `/payments/${p.id}/mine`);
                    back();
                    ctx.changed();
                  })
                }
              >
                Sí es mío
              </button>
            ) : (
              <button className="btn" onClick={() => setOpen({ mode: "edit", p })}>
                Cambiar
              </button>
            )}
          </div>
        </>
      )}
    </div>
  );
}

type Method = Extract<Resolution, { issue: "card" }>;

function Answer({
  ctx,
  order,
  p,
  issue,
  settings,
  settingsError,
  onDone,
}: {
  ctx: Ctx;
  order: Category[];
  p: Payment;
  issue: Issue;
  settings?: Settings;
  settingsError: string;
  onDone: (same: boolean) => void;
}) {
  const [busy, once] = useOnce();
  const [currency, setCurrency] = useState(p.currency || "EUR");
  const [error, setError] = useState("");
  // Answered: the card stays shut until fresh data arrives, so a second tap cannot answer it twice.
  const [done, setDone] = useState(false);
  // eslint-disable-next-line react-hooks/set-state-in-effect -- fresh data reopens the card
  useEffect(() => setDone(false), [p]);

  // Card and pocket together. The usual card is already chosen; null is cash.
  const both = together(p, settings);
  const [picked, setPicked] = useState<Method>();
  const [direct, setDirect] = useState("");
  const accounts = useLoad(ctx, issue === "card" ? "review-accounts" : "no-accounts", async () =>
    issue === "card" ? (await api<NetWorth>("GET", "/networth?days=1")).accounts.filter(a => a.money && !a.closed) : [],
  );
  const cards = settings?.cards.filter(c => !c.archived) ?? [];
  // The card is already stored and only the pocket failed: a retry must not touch it.
  const [cardSaved, setCardSaved] = useState(false);
  const asksHistory = !!p.merchant && !received(p) && (issue === "card" || issue === "category");
  const { data: before } = useLoad(ctx, `before-${asksHistory ? p.merchant : ""}`, async () =>
    !asksHistory
      ? []
      : (await api<Listed>("GET", `/payments?${new URLSearchParams({ q: p.merchant })}`)).items.filter(
          x => x.id !== p.id && !x.excluded && !x.issues.length && plain(x.merchant) === plain(p.merchant),
        ),
  );
  const lastCard = before?.find(x => cards.some(c => c.last4 === x.card_last4))?.card_last4 ?? undefined;
  const usualPocket = before?.find(x => x.category)?.category ?? undefined;
  const usual = usualCard(cards);
  const method: Method = picked ?? { issue: "card", card_last4: usual };
  const last4 = "card_last4" in method ? method.card_last4 : undefined;

  const shut = busy || done;
  const already = () => ctx.changed({ text: "Ya estaba resuelto" });
  const gone = (e: unknown) => e instanceof ApiError && e.status === 409;
  const post = (body: Resolution) => api("POST", `/payments/${p.id}/resolve`, body);
  const finish = (same = false) => {
    setDone(true);
    onDone(same);
    ctx.changed();
  };
  async function send(body: Resolution) {
    if (done) return;
    try {
      await post(body);
    } catch (e) {
      if (gone(e) && !("account_id" in body)) return already();
      throw e;
    }
    finish("action" in body && body.action === "same");
  }
  const guarded = (f: () => Promise<void>) => {
    if (!done)
      once(async () => {
        setError("");
        try {
          await f();
        } catch (e) {
          setError(ctx.fail(e));
        }
      });
  };
  const tap = (body: Resolution) => guarded(() => send(body));
  const saveBoth = (category: Category, remember: boolean) =>
    guarded(async () => {
      try {
        if (!cardSaved) {
          await post(method);
          setPicked(method);
          setCardSaved(true);
        }
        await post({ issue: "category", category, remember });
      } catch (e) {
        if (gone(e) && (cardSaved || !("account_id" in method))) return already();
        throw e;
      }
      finish();
    });
  const pickCard = (last4: string | null) => {
    if (shut || cardSaved) return;
    const body: Method = { issue: "card", card_last4: last4 };
    if (!both) return tap(body);
    setDirect("");
    setPicked(body);
  };
  const accountChoice = (id: string) => {
    setDirect(id);
    if (both) setPicked(id ? { issue: "card", account_id: Number(id) } : undefined);
  };
  const pickPocket = (category: Category, remember = false) => {
    if (shut) return;
    if (!both) return tap({ issue: "category", category, remember });
    saveBoth(category, remember);
  };
  const choice = (label: ReactNode, body: Resolution, cls = "") => (
    <button className={"btn " + cls} aria-disabled={shut} onClick={() => tap(body)}>
      {label}
    </button>
  );
  const amountOf = (f: FormData, name: string) => {
    const v = cents(String(f.get(name) ?? ""));
    if (v === null || v === 0) throw new Error("Escribe un importe, por ejemplo 12,50");
    return v;
  };
  const texts = p.receipts.filter(r => r.text);

  const proposed = p.proposal?.category;
  const canRemember =
    !!p.merchant.trim() && settings && !settings.rules.some(rule => plain(rule.merchant) === plain(p.merchant));
  const pressed = (on: boolean) => (both ? { "aria-pressed": on } : {});
  const ways = [
    ...cards.map(c => ({ last4: c.last4 as string | null, name: c.name, face: <MiniCard c={c} /> })),
    { last4: null, name: "Efectivo", face: <MiniCash /> },
  ];
  const main = ways.find(w => w.last4 === usual)!;
  const wallet = (
    <div className="wallet" role="group" aria-label="Con qué pagaste">
      {ways
        .filter(w => both || w !== main)
        .map(w => (
          <button
            key={w.last4 ?? "cash"}
            className="pay"
            {...pressed(last4 === w.last4)}
            aria-disabled={shut || cardSaved}
            onClick={() => pickCard(w.last4)}
          >
            {w.face}
            <span>
              {w.name}
              {w.last4 && <span className="sr"> {w.last4}</span>}
              {w.last4 && lastCard === w.last4 && <span className="usual">Última vez</span>}
            </span>
          </button>
        ))}
    </div>
  );
  const bank = (
    <details className="account-fold">
      <summary>Se cargó directamente en una cuenta</summary>
      <div className="account-fold-body">
        {accounts.error && <Failure text={accounts.error} retry={accounts.reload} />}
        {!accounts.stale &&
          accounts.data &&
          (accounts.data.length ? (
            <label>
              Cuenta del cargo
              <select value={direct} disabled={shut || cardSaved} onChange={e => accountChoice(e.target.value)}>
                <option value="">Elige una cuenta</option>
                {accounts.data.map(a => (
                  <option key={a.id} value={a.id}>
                    {a.name}
                  </option>
                ))}
              </select>
            </label>
          ) : (
            <p className="meta">
              Añade una cuenta en <a href="#/ahorro">Ahorro</a>.
            </p>
          ))}
        {(!accounts.data || accounts.stale) && !accounts.error && <Loading />}
        {!both &&
          direct &&
          accounts.data?.some(a => String(a.id) === direct) &&
          choice("Confirmar cuenta", { issue: "card", account_id: Number(direct) }, "pri")}
      </div>
    </details>
  );
  const pockets = (
    <>
      {proposed && (
        <div className="suggested" role="group" aria-label={`Sugerencia: ${NAME[proposed]}`}>
          <button className="btn pri proposal" aria-disabled={shut} onClick={() => pickPocket(proposed)}>
            <Art of={proposed} />
            <span>
              <b>{NAME[proposed]}</b>
              <span>Lo propone tu asistente</span>
            </span>
            <Icon of="check" />
          </button>
          {canRemember && (
            <button className="btn remember" aria-disabled={shut} onClick={() => pickPocket(proposed, true)}>
              Guardar y recordar para este comercio
            </button>
          )}
        </div>
      )}
      <Picker
        order={order.filter(c => c !== proposed)}
        usual={usualPocket}
        pressed={pressed}
        shut={shut}
        pick={pickPocket}
      />
    </>
  );

  let body: ReactNode;
  if (issue === "duplicate") {
    const o = p.duplicate_of;
    // Only what differs is worth reading twice.
    const alike = o?.eur_cents === p.eur_cents && plain(o?.merchant ?? "") === plain(p.merchant);
    const side = (title: string, date: string, merchant: string, value: number | null, sources: string[]) => (
      <div className="twin">
        <span className="meta">{title}</span>
        {!alike && (
          <>
            <b>{merchant || "Comercio sin leer"}</b>
            <strong>{value === null ? "Sin importe" : eur(value)}</strong>
          </>
        )}
        <b>
          {dayTitle(date)} {time(date)}
        </b>
        <span>{[...new Set(sources)].join(", ")}</span>
      </div>
    );
    body = (
      <>
        {o && <p>{apart(o, p)}</p>}
        <div className="twins">
          {o &&
            side(
              "Ya estaba",
              o.occurred_at,
              o.merchant,
              o.eur_cents,
              o.sources.map(s => SOURCE[s]),
            )}
          {side(
            "Acaba de llegar",
            p.occurred_at,
            p.merchant,
            p.eur_cents,
            p.receipts.map(r => SOURCE[r.source]),
          )}
        </div>
        <div className="choices">
          {choice("Es el mismo", { issue, action: "same" }, "pri")}
          {choice("Son dos", { issue, action: "different" })}
        </div>
      </>
    );
  } else if (issue === "category") {
    body = pockets;
  } else if (issue === "card" && settings && !cards.length) {
    // Without cards there is nothing to compare with: adding them answers this by itself.
    body = (
      <>
        <p>
          {p.card_last4 ? `Llegó con una tarjeta acabada en ${p.card_last4}. ` : ""}Puedes añadir tus tarjetas en
          Ahorro.
        </p>
        <div className="choices col">
          <a className="btn pri" href="#/ahorro/tarjetas">
            Añadir mis tarjetas
          </a>
          {!p.card_last4 && choice("Fue en efectivo", { issue, card_last4: null })}
        </div>
        {bank}
      </>
    );
  } else if (issue === "card") {
    body = !settings ? (
      settingsError ? (
        <p className="form-error">{settingsError}</p>
      ) : (
        <Loading />
      )
    ) : !both ? (
      <>
        <button className="btn pri proposal" aria-disabled={shut} onClick={() => pickCard(main.last4)}>
          {main.face}
          <span>
            <b>{main.name}</b>
            <span>
              {main.last4 && <span className="sr">{main.last4}, </span>}
              Por defecto
            </span>
          </span>
        </button>
        {wallet}
        {bank}
        <a href="#/ahorro/tarjetas">Gestionar tarjetas</a>
      </>
    ) : (
      <>
        <h3 id="wallet">Tarjeta</h3>
        {wallet}
        {bank}
        <a href="#/ahorro/tarjetas">Gestionar tarjetas</a>
        <h3 id="pockets">Categoría</h3>
        {pockets}
      </>
    );
  } else if (issue === "share") {
    body = (
      <>
        <div className="choices">{choice("Toda es mía", { issue, mine_cents: null }, "pri")}</div>
        <Form
          ctx={ctx}
          submit="Guardar mi parte"
          onSubmit={async f => {
            const mine = amountOf(f, "mine");
            if (p.eur_cents !== null && mine > p.eur_cents)
              throw new Error("Tu parte no puede ser mayor que la devolución");
            await send({ issue, mine_cents: mine });
          }}
        >
          <label>
            O solo una parte, en euros
            <input name="mine" inputMode="decimal" autoComplete="off" />
          </label>
        </Form>
      </>
    );
  } else if (issue === "purchase") {
    body = (
      <>
        <p>Elígela y pasará a contar solo tu parte.</p>
        <PurchasePicker
          ctx={ctx}
          cents={p.eur_cents}
          chosen={null}
          shut={shut}
          onPick={of => of && tap({ issue, purchase_id: of.id })}
        />
        <div className="choices">{choice("No es de ninguna, es un ingreso", { issue, purchase_id: null })}</div>
      </>
    );
  } else {
    body = (
      <>
        {texts.map((r, i) => (
          <figure key={i} className="received">
            <figcaption className="meta">{SOURCE[r.source]}</figcaption>
            <blockquote>{masked(r.text)}</blockquote>
          </figure>
        ))}
        {issue === "amount" ? (
          <Form
            ctx={ctx}
            submit="Guardar importe"
            onSubmit={async f => {
              const amount_cents = amountOf(f, "amount");
              await send({
                issue,
                amount_cents,
                currency,
                eur_cents:
                  currency === "EUR" ? amount_cents : String(f.get("eur") ?? "").trim() ? amountOf(f, "eur") : null,
              });
            }}
          >
            <div className="pair">
              <label className="grow">
                Importe
                <input name="amount" inputMode="decimal" autoComplete="off" className="huge" />
              </label>
              <label>
                Moneda
                <select value={currency} onChange={e => setCurrency(e.target.value)}>
                  {(CURRENCIES.includes(currency) ? CURRENCIES : [currency, ...CURRENCIES]).map(c => (
                    <option key={c}>{c}</option>
                  ))}
                </select>
              </label>
            </div>
            {currency !== "EUR" && (
              <label>
                En euros (si lo sabes)
                <input name="eur" inputMode="decimal" autoComplete="off" />
              </label>
            )}
          </Form>
        ) : (
          <Form
            ctx={ctx}
            submit="Guardar euros"
            onSubmit={async f => {
              await send({ issue: "fx", eur_cents: amountOf(f, "eur") });
            }}
          >
            <label>
              Lo que te cobraron en euros{p.amount_cents !== null && ` por ${money(p.amount_cents, p.currency)}`}
              <input
                name="eur"
                inputMode="decimal"
                autoComplete="off"
                className="huge"
                defaultValue={hidden() ? "" : asText(p.eur_cents)}
              />
            </label>
          </Form>
        )}
      </>
    );
  }
  return (
    <>
      {body}
      <p className="form-error" role="alert">
        {error}
      </p>
      <button
        className="link not-mine"
        aria-disabled={shut}
        onClick={() => tap({ issue: cardSaved ? "category" : issue, action: "not_mine" })}
      >
        No es mío, no lo cuentes
      </button>
    </>
  );
}

/** Why two payments look the same, in one sentence. */
function apart(
  a: { occurred_at: string; eur_cents: number | null },
  b: { occurred_at: string; eur_cents: number | null },
) {
  const same = a.eur_cents !== null && a.eur_cents === b.eur_cents ? "Mismo importe" : "Se parecen";
  if (a.occurred_at.slice(0, 10) !== b.occurred_at.slice(0, 10)) return `${same}, en días distintos.`;
  if (!time(a.occurred_at) || !time(b.occurred_at)) return `${same}, el mismo día.`;
  const minutes = Math.round(Math.abs(Date.parse(a.occurred_at) - Date.parse(b.occurred_at)) / 6e4);
  if (minutes >= 60) return `${same}, el mismo día a distinta hora.`;
  return `${same}, ${minutes < 1 ? "a la misma hora" : minutes === 1 ? "con un minuto de diferencia" : `con ${minutes} minutos de diferencia`}.`;
}
