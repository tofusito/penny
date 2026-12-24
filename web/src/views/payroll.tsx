import { useEffect, useRef, useState } from "react";
import { api } from "../api";
import { Icon } from "../art";
import type { Payroll } from "../contract";
import { asText, cents, eur } from "../format";
import { Failure, Loading, Revealed, useLoad, type Ctx } from "../ui";

type Part = { id: number; name: string; text: string };
type Written = { received: string; parts: Part[] };

let ids = 0;
const blank = (): Part => ({ id: ++ids, name: "", text: "" });
/** Nothing written is zero and "12," is still being typed; null is not an amount. */
const read = (text: string) => {
  const t = text.trim().replace(/[.,]$/, "");
  return t ? cents(t) : 0;
};
const written = (p: Payroll): Written => ({
  received: asText(p.received_cents),
  parts: p.parts.length ? p.parts.map(x => ({ id: ++ids, name: x.name, text: asText(x.cents) })) : [blank()],
});
/** Null while an amount cannot be read. */
const toSave = (w: Written): Payroll | null => {
  const value = (text: string) => (text.trim() ? read(text) : null);
  if ([w.received, ...w.parts.map(p => p.text)].some(t => read(t) === null)) return null;
  return {
    received_cents: value(w.received),
    parts: w.parts
      .filter(p => p.name.trim() || p.text.trim())
      .map(p => ({ name: p.name.trim(), cents: value(p.text) })),
  };
};

/** One save after another, also when the person leaves and comes back in between. */
let saving: Promise<unknown> = Promise.resolve();

