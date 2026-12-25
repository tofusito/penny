/* What came in each month, dealt out: the parts set aside, and what is left for the person in the wallet. */
import { useEffect, useRef, useState } from "react";
import { api } from "../api";
import { Icon } from "../art";
import type { Account, NetWorth, Payroll, PayrollMonth } from "../contract";
import { cents, eur, hidden, monthName, monthTitle, shiftMonth, today } from "../format";
import { deal } from "../flights";
import { Page, Wallet, type Slip } from "../frame";
import { useRoomy } from "../layers";
import { Failure, Loading, Revealed, useLoad, type Ctx } from "../ui";
import { MonthPicker } from "./MonthView";
import { PaydayBlock } from "./payday";

type Part = { id: number; name: string; text: string; account: number | null; until: string | null };
type Written = { received: string; parts: Part[] };

let ids = 0;
const digits = new Intl.NumberFormat("es-ES", { minimumFractionDigits: 2, useGrouping: true });
/** An amount as it is written in its box: "2.000,00". */
const shown = (c: number | null) => (c === null ? "" : digits.format(c / 100));
const blank = (): Part => ({ id: ++ids, name: "", text: "", account: null, until: null });
/** Nothing written is zero and "12," is still being typed; null is not an amount. */
const read = (text: string) => {
  const t = text.trim().replace(/[.,]$/, "");
  return t ? cents(t) : 0;
};
const tidy = (text: string) => {
  const c = read(text);
  return text.trim() && c !== null ? shown(c) : text;
};
const written = (p: Payroll): Written => ({
  received: shown(p.received_cents),
  parts: p.parts.length
    ? p.parts.map(x => ({ id: ++ids, name: x.name, text: shown(x.cents), account: x.account_id, until: x.until }))
    : [blank()],
});
/** Null while an amount cannot be read. */
const toSave = (w: Written): Payroll | null => {
  const value = (text: string) => (text.trim() ? read(text) : null);
  if ([w.received, ...w.parts.map(p => p.text)].some(t => read(t) === null)) return null;
  return {
    received_cents: value(w.received),
    parts: w.parts
      .filter(p => p.name.trim() || p.text.trim())
      .map(p => ({ name: p.name.trim(), cents: value(p.text), account_id: p.account, until: p.until })),
  };
};
const written4 = (p: Payroll) => JSON.stringify(p.parts.map(x => [x.name, x.cents, x.account_id, x.until]));
const same = (a: Payroll, b: Payroll) => a.received_cents === b.received_cents && written4(a) === written4(b);

/** What each month still has to save. It outlives the page: a failed save is never thrown away. */
const unsaved = new Map<string, Written>();
/** Grows with every change to a month, so an answer from before it is not shown over it. */
const turns = new Map<string, number>();
const turnOf = (month: string) => turns.get(month) ?? 0;
const bump = (month: string) => turns.set(month, turnOf(month) + 1);
/** One save after another, also when the person leaves and comes back in between. */
let saving: Promise<unknown> = Promise.resolve();
/** Saves what the month has pending. False when there is nothing that can be saved. */
async function store(month: string) {
  const w = unsaved.get(month),
    body = w && toSave(w);
  if (!body) return false;
  unsaved.delete(month);
  bump(month);
  const sent = saving.catch(() => {}).then(() => api("PUT", `/payroll/${month}`, body, true));
  saving = sent;
  try {
    await sent;
    return true;
  } catch (e) {
    // Something newer may be waiting already: that one wins.
    if (!unsaved.has(month)) unsaved.set(month, w);
    throw e;
  }
}

const MONTH = /^\d{4}-(0[1-9]|1[0-2])$/;
const COLOURS = 8;

