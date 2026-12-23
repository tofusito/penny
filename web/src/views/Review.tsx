import { useEffect, useRef, useState, type ReactNode } from "react";
import { api, ApiError } from "../api";
import { Art, Coin } from "../art";
import type { Issue, Payment, Resolution, Settings } from "../contract";
import { asText, CATEGORIES, cents, dayTitle, eur, hidden, masked, merchantName, money, NAME, SOURCE, time } from "../format";
import { Empty, Failure, Form, Loading, useLoad, useOnce, type Ctx } from "../ui";
import { CURRENCIES } from "./payments";

const ORDER: Issue[] = ["duplicate", "amount", "fx", "card", "share", "category"];
const ASK: Record<Issue, string> = {
  duplicate: "¿Es el mismo pago?", amount: "¿Cuánto fue?", fx: "¿Cuánto fue en euros?",
  card: "¿Con qué pagaste?", share: "¿Qué parte de la devolución es tuya?", category: "¿A qué bolsillo va?",
};

export function Review({ ctx }: { ctx: Ctx }) {
  const { data, error, reload } = useLoad(ctx, "review", () => api<Payment[]>("GET", "/review"));
  const settings = useLoad(ctx, "settings", () => api<Settings>("GET", "/settings"));
  const [later, setLater] = useState<number[]>([]);
  const queue = data ? [...data.filter(p => !later.includes(p.id)), ...later.flatMap(id => data.filter(p => p.id === id))] : [];
  const p = queue[0];
  const issue = p && ORDER.find(i => p.issues.includes(i));
  // After answering, focus moves to the next question.
  const heading = useRef<HTMLHeadingElement>(null);
  const seen = useRef("");
  const key = p ? `${p.id}-${issue}` : "";
  useEffect(() => {
    if (seen.current && key !== seen.current) (heading.current ?? document.querySelector<HTMLElement>("main h1"))?.focus({ preventScroll: true });
    if (data) seen.current = key || "done";
  }, [key, data]);

  return (
    <>
      <div className="title"><h1 tabIndex={-1}>Por revisar</h1>{data && data.length > 0 && <span className="meta">{data.length === 1 ? "Queda uno" : `Quedan ${data.length}`}</span>}</div>
      {error && <Failure text={error} retry={reload} />}
      {!data ? !error && <Loading />
        : !p || !issue ? <Empty art={<Coin />} title="Todo al día"><p>No hay nada que revisar.</p><a className="btn" href="#/mes">Volver al mes</a></Empty>
        : <div className="deck" data-more={Math.min(2, queue.length - 1)}>
            <article key={key} className={`case c-${p.category ?? p.proposal?.category ?? "none"}`} aria-labelledby="ask">
              <div className="case-top">
                <Art of={p.category ?? p.proposal?.category ?? "none"} />
                <div><b>{merchantName(p)}</b><span>{dayTitle(p.occurred_at)} {time(p.occurred_at)}</span></div>
                <strong>{p.eur_cents !== null ? eur(p.eur_cents) : p.amount_cents !== null ? money(p.amount_cents, p.currency) : "Sin importe"}</strong>
              </div>
              <h2 id="ask" ref={heading} tabIndex={-1}>{ASK[issue]}</h2>
              <Answer ctx={ctx} p={p} issue={issue} settings={settings.data} settingsError={settings.error} />
            </article>
            {queue.length > 1 && <button className="link later" onClick={() => setLater([...later.filter(i => i !== p.id), p.id])}>Dejar para luego</button>}
          </div>}
    </>
  );
}