/** What came in less what is set aside. It saves itself and changes nothing else in the app. */
export function PayrollCalculator({ ctx }: { ctx: Ctx }) {
  const [now, setNow] = useState<Written | null>(null);
  const [state, setState] = useState<"" | "saving" | "saved">("");
  const [error, setError] = useState("");
  const live = useRef<Written | null>(null),
    unsaved = useRef(false),
    turn = useRef(0),
    timer = useRef(0),
    list = useRef<HTMLFieldSetElement>(null);

  const load = useLoad(ctx, "payroll", async () => {
    await saving.catch(() => {});
    const at = turn.current;
    return { at, payroll: await api<Payroll>("GET", "/payroll") };
  });
  useEffect(() => {
    // What is being written here wins over what was read before it.
    if (!load.data || unsaved.current || load.data.at !== turn.current) return;
    const mine = live.current && toSave(live.current);
    if (mine && JSON.stringify(mine) === JSON.stringify(load.data.payroll)) return;
    live.current = written(load.data.payroll);
    // eslint-disable-next-line react-hooks/set-state-in-effect -- the fields start from what the server had
    setNow(live.current);
  }, [load.data]);

  async function save() {
    clearTimeout(timer.current);
    const body = live.current && toSave(live.current);
    if (!body) return;
    unsaved.current = false;
    const mine = ++turn.current;
    setState("saving");
    setError("");
    const sent = saving.catch(() => {}).then(() => api("PUT", "/payroll", body, true));
    saving = sent;
    try {
      await sent;
      if (mine === turn.current) setState("saved");
    } catch (e) {
      unsaved.current = true;
      setState("");
      setError(ctx.fail(e));
      throw e;
    }
  }
  const flush = () => {
    if (unsaved.current) save().catch(() => {});
  };
  function change(next: Written) {
    live.current = next;
    setNow(next);
    turn.current++;
    unsaved.current = true;
    setState("");
    clearTimeout(timer.current);
    timer.current = window.setTimeout(flush, 500);
  }
  // Leaving the page or the phone does not lose the last figure.
  useEffect(() => {
    const away = () => {
      if (document.visibilityState === "hidden") flush();
    };
    document.addEventListener("visibilitychange", away);
    return () => {
      document.removeEventListener("visibilitychange", away);
      flush();
    };
    // eslint-disable-next-line react-hooks/exhaustive-deps -- flush only reads refs
  }, []);

  const part = (id: number, of: Partial<Part>) =>
    change({ ...now!, parts: now!.parts.map(p => (p.id === id ? { ...p, ...of } : p)) });
  const focusLast = () =>
    requestAnimationFrame(() => list.current?.querySelector<HTMLElement>("li:last-child input")?.focus());
  function remove(p: Part) {
    const i = now!.parts.indexOf(p);
    change({ ...now!, parts: now!.parts.filter(x => x !== p) });
    list.current?.querySelector<HTMLElement>(".add-row")?.focus();
    if (!p.name.trim() && !p.text.trim()) return;
    ctx.say({
      text: `${p.name.trim() || "Apartado"} quitado`,
      undo: async () => {
        const parts = [...live.current!.parts];
        parts.splice(i, 0, p);
        change({ ...live.current!, parts });
        await save();
      },
    });
  }

  if (!now) return load.error ? <Failure text={load.error} retry={load.reload} /> : <Loading />;
  const received = read(now.received),
    amounts = now.parts.map(p => read(p.text)),
    aside = amounts.reduce<number>((t, c) => t + (c ?? 0), 0);
  const wrong = received === null || amounts.includes(null),
    mine = wrong || !now.received.trim() ? null : received - aside;
  const tidy = (text: string) => {
    const c = read(text);
    return text.trim() && c !== null ? asText(c) : text;
  };
  return (
    <Revealed show={ctx.reveal}>
      <div className="stack payroll">
        <label>
          Cobrado, en euros
          <input
            inputMode="decimal"
            autoComplete="off"
            className="huge"
            placeholder="0,00"
            value={now.received}
            aria-invalid={received === null}
            onChange={e => change({ ...now, received: e.target.value })}
            onBlur={() => tidy(now.received) !== now.received && change({ ...now, received: tidy(now.received) })}
          />
        </label>
        <fieldset ref={list}>
          <legend>Apartados</legend>
          <ul className="parts">
            {now.parts.map((p, i) => (
              <li key={p.id}>
                <input
                  aria-label={`Nombre del apartado ${i + 1}`}
                  placeholder="Nombre"
                  maxLength={40}
                  autoComplete="off"
                  value={p.name}
                  onChange={e => part(p.id, { name: e.target.value })}
                />
                <input
                  aria-label={`Euros para ${p.name.trim() || `el apartado ${i + 1}`}`}
                  inputMode="decimal"
                  placeholder="0,00"
                  autoComplete="off"
                  value={p.text}
                  aria-invalid={amounts[i] === null}
                  onChange={e => part(p.id, { text: e.target.value })}
                  onBlur={() => tidy(p.text) !== p.text && part(p.id, { text: tidy(p.text) })}
                />
                <button
                  type="button"
                  className="icon-btn"
                  aria-label={`Quitar ${p.name.trim() || `el apartado ${i + 1}`}`}
                  onClick={() => remove(p)}
                >
                  <Icon of="close" />
                </button>
              </li>
            ))}
          </ul>
          {now.parts.length < 30 && (
            <button
              type="button"
              className="btn add-row"
              onClick={() => {
                change({ ...now, parts: [...now.parts, blank()] });
                focusLast();
              }}
            >
              Añadir apartado
            </button>
          )}
        </fieldset>
        <output className={"mine" + (mine !== null && mine < 0 ? " below" : "")}>
          <span>Para tus gastos</span>
          <b>{mine === null ? "—" : eur(mine)}</b>
          <span className="meta">
            {wrong
              ? "Hay un importe que no se entiende. Escríbelo como 1.200,00"
              : mine === null
                ? "Escribe lo que has cobrado para verlo."
                : mine < 0
                  ? `No llega: apartas ${eur(-mine)} más de lo que cobras.`
                  : `Apartas ${eur(aside)} en total.`}
          </span>
        </output>
        {error ? (
          <Failure text={error} retry={() => save().catch(() => {})} />
        ) : (
          <p className="meta" role="status">
            {state === "saving" ? "Guardando" : state === "saved" ? "Guardado" : "Los cambios se guardan solos."}
          </p>
        )}
      </div>
    </Revealed>
  );
}