export function PayrollView({ ctx, sub }: { ctx: Ctx; sub: string | null }) {
  const current = today().slice(0, 7),
    next = shiftMonth(current, 1);
  const month = sub && MONTH.test(sub) && sub <= next ? sub : current;
  const [now, setNow] = useState<{ month: string; w: Written } | null>(null);
  const [state, setState] = useState<{ month: string; is: "saving" | "failed"; error?: string } | null>(null);
  const [fixing, setFixing] = useState<string | null>(null);
  /** The figure waits for the pay the first time it is dealt. */
  const [due, setDue] = useState(true);
  /** What came in is half written. */
  const [typing, setTyping] = useState(false);
  /** The month on show, or none once the page is left. */
  const at = useRef<string | null>(null);
  const live = useRef(now),
    timer = useRef(0),
    list = useRef<HTMLFieldSetElement>(null),
    strip = useRef<HTMLDivElement>(null),
    dealt = useRef<string | null>(null),
    roomy = useRoomy();

  const load = useLoad(ctx, "payroll-" + month, async () => {
    await saving.catch(() => {});
    const at = turnOf(month);
    return { at, month, data: await api<PayrollMonth>("GET", `/payroll/${month}`) };
  });
  const reload = load.reload;
  const worth = useLoad(ctx, "pay-accounts", () => api<NetWorth>("GET", "/networth?days=1"));
  const accounts = (worth.data?.accounts ?? []).filter(a => a.money);
  /** The part whose destination and end are on show. */
  const [more, setMore] = useState<number | null>(null);
  const about = load.data?.month === month ? load.data.data : null;
  // The wallet keeps the months it holds while another one is read.
  const months = load.data?.data.months ?? [];

  const show = (w: Written) => {
    live.current = { month, w };
    setNow(live.current);
  };
  useEffect(() => {
    const kept = unsaved.get(month);
    // What was being written here wins over what was read.
    if (kept) {
      if (live.current?.w !== kept) show(kept);
      return;
    }
    if (load.data?.month !== month || load.data.at !== turnOf(month)) return;
    const mine = live.current?.month === month ? toSave(live.current.w) : null;
    if (!mine || !same(mine, load.data.data)) show(written(load.data.data));
    // eslint-disable-next-line react-hooks/exhaustive-deps -- only a new answer or another month brings something to show
  }, [load.data, month]);

  async function save(which = month) {
    clearTimeout(timer.current);
    if (!unsaved.has(which)) return;
    setState({ month: which, is: "saving" });
    try {
      if (!(await store(which)) || at.current !== which) return setState(null);
      setState(null);
      if (!unsaved.has(which)) reload();
    } catch (e) {
      const error = ctx.fail(e);
      setState({ month: which, is: "failed", error });
      // Already looking at something else: the notice goes after them.
      if (at.current !== which)
        ctx.say({ text: `No se ha guardado la nómina de ${monthName(which)}`, bad: true, undo: () => store(which) });
      throw e;
    }
  }
  const flush = (which: string) => void save(which).catch(() => {});
  useEffect(() => {
    at.current = month;
    // Anything that could not be saved before is tried again on coming back, to the page or to the app.
    const again = setTimeout(flush, 0, month);
    const away = () => {
      if (document.visibilityState === "hidden") flush(month);
    };
    document.addEventListener("visibilitychange", away);
    return () => {
      clearTimeout(again);
      document.removeEventListener("visibilitychange", away);
      at.current = null;
      flush(month);
    };
    // eslint-disable-next-line react-hooks/exhaustive-deps -- flush only reads refs and what is pending
  }, [month, ctx.version]);

  function change(w: Written) {
    show(w);
    unsaved.set(month, w);
    bump(month);
    clearTimeout(timer.current);
    timer.current = window.setTimeout(flush, 500, month);
  }

  const w = now?.month === month ? now.w : null;
  const amounts = w?.parts.map(p => read(p.text)) ?? [],
    received = w ? read(w.received) : null,
    aside = amounts.reduce<number>((t, c) => t + (c ?? 0), 0),
    wrong = !!w && (received === null || amounts.includes(null)),
    mine = !w || wrong || !w.received.trim() ? null : received! - aside,
    veiled = hidden();
  const locked = month < current && !!about?.saved && fixing !== month && !unsaved.has(month);

  /** Plays once per amount: on opening the page and when what came in is written. */
  const play = () => {
    const el = strip.current,
      amount = mine === null || !aside || veiled ? null : `${month} ${received}`;
    if (!el || !amount) return setDue(false);
    if (dealt.current === amount) return;
    dealt.current = amount;
    let slip: HTMLElement | null = null;
    if (mine! > 0) {
      slip = document.createElement("div");
      slip.className = "rest-slip";
      for (const text of [monthTitle(month), eur(mine!)]) {
        const s = document.createElement("span");
        s.textContent = text;
        slip.append(s);
      }
    }
    deal(el, slip, () => setDue(false));
  };
  const playing = useRef(play);
  useEffect(() => {
    playing.current = play;
  });
  const ready = !!w && !!about;
  useEffect(() => {
    if (!ready) return;
    // Once the page has settled in its place.
    const root = document.documentElement,
      t = setTimeout(
        () => playing.current(),
        root.classList.contains("travelling") ? 420 : root.classList.contains("seen") ? 60 : 620,
      );
    return () => clearTimeout(t);
  }, [ready]);
  /** What came in is written: the page goes back up to see it dealt out. */
  const settle = () => {
    if (scrollY > 8) scrollTo({ top: 0, behavior: "smooth" });
    setTimeout(() => playing.current(), scrollY > 8 ? 420 : 60);
  };

  const part = (id: number, of: Partial<Part>) =>
    change({ ...w!, parts: w!.parts.map(p => (p.id === id ? { ...p, ...of } : p)) });
  function remove(p: Part) {
    const i = w!.parts.indexOf(p);
    change({ ...w!, parts: w!.parts.filter(x => x !== p) });
    list.current?.querySelector<HTMLElement>(".add-row")?.focus();
    if (!p.name.trim() && !p.text.trim()) return;
    ctx.say({
      text: `${p.name.trim() || "Apartado"} quitado`,
      undo: async () => {
        const was = unsaved.get(month) ?? (live.current?.month === month ? live.current.w : w!),
          parts = [...was.parts];
        parts.splice(i, 0, p);
        unsaved.set(month, { ...was, parts });
        if (live.current?.month === month) show(unsaved.get(month)!);
        await store(month);
      },
    });
  }

  /** Before marking: nothing written may be left behind. */
  async function saveNow() {
    await save(month);
    await saving;
  }
  const sent = (w?.parts ?? []).flatMap((p, i) =>
    p.account !== null && amounts[i] ? [{ id: p.account, cents: amounts[i]! }] : [],
  );

  const go = (m: string) => location.replace("#/nomina/" + m);
  const before = about && !about.saved ? about.months.find(m => m.month === about.from) : null;
  // The paper of the month on show is the one at the front.
  const front = months.filter(m => m.month === month);
  const slips: Slip[] = [...front, ...months.filter(m => m.month !== month)].slice(0, 8).map(m => ({
    key: m.month,
    look: "paper" + (m.month === month ? " here" : ""),
    face: (
      <span className="slip-top">
        <span>{monthTitle(m.month)}</span>
        <span className="slip-money">{m.left_cents === null ? "Sin apuntar" : eur(m.left_cents)}</span>
      </span>
    ),
    open: months.length > 1 ? () => go(m.month) : undefined,
  }));
  // The first digits are always too few: that is no news until the amount is whole.
  const early = typing && mine !== null && mine < 0,
    short = mine !== null && mine < 0 && !veiled && !early;
  const saved = !!months.length && (
    <section className="block pay-months" aria-labelledby="pay-months">
      <h2 id="pay-months">Meses guardados</h2>
      <ul className="rows">
        {months.map(m => (
          <li key={m.month}>
            <a
              className="row"
              href={"#/nomina/" + m.month}
              aria-current={m.month === month ? "page" : undefined}
              onClick={e => {
                e.preventDefault();
                go(m.month);
              }}
            >
              <span className="row-main">
                <b>{monthTitle(m.month)}</b>
                <span className="meta">
                  {m.received_cents === null ? "Sin apuntar lo cobrado" : `Cobraste ${eur(m.received_cents)}`}
                  {m.paid && " · en tus saldos"}
                </span>
              </span>
              {m.left_cents !== null && (
                <span className="row-money">
                  <b>{eur(m.left_cents)}</b>
                  <span className="meta">para ti</span>
                </span>
              )}
            </a>
          </li>
        ))}
      </ul>
    </section>
  );
  const said =
    state?.month === month
      ? state.is === "saving"
        ? "Guardando"
        : "Sin guardar"
      : wrong
        ? "Sin guardar"
        : unsaved.has(month)
          ? "Guardando"
          : about?.saved
            ? "Guardado"
            : "Aún sin guardar";

  return (
    <Page
      ctx={ctx}
      left={
        <>
          <h1 className="sr" tabIndex={-1}>
            Tu nómina
          </h1>
          <MonthPicker month={month} setMonth={go} last={next} />
        </>
      }
      mini={due ? null : mine}
      hero={
        <Wallet
          label={short ? `Te faltan en ${monthName(month)}` : `Para tus gastos en ${monthName(month)}`}
          cents={due || early || mine === null ? null : Math.abs(mine)}
          over={short}
          progress={due || early || veiled || mine === null || !received ? null : mine / received}
          sub={
            wrong
              ? "Hay un importe que no se entiende"
              : mine === null
                ? w && "Escribe lo que has cobrado para verlo"
                : early
                  ? `Apartas ${eur(aside)}`
                  : short
                    ? "Apartas más de lo que cobras"
                    : `Apartas ${eur(aside)} de ${eur(received!)}`
          }
          slips={slips}
          inside="los meses guardados"
        />
      }
      side={
        <div className="month">
          {saved || <p className="meta">Aquí irán quedando los meses que guardes, para volver a verlos.</p>}
        </div>
      }
    >
      {load.error && <Failure text={load.error} retry={reload} />}
      {!w || !about ? (
        !load.error && <Loading />
      ) : (
        <Revealed show={ctx.reveal}>
          <section className="payslip" aria-labelledby="payslip">
            <div className="payslip-head">
              <h2 id="payslip">Nómina de {monthName(month)}</h2>
              <p role="status" className={said === "Sin guardar" ? "unsure" : undefined}>
                {said}
              </p>
            </div>
            <label className="came-in">
              <span className="sr">Cobrado, en euros</span>
              <input
                inputMode="decimal"
                enterKeyHint="done"
                autoComplete="off"
                placeholder="0,00"
                readOnly={locked}
                value={w.received}
                aria-invalid={received === null}
                onChange={e => change({ ...w, received: e.target.value })}
                onFocus={() => setTyping(!locked)}
                onKeyDown={e => e.key === "Enter" && e.currentTarget.blur()}
                onBlur={() => {
                  setTyping(false);
                  if (tidy(w.received) !== w.received) change({ ...w, received: tidy(w.received) });
                  if (!locked) settle();
                }}
              />
              <span aria-hidden="true">€</span>
            </label>
            {before?.received_cents != null && !w.received.trim() && (
              <button
                type="button"
                className="link"
                onClick={() => {
                  change({ ...w, received: shown(before.received_cents) });
                  settle();
                }}
              >
                Igual que en {monthName(before.month)}: {eur(before.received_cents)}
              </button>
            )}
            <div className={"strip-pay" + (aside || (mine ?? 0) > 0 ? "" : " bare")} ref={strip} aria-hidden="true">
              {w.parts.map((p, i) =>
                amounts[i] ? (
                  <i key={p.id} data-part={p.id} className={`p${i % COLOURS}`} style={{ flexGrow: amounts[i]! }} />
                ) : null,
              )}
              {(mine ?? 0) > 0 && <i key="rest" className="seg-rest" style={{ flexGrow: mine! }} />}
            </div>
          </section>
          {state?.month === month && state.is === "failed" && (
            <Failure text={state.error!} retry={() => flush(month)} />
          )}
          {worth.error && <Failure text={worth.error} retry={worth.reload} />}
          {worth.data && (
            <PaydayBlock
              key={month}
              ctx={ctx}
              month={month}
              payday={about.payday}
              suggested={about.suggested_account_id}
              accounts={accounts}
              left={mine === null || mine < 0 || !received ? null : mine}
              sent={sent}
              quiet={month < current}
              flush={saveNow}
            />
          )}
          <fieldset ref={list} className={"pay-parts" + (locked ? " fixed" : "")}>
            <legend>Lo que apartas</legend>
            {about.payday && <p className="meta">Ya está cobrada: si la corriges, los saldos se ajustan solos.</p>}
            {about.from && !about.saved && (
              <p className="meta">Los mismos que en {monthName(about.from)}. Lo que cambies aquí no toca ese mes.</p>
            )}
            <ul>
              {w.parts.map((p, i) => (
                <PartRow
                  key={p.id}
                  p={p}
                  n={i + 1}
                  colour={i % COLOURS}
                  share={received && amounts[i] ? share(amounts[i]!, received) : ""}
                  wrong={amounts[i] === null}
                  locked={locked}
                  month={month}
                  accounts={accounts}
                  open={more === p.id}
                  toggle={() => setMore(more === p.id ? null : p.id)}
                  change={of => part(p.id, of)}
                  remove={() => remove(p)}
                />
              ))}
            </ul>
            <p className="pay-total">
              <span>En total</span>
              <span>{eur(aside)}</span>
            </p>
            {locked ? (
              <button type="button" className="btn" onClick={() => setFixing(month)}>
                Corregir {monthName(month)}
              </button>
            ) : (
              w.parts.length < 30 && (
                <button
                  type="button"
                  className="btn add-row"
                  onClick={() => {
                    change({ ...w, parts: [...w.parts, blank()] });
                    requestAnimationFrame(() =>
                      list.current?.querySelector<HTMLElement>("li:last-child input")?.focus(),
                    );
                  }}
                >
                  Añadir apartado
                </button>
              )
            )}
          </fieldset>
          <output className="sr">
            {mine === null || early ? "" : `${short ? "Te faltan" : "Para tus gastos"}: ${eur(Math.abs(mine))}`}
          </output>
          <p className="meta">
            Cada mes se guarda solo. No apunta pagos: tus saldos se mueven cuando dices que has cobrado.
          </p>
        </Revealed>
      )}
      {!roomy && months.length > 1 && saved}
    </Page>
  );
}

