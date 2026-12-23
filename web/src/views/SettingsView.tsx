import { useState } from "react";
import { api } from "../api";
import { Icon } from "../art";
import type { Card, Category, Month, Settings } from "../contract";
import { CATEGORIES, monthName, NAME, today } from "../format";
import { Failure, Form, Loading, Sheet, useLoad, useOnce, type Ctx } from "../ui";
import { MonthPicker } from "./MonthView";
import { PlanForm } from "./plan";

type Rule = Settings["rules"][number];

export function SettingsView({ ctx, month, setMonth, onLeave }: { ctx: Ctx; month: string; setMonth: (m: string) => void; onLeave: () => void }) {
  const plan = useLoad(ctx, month, () => api<Month>("GET", `/month/${month}`));
  const settings = useLoad(ctx, "settings", () => api<Settings>("GET", "/settings"));
  const [card, setCard] = useState<Card | "new" | null>(null);
  const [rule, setRule] = useState<Rule | "new" | null>(null);
  const [busy, once] = useOnce();
  const s = settings.data;

  const act = (run: () => Promise<unknown>, text: string, undo: () => Promise<unknown>) => once(async () => {
    // The pressed button disappears with its row: keep focus in the same section.
    const add = document.activeElement?.closest("section")?.querySelector<HTMLElement>(":scope > .btn");
    try { await run(); add?.focus(); ctx.changed({ text, undo }); } catch (e) { ctx.say({ text: ctx.fail(e), bad: true }); }
  });

  return (
    <>
      <div className="title"><h1 tabIndex={-1}>Ajustes</h1></div>
      <div className="settings">
        <section aria-labelledby="s-plan" className="panel">
          <h2 id="s-plan">Nómina, reparto y topes</h2>
          <p className="meta">Lo que guardes vale desde el mes elegido. Los anteriores no cambian.</p>
          <MonthPicker month={month} setMonth={setMonth} />
          {plan.error && <Failure text={plan.error} retry={plan.reload} />}
          {plan.data && !plan.stale ? <PlanForm key={month} ctx={ctx} month={month} plan={plan.data.plan} /> : !plan.error && <Loading />}
        </section>
        <div className="settings-side">
          {settings.error && <Failure text={settings.error} retry={settings.reload} />}
          {!s ? !settings.error && <Loading /> : <>
            <section aria-labelledby="s-cards" className="panel">
              <h2 id="s-cards">Tarjetas</h2>
              {!s.cards.length && <p>Sin tarjetas todavía. Los pagos con una tarjeta no seguida no suman.</p>}
              <ul className="list">{s.cards.map(c => <li key={c.last4}>
                <button className="item" onClick={() => setCard(c)}><span className={"plastic " + c.type} aria-hidden="true">{c.last4}</span><span><b>{c.name}</b><span className="meta">Acabada en {c.last4}, {c.type === "credit" ? "crédito" : "débito"}</span></span></button>
                <button className="icon-btn" aria-label={`Quitar la tarjeta ${c.name}`} aria-disabled={busy} onClick={() => act(() => api("PUT", "/settings/cards", s.cards.filter(x => x !== c)), `Tarjeta ${c.name} quitada`, () => api("PUT", "/settings/cards", s.cards))}><Icon of="close" /></button>
              </li>)}</ul>
              <button className="btn" onClick={() => setCard("new")}>Añadir tarjeta</button>
            </section>
            <section aria-labelledby="s-rules" className="panel">
              <h2 id="s-rules">Reglas por comercio</h2>
              {!s.rules.length && <p>Cuando marques «recordar» al clasificar un pago, la regla aparecerá aquí.</p>}
              <ul className="list">{s.rules.map(r => <li key={r.id}>
                <button className="item" onClick={() => setRule(r)}><span><b>{r.merchant}</b><span className="meta">Va a {NAME[r.category]}</span></span></button>
                <button className="icon-btn" aria-label={`Quitar la regla de ${r.merchant}`} aria-disabled={busy} onClick={() => act(() => api("DELETE", `/rules/${r.id}`), `Regla de ${r.merchant} quitada`, () => api("PUT", "/rules", { merchant: r.merchant, category: r.category }))}><Icon of="close" /></button>
              </li>)}</ul>
              <button className="btn" onClick={() => setRule("new")}>Añadir regla</button>
            </section>
            {s.password && <button className="btn" onClick={onLeave}>Cerrar sesión</button>}
          </>}
        </div>
      </div>

      {card && s && <Sheet title={card === "new" ? "Añadir tarjeta" : "Editar tarjeta"} onClose={() => setCard(null)}>
        <Form ctx={ctx} submit="Guardar tarjeta" onSubmit={async f => {
          const name = String(f.get("name")).trim(), last4 = String(f.get("last4")).trim();
          if (!name) throw new Error("Pon un nombre a la tarjeta");
          if (!/^\d{4}$/.test(last4)) throw new Error("La terminación son las 4 últimas cifras");
          const editing = card === "new" ? null : card.last4;
          const others = s.cards.filter(c => c.last4 !== editing);
          if (others.some(c => c.last4 === last4)) throw new Error(`Ya tienes una tarjeta acabada en ${last4}`);
          const saved: Card = { name, last4, type: String(f.get("type")) as Card["type"] };
          await api("PUT", "/settings/cards", editing === null ? [...others, saved] : s.cards.map(c => (c.last4 === editing ? saved : c)));
          setCard(null); ctx.changed({ text: "Tarjeta guardada" });
        }}>
          <label>Nombre<input name="name" maxLength={40} autoComplete="off" defaultValue={card === "new" ? "" : card.name} /></label>
          <label>Últimas 4 cifras<input name="last4" inputMode="numeric" maxLength={4} autoComplete="off" defaultValue={card === "new" ? "" : card.last4} /></label>
          <label>Tipo<select name="type" defaultValue={card === "new" ? "debit" : card.type}><option value="debit">Débito</option><option value="credit">Crédito</option></select></label>
        </Form>
      </Sheet>}

      {rule && <Sheet title={rule === "new" ? "Añadir regla" : rule.merchant} onClose={() => setRule(null)}>
        <Form ctx={ctx} submit="Guardar regla" onSubmit={async f => {
          const merchant = rule === "new" ? String(f.get("merchant")).trim() : rule.merchant;
          if (!merchant) throw new Error("Escribe el comercio tal como aparece en los pagos");
          await api("PUT", "/rules", { merchant, category: String(f.get("category")) as Category });
          setRule(null); ctx.changed({ text: "Regla guardada" });
        }}>
          {rule === "new" && <label>Comercio<input name="merchant" maxLength={120} autoComplete="off" /></label>}
          <label>Bolsillo<select name="category" defaultValue={rule === "new" ? "comida" : rule.category}>{CATEGORIES.map(c => <option key={c} value={c}>{NAME[c]}</option>)}</select></label>
        </Form>
      </Sheet>}
      <p className="sr" aria-live="polite">{month !== today().slice(0, 7) ? `Editando el plan de ${monthName(month)}` : ""}</p>
    </>
  );
}
