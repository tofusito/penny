import { useState } from "react";
import { api } from "../api";
import { Icon } from "../art";
import type { Card, Category, House, Month, NetWorth, Settings } from "../contract";
import { CATEGORIES, monthName, NAME, today, usualCard } from "../format";
import { Page } from "../frame";
import { Sheet } from "../layers";
import { Failure, Form, Loading, useLoad, useOnce, Revealed, type Ctx } from "../ui";
import { MiniCard } from "./cards";
import { FixedForm } from "./house/FixedForm";
import { MonthPicker } from "./MonthView";
import { budgeted, PlanForm } from "./plan";

type Rule = Settings["rules"][number];

const withDefault = (cards: Card[], last4: string) => cards.map(c => ({ ...c, default: c.last4 === last4 }));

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
  const worth = useLoad(ctx, "networth-cards", () => api<NetWorth>("GET", "/networth?days=1"));
  const accounts = worth.data?.accounts.filter(a => a.money) ?? [];
  const linked = (c: Card) => accounts.find(a => a.id === c.account_id)?.name;
  const [card, setCard] = useState<Card | "new" | null>(null);
  const [rule, setRule] = useState<Rule | "new" | null>(null);
  const [busy, once] = useOnce();
  const s = settings.data;
  // What was just chosen, until the saved settings arrive.
  const [chosen, setChosen] = useState<{ of?: Settings; last4: string }>();
  const usual = s ? (usualCard(s.cards) ?? "") : "";
  const choose = (last4: string) => {
    if (!s || busy) return;
    setChosen({ of: s, last4 });
    once(async () => {
      try {
        await api("PUT", "/settings/cards", withDefault(s.cards, last4));
        ctx.changed({
          text: last4 ? `${s.cards.find(c => c.last4 === last4)!.name}, por defecto` : "Efectivo por defecto",
          undo: () => api("PUT", "/settings/cards", s.cards),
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
                <p>
                  {s.cards.length
                    ? "Solo entran los avisos de pagos hechos con estas tarjetas."
                    : "Sin tarjetas todavía. Lo que llegue espera en «Por revisar» hasta que añadas las tuyas."}
                </p>
                <ul className="list">
                  {s.cards.map(c => (
                    <li key={c.last4}>
                      <button className="item" onClick={() => setCard(c)}>
                        <MiniCard c={c} />
                        <span>
                          <b>{c.name}</b>
                          <span className="meta">
                            Acabada en {c.last4}
                            {", "}
                            {c.by_bill ? "crédito, cuenta el pago del mes" : c.type === "credit" ? "crédito" : "débito"}
                            {linked(c) ? `. Sale de ${linked(c)}` : ""}
                            {c.default ? ". Por defecto" : ""}
                          </span>
                        </span>
                      </button>
                      <button
                        className="icon-btn"
                        aria-label={`Quitar la tarjeta ${c.name}`}
                        aria-disabled={busy}
                        onClick={() =>
                          act(
                            () =>
                              api(
                                "PUT",
                                "/settings/cards",
                                s.cards.filter(x => x !== c),
                              ),
                            `Tarjeta ${c.name} quitada`,
                            () => api("PUT", "/settings/cards", s.cards),
                          )
                        }
                      >
                        <Icon of="close" />
                      </button>
                    </li>
                  ))}
                </ul>
                {s.cards.length > 0 && (
                  <label>
                    Por defecto
                    <select value={chosen?.of === s ? chosen.last4 : usual} onChange={e => choose(e.target.value)}>
                      {s.cards.map(c => (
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
                <button className="btn" onClick={() => setCard("new")}>
                  Añadir tarjeta
                </button>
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

      {card && s && (
        <Sheet title={card === "new" ? "Añadir tarjeta" : "Editar tarjeta"} onClose={() => setCard(null)}>
          <Form
            ctx={ctx}
            submit="Guardar tarjeta"
            onSubmit={async f => {
              const name = String(f.get("name")).trim(),
                last4 = String(f.get("last4")).trim();
              if (!name) throw new Error("Pon un nombre a la tarjeta");
              if (!/^\d{4}$/.test(last4)) throw new Error("La terminación son las 4 últimas cifras");
              const editing = card === "new" ? null : card.last4;
              const others = s.cards.filter(c => c.last4 !== editing);
              if (others.some(c => c.last4 === last4)) throw new Error(`Ya tienes una tarjeta acabada en ${last4}`);
              // Without the accounts list the field is left out, and the server keeps the link.
              const account = f.get("account");
              const saved = {
                name,
                last4,
                type: f.get("type") === "debit" ? "debit" : "credit",
                by_bill: f.get("type") === "bill",
                ...(account === null ? {} : { account_id: account ? +account : null }),
                default: f.has("default"),
              } as Card;
              const all = editing === null ? [...others, saved] : s.cards.map(c => (c.last4 === editing ? saved : c));
              await api("PUT", "/settings/cards", saved.default ? withDefault(all, last4) : all);
              setCard(null);
              ctx.changed({ text: "Tarjeta guardada" });
            }}
          >
            <label>
              Nombre
              <input name="name" maxLength={40} autoComplete="off" defaultValue={card === "new" ? "" : card.name} />
              <span className="meta">
                Con el nombre que tiene en Cartera, Penny la reconoce al pagar con el iPhone.
              </span>
            </label>
            <label>
              Últimas 4 cifras
              <input
                name="last4"
                inputMode="numeric"
                maxLength={4}
                autoComplete="off"
                defaultValue={card === "new" ? "" : card.last4}
              />
            </label>
            <label>
              Tipo
              <select name="type" defaultValue={card === "new" ? "debit" : card.by_bill ? "bill" : card.type}>
                <option value="debit">Débito</option>
                <option value="credit">Crédito, cuenta cada compra</option>
                <option value="bill">Crédito, cuenta el pago del mes</option>
              </select>
              <span className="meta">
                Si cuenta el pago del mes, sus compras se ven pero no suman: apunta el total en «Pago de crédito».
              </span>
            </label>
            {worth.data ? (
              <label>
                Cuenta de la que sale
                <select name="account" defaultValue={card === "new" ? "" : (card.account_id ?? "")}>
                  <option value="">Sin asociar</option>
                  {accounts
                    .filter(a => !a.closed || (card !== "new" && a.id === card.account_id))
                    .map(a => (
                      <option key={a.id} value={a.id}>
                        {a.name}
                      </option>
                    ))}
                </select>
                <span className="meta">Sus pagos se descuentan del saldo de esa cuenta.</span>
              </label>
            ) : worth.error ? (
              <p className="form-error">No se han podido leer las cuentas. La asociación no cambia.</p>
            ) : (
              <Loading />
            )}
            <label className="check">
              <input type="checkbox" name="default" defaultChecked={card === "new" ? !s.cards.length : card.default} />
              Usarla por defecto
            </label>
          </Form>
        </Sheet>
      )}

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