function Answer({ ctx, p, issue, settings, settingsError }: { ctx: Ctx; p: Payment; issue: Issue; settings?: Settings; settingsError: string }) {
  const [busy, once] = useOnce();
  const [remember, setRemember] = useState(false);
  const [currency, setCurrency] = useState(p.currency || "EUR");
  const [error, setError] = useState("");
  // Answered: the card stays shut until fresh data arrives, so a second tap cannot answer it twice.
  const [done, setDone] = useState(false);
  useEffect(() => setDone(false), [p]);

  const shut = busy || done;
  async function send(body: Resolution) {
    if (done) return;
    try {
      await api("POST", `/payments/${p.id}/resolve`, body);
      setDone(true);
      ctx.changed({ text: "action" in body && body.action === "not_mine" ? `${merchantName(p)} no cuenta: no es tuyo` : "Resuelto" });
    } catch (e) {
      if (e instanceof ApiError && e.status === 409) return ctx.changed({ text: "Ya estaba resuelto" });
      throw e;
    }
  }
  const tap = (body: Resolution) => done || once(async () => { setError(""); try { await send(body); } catch (e) { setError(ctx.fail(e)); } });
  const choice = (label: ReactNode, body: Resolution, cls = "") => <button className={"btn " + cls} aria-disabled={shut} onClick={() => tap(body)}>{label}</button>;
  const amountOf = (f: FormData, name: string) => { const v = cents(String(f.get(name) ?? "")); if (v === null || v === 0) throw new Error("Escribe un importe, por ejemplo 12,50"); return v; };
  const texts = p.receipts.filter(r => r.text);

  let body: ReactNode;
  if (issue === "duplicate") {
    const o = p.duplicate_of;
    const side = (title: string, date: string, merchant: string, value: number | null, sources: string[]) => (
      <div className="twin"><span className="meta">{title}</span><b>{merchant || "Comercio sin leer"}</b><strong>{value === null ? "Sin importe" : eur(value)}</strong><span>{dayTitle(date)} {time(date)}</span><span className="meta">{[...new Set(sources)].join(", ")}</span></div>
    );
    body = <>
      <div className="twins">
        {o && side("Ya estaba", o.occurred_at, o.merchant, o.eur_cents, o.sources.map(s => SOURCE[s]))}
        {side("Acaba de llegar", p.occurred_at, p.merchant, p.eur_cents, p.receipts.map(r => SOURCE[r.source]))}
      </div>
      <div className="choices">{choice("Es el mismo", { issue, action: "same" }, "pri")}{choice("Son dos", { issue, action: "different" })}</div>
    </>;
  } else if (issue === "category") {
    const proposed = p.proposal?.category;
    body = <>
      {proposed && <button className="btn pri proposal" aria-disabled={shut} onClick={() => tap({ issue, category: proposed, remember })}><Art of={proposed} /><span><b>{NAME[proposed]}</b><span>Lo propone tu asistente</span></span></button>}
      <div className="chips" role="group" aria-label="Bolsillos">{CATEGORIES.filter(c => c !== proposed).map(c => <button key={c} className={`pick c-${c}`} aria-disabled={shut} onClick={() => tap({ issue, category: c, remember })}><Art of={c} />{NAME[c]}</button>)}</div>
      {p.merchant && <label className="check"><input type="checkbox" checked={remember} onChange={e => setRemember(e.target.checked)} />Recordar para {p.merchant}</label>}
    </>;
  } else if (issue === "card" && settings && !settings.cards.length) {
    // Without cards there is nothing to compare with: adding them answers this by itself.
    body = <>
      <p>{p.card_last4 ? `Llegó con una tarjeta acabada en ${p.card_last4}. ` : ""}Añade tus tarjetas en Ajustes y aquí solo quedarán tus pagos.</p>
      <div className="choices col">
        <a className="btn pri" href="#/ajustes">Añadir mis tarjetas</a>
        {!p.card_last4 && choice("En efectivo, sin tarjeta", { issue, card_last4: null })}
      </div>
    </>;
  } else if (issue === "card") {
    body = settings ? <div className="choices col">
      {settings.cards.map(c => <button key={c.last4} className="btn" aria-disabled={shut} onClick={() => tap({ issue, card_last4: c.last4 })}>{c.name}, {c.last4} ({c.type === "credit" ? "crédito" : "débito"})</button>)}
      {choice("En efectivo, sin tarjeta", { issue, card_last4: null })}
    </div> : settingsError ? <p className="form-error">{settingsError}</p> : <Loading />;
  } else if (issue === "share") {
    body = <>
      <div className="choices">{choice("Toda es mía", { issue, mine_cents: null }, "pri")}</div>
      <Form ctx={ctx} submit="Guardar mi parte" onSubmit={async f => {
        const mine = amountOf(f, "mine");
        if (p.eur_cents !== null && mine > p.eur_cents) throw new Error("Tu parte no puede ser mayor que la devolución");
        await send({ issue, mine_cents: mine });
      }}><label>O solo una parte, en euros<input name="mine" inputMode="decimal" autoComplete="off" /></label></Form>
    </>;
  } else {
    body = <>
      {texts.map((r, i) => <figure key={i} className="received"><figcaption className="meta">{SOURCE[r.source]}</figcaption><blockquote>{masked(r.text)}</blockquote></figure>)}
      {issue === "amount" ? (
        <Form ctx={ctx} submit="Guardar importe" onSubmit={async f => {
          const amount_cents = amountOf(f, "amount");
          await send({ issue, amount_cents, currency, eur_cents: currency === "EUR" ? amount_cents : String(f.get("eur") ?? "").trim() ? amountOf(f, "eur") : null });
        }}>
          <div className="pair">
            <label className="grow">Importe<input name="amount" inputMode="decimal" autoComplete="off" className="huge" /></label>
            <label>Moneda<select value={currency} onChange={e => setCurrency(e.target.value)}>{(CURRENCIES.includes(currency) ? CURRENCIES : [currency, ...CURRENCIES]).map(c => <option key={c}>{c}</option>)}</select></label>
          </div>
          {currency !== "EUR" && <label>En euros (si lo sabes)<input name="eur" inputMode="decimal" autoComplete="off" /></label>}
        </Form>
      ) : (
        <Form ctx={ctx} submit="Guardar euros" onSubmit={async f => { await send({ issue: "fx", eur_cents: amountOf(f, "eur") }); }}>
          <label>Lo que te cobraron en euros{p.amount_cents !== null && ` por ${money(p.amount_cents, p.currency)}`}<input name="eur" inputMode="decimal" autoComplete="off" className="huge" defaultValue={hidden() ? "" : asText(p.eur_cents)} /></label>
        </Form>
      )}
    </>;
  }
  return (
    <>
      {body}
      <p className="form-error" role="alert">{error}</p>
      <button className="link not-mine" aria-disabled={shut} onClick={() => tap({ issue, action: "not_mine" })}>No es mío</button>
    </>
  );
}