/** One part: its name and euros in sight; where it goes and until when, folded behind its share. */
function PartRow({
  p,
  n,
  colour,
  share,
  wrong,
  locked,
  month,
  accounts,
  open,
  toggle,
  change,
  remove,
}: {
  p: Part;
  n: number;
  colour: number;
  share: string;
  wrong: boolean;
  locked: boolean;
  month: string;
  accounts: Account[];
  open: boolean;
  toggle: () => void;
  change: (of: Partial<Part>) => void;
  remove: () => void;
}) {
  const called = p.name.trim() || `el apartado ${n}`;
  const going = accounts.find(a => a.id === p.account);
  const set = [
    p.account !== null && `A ${going ? going.name + (going.closed ? " (cerrada)" : "") : "una cuenta"}`,
    p.until && `hasta ${monthTitle(p.until).toLowerCase()}`,
  ]
    .filter(Boolean)
    .join(" · ");
  const ends = Array.from({ length: 36 }, (_, i) => shiftMonth(month, i));
  if (p.until && !ends.includes(p.until)) ends.unshift(p.until);
  const id = `part-more-${p.id}`;
  return (
    <li>
      <button
        type="button"
        className={`part-chip p${colour}`}
        data-part={p.id}
        aria-expanded={open}
        aria-controls={open ? id : undefined}
        aria-label={`Destino y final de ${called}`}
        onClick={toggle}
      >
        {share}
        <Icon of="right" />
      </button>
      <input
        aria-label={`Nombre del apartado ${n}`}
        placeholder="Nombre"
        maxLength={40}
        autoComplete="off"
        readOnly={locked}
        value={p.name}
        onChange={e => change({ name: e.target.value })}
      />
      <input
        aria-label={`Euros para ${called}`}
        inputMode="decimal"
        placeholder="0,00"
        autoComplete="off"
        readOnly={locked}
        value={p.text}
        aria-invalid={wrong}
        onChange={e => change({ text: e.target.value })}
        onBlur={() => tidy(p.text) !== p.text && change({ text: tidy(p.text) })}
      />
      {!locked && (
        <button type="button" className="icon-btn" aria-label={`Quitar ${called}`} onClick={remove}>
          <Icon of="close" />
        </button>
      )}
      {set && !open && <p className="part-set meta">{set}</p>}
      {open && (
        <div className="part-more pair" id={id}>
          <label>
            Va a
            <select
              value={p.account ?? ""}
              disabled={locked}
              onChange={e => change({ account: e.target.value ? +e.target.value : null })}
            >
              <option value="">Sale de mis cuentas</option>
              {accounts
                .filter(a => !a.closed || a.id === p.account)
                .map(a => (
                  <option key={a.id} value={a.id}>
                    {a.name + (a.closed ? " (cerrada)" : "")}
                  </option>
                ))}
            </select>
          </label>
          <label>
            Hasta
            <select value={p.until ?? ""} disabled={locked} onChange={e => change({ until: e.target.value || null })}>
              <option value="">Sin final</option>
              {ends.map(m => (
                <option key={m} value={m}>
                  {monthTitle(m)}
                </option>
              ))}
            </select>
          </label>
        </div>
      )}
    </li>
  );
}

/** "23%", and never "0%" for something that is set aside. */
const share = (part: number, of: number) => {
  const n = Math.round((part / of) * 100);
  return n > 999 ? "" : n < 1 ? "<1%" : `${n}%`;
};
