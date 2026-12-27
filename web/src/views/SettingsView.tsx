import { useState } from "react";
import { api } from "../api";
import { Icon } from "../art";
import type { Category, House, Month, Settings } from "../contract";
import { CATEGORIES, monthName, NAME, today, usualCard } from "../format";
import { Page } from "../frame";
import { Sheet } from "../layers";
import { Failure, Form, Loading, useLoad, useOnce, Revealed, type Ctx } from "../ui";
import { FixedForm } from "./house/FixedForm";
import { MonthPicker } from "./MonthView";
import { budgeted, PlanForm } from "./plan";

type Rule = Settings["rules"][number];

export function SettingsView({
  ctx,
  month,
  setMonth,
  onLeave,
}: {
  ctx: Ctx;
  month: string;
  setMonth: (m: string) => void;
  onLeave: () => void;
}) {
  const plan = useLoad(ctx, month, () => api<Month>("GET", `/month/${month}`));
  const settings = useLoad(ctx, "settings", () => api<Settings>("GET", "/settings"));
  const house = useLoad(ctx, "house", () => api<House>("GET", "/house"));
  const [rule, setRule] = useState<Rule | "new" | null>(null);
  const [busy, once] = useOnce();
  const s = settings.data;
  // What was just chosen, until the saved settings arrive.
  const [chosen, setChosen] = useState<{ of?: Settings; last4: string }>();
  const cards = s?.cards.filter(c => !c.archived) ?? [];
  const usual = usualCard(cards) ?? "";
  const choose = (last4: string) => {
    if (!s || busy) return;
    setChosen({ of: s, last4 });
    once(async () => {
      try {
        const saveDefault = async (target: string) => {
          const current = await api<Settings>("GET", "/settings");
          if (target && !current.cards.some(c => c.last4 === target && !c.archived))
            throw new Error("Esa tarjeta ya no está activa");
          await api(
            "PUT",
            "/settings/cards",
            current.cards.map(c => ({ ...c, default: c.last4 === target })),
          );
          return usualCard(current.cards) ?? "";
        };
        const before = await saveDefault(last4);
        ctx.changed({
          text: last4 ? `${cards.find(c => c.last4 === last4)!.name}, por defecto` : "Efectivo por defecto",
          undo: () => saveDefault(before),
        });
      } catch (e) {
        setChosen(undefined);
        ctx.say({ text: ctx.fail(e), bad: true });
      }
    });
  };

  const act = (run: () => Promise<unknown>, text: string, undo: () => Promise<unknown>) =>
    once(async () => {
      // The pressed button disappears with its row: keep focus in the same section.
      const add = document.activeElement?.closest("section")?.querySelector<HTMLElement>(":scope > .btn");
      try {
        await run();
        add?.focus();
        ctx.changed({ text, undo });
      } catch (e) {
        ctx.say({ text: ctx.fail(e), bad: true });
      }
    });

  return (
    <Page ctx={ctx} left={<h1 tabIndex={-1}>Ajustes</h1>}>
      <div className="settings">
        <div className="settings-side">
          <section aria-labelledby="s-plan" className="panel">
            <h2 id="s-plan">{plan.data && budgeted(plan.data.plan) ? "Presupuesto y topes" : "Topes por categoría"}</h2>
            <p className="meta">Lo que guardes vale desde el mes elegido. Los anteriores no cambian.</p>
            <MonthPicker month={month} setMonth={setMonth} />
            {plan.error && <Failure text={plan.error} retry={plan.reload} />}
            {plan.data && !plan.stale ? (
              <Revealed show={ctx.reveal}>
                <PlanForm key={month} ctx={ctx} month={month} plan={plan.data.plan} />
              </Revealed>
            ) : (
              !plan.error && <Loading />
            )}
          </section>
          <section aria-labelledby="s-fixed" className="panel">
            <h2 id="s-fixed">Recibos fijos de casa</h2>
            <p className="meta">
              Se apuntan solos al empezar cada mes y se restan de su cuenta. En Casa puedes cambiar o quitar el de un
              mes suelto. Lo que guardes vale desde el mes que viene.
            </p>
            {house.error && <Failure text={house.error} retry={house.reload} />}
            {house.data ? (
              <Revealed show={ctx.reveal}>
                <FixedForm ctx={ctx} data={house.data} />
              </Revealed>
            ) : (
              !house.error && <Loading />
            )}
          </section>
        </div>
        <div className="settings-side">
          {settings.error && <Failure text={settings.error} retry={settings.reload} />}
          {!s ? (
            !settings.error && <Loading />
          ) : (
            <>
              <section aria-labelledby="s-cards" className="panel">
                <h2 id="s-cards">Tarjetas</h2>
                <a className="btn" href="#/ahorro/tarjetas">
                  Gestionar tarjetas en Ahorro
                </a>
                {cards.length > 0 && (
                  <label>
                    Por defecto
                    <select value={chosen?.of === s ? chosen.last4 : usual} onChange={e => choose(e.target.value)}>
                      {cards.map(c => (
                        <option key={c.last4} value={c.last4}>
                          {c.name}, {c.last4}
                        </option>
                      ))}
                      <option value="">Ninguna, efectivo</option>
                    </select>
                    <span className="meta">
                      Sale ya puesta al apuntar un pago y en «Por revisar». Puedes cambiarla allí.
                    </span>
                  </label>
                )}
              </section>
              <section aria-labelledby="s-rules" className="panel">
                <h2 id="s-rules">Reglas por comercio</h2>
                {!s.rules.length && <p>Cuando marques «recordar» al clasificar un pago, la regla aparecerá aquí.</p>}
                <ul className="list">
                  {s.rules.map(r => (
                    <li key={r.id}>
                      <button className="item" onClick={() => setRule(r)}>
                        <span>
                          <b>{r.merchant}</b>
                          <span className="meta">Va a {NAME[r.category]}</span>
                        </span>
                      </button>
                      <button
                        className="icon-btn"
                        aria-label={`Quitar la regla de ${r.merchant}`}
                        aria-disabled={busy}
                        onClick={() =>
                          act(
                            () => api("DELETE", `/rules/${r.id}`),
                            `Regla de ${r.merchant} quitada`,
                            () => api("PUT", "/rules", { merchant: r.merchant, category: r.category }),
                          )
                        }
                      >
                        <Icon of="close" />
                      </button>
                    </li>
                  ))}
                </ul>
                <button className="btn" onClick={() => setRule("new")}>
                  Añadir regla
                </button>
              </section>
              {s.password && (
                <button className="btn" onClick={onLeave}>
                  Cerrar sesión
                </button>
              )}
            </>
          )}
        </div>
      </div>

      {rule && (
        <Sheet title={rule === "new" ? "Añadir regla" : rule.merchant} onClose={() => setRule(null)}>
          <Form
            ctx={ctx}
            submit="Guardar regla"
            onSubmit={async f => {
              const merchant = rule === "new" ? String(f.get("merchant")).trim() : rule.merchant;
              if (!merchant) throw new Error("Escribe el comercio tal como aparece en los pagos");
              await api("PUT", "/rules", { merchant, category: String(f.get("category")) as Category });
              setRule(null);
              ctx.changed({ text: "Regla guardada" });
            }}
          >
            {rule === "new" && (
              <label>
                Comercio
                <input name="merchant" maxLength={120} autoComplete="off" />
              </label>
            )}
            <label>
              Categoría
              <select name="category" defaultValue={rule === "new" ? "super" : rule.category}>
                {CATEGORIES.map(c => (
                  <option key={c} value={c}>
                    {NAME[c]}
                  </option>
                ))}
              </select>
            </label>
          </Form>
        </Sheet>
      )}
      <p className="sr" aria-live="polite">
        {month !== today().slice(0, 7) ? `Editando el plan de ${monthName(month)}` : ""}
      </p>
    </Page>
  );
}
