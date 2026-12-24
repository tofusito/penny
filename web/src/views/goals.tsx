import { useState } from "react";
import { api } from "../api";
import { Art } from "../art";
import type { Goal, GoalEdit, NetWorth } from "../contract";
import { asText, cents, eur, hidden } from "../format";
import { Sheet } from "../layers";
import { Form, Revealed, useOnce, type Ctx } from "../ui";

/** With hidden figures nothing about size is said: neither the bar, nor "done", nor what is missing. */
function Progress({ g }: { g: Goal }) {
  if (g.target_cents === null || hidden()) return null;
  const left = g.target_cents - g.saved_cents;
  return (
    <>
      <span className="spend-bar" aria-hidden="true">
        <span style={{ transform: `scaleX(${Math.min(1, g.saved_cents / g.target_cents)})` }} />
      </span>
      <span className="meta">{left > 0 ? `Faltan ${eur(left)}` : "Conseguido"}</span>
    </>
  );
}

export type OpenGoal = number | "new" | null;
export function Goals({
  ctx,
  data,
  open,
  setOpen,
}: {
  ctx: Ctx;
  data: NetWorth;
  open: OpenGoal;
  setOpen: (o: OpenGoal) => void;
}) {
  const { goals } = data,
    opened = goals.find(g => g.id === open);
  return (
    <section className="goals" aria-labelledby="goals">
      <div className="purpose">
        <span className="purpose-art c-viajes">
          <Art of="viajes" />
        </span>
        <h2 id="goals">Objetivos</h2>
        <button className="btn" onClick={() => setOpen("new")}>
          Añadir objetivo
        </button>
      </div>
      {data.short_cents > 0 && !hidden() && (
        <p className="notice warn">
          Tu ahorro no cubre los objetivos: faltan {eur(data.short_cents)}. Ajusta lo apartado o pon el saldo real.
        </p>
      )}
      {goals.length > 0 ? (
        <ul className="rows">
          {goals.map(g => (
            <li key={g.id}>
              <button className="account goal" onClick={() => setOpen(g.id)}>
                <span className="account-top">
                  <b>{g.name}</b>
                  <b className="account-value">
                    {eur(g.saved_cents)}
                    {g.target_cents !== null && <span className="goal-target"> de {eur(g.target_cents)}</span>}
                  </b>
                </span>
                <Progress g={g} />
              </button>
            </li>
          ))}
        </ul>
      ) : (
        <p className="meta">
          Aparta parte de tu ahorro para algo, por ejemplo un viaje. Deja de contar como disponible, pero no se mueve de
          su cuenta.
        </p>
      )}
      <p className="goal-free">
        <span>Ahorro sin objetivo</span>
        <b>{eur(data.free_cents)}</b>
      </p>
      {open === "new" && <GoalSheet ctx={ctx} free={data.free_cents} onClose={() => setOpen(null)} />}
      {opened && <GoalSheet ctx={ctx} free={data.free_cents} g={opened} onClose={() => setOpen(null)} />}
    </section>
  );
}

function GoalSheet({ ctx, free, g, onClose }: { ctx: Ctx; free: number; g?: Goal; onClose: () => void }) {
  const [busy, once] = useOnce();
  const [error, setError] = useState("");
  const remove = () =>
    once(async () => {
      if (!g) return;
      setError("");
      try {
        await api("DELETE", `/goals/${g.id}`);
        onClose();
        const { id: _, ...same } = g;
        ctx.changed({ text: `Borrado: ${g.name}`, undo: () => api("POST", "/goals", same satisfies GoalEdit) });
      } catch (e) {
        setError(ctx.fail(e));
      }
    });
  return (
    <Sheet lift={!!g} title={g ? g.name : "Añadir objetivo"} onClose={onClose}>
      <Revealed show={ctx.reveal}>
        <Form
          ctx={ctx}
          submit={g ? "Guardar objetivo" : "Añadir objetivo"}
          onSubmit={async f => {
            const read = (field: string) => String(f.get(field) ?? "").trim();
            const name = read("name");
            if (!name) throw new Error("Pon un nombre, por ejemplo Viaje");
            const saved_cents = read("saved") ? cents(read("saved")) : 0;
            if (saved_cents === null) throw new Error("Revisa lo apartado: escribe un importe como 200,00");
            const target_cents = read("target") ? cents(read("target")) : null;
            if (read("target") && !target_cents)
              throw new Error("Revisa la meta: escribe un importe como 900,00, o déjala vacía");
            await api(g ? "PUT" : "POST", g ? `/goals/${g.id}` : "/goals", {
              name,
              saved_cents,
              target_cents,
            } satisfies GoalEdit);
            onClose();
            ctx.changed({ text: g ? "Objetivo guardado" : `Añadido: ${name}` });
          }}
        >
          <label>
            Para qué
            <input name="name" maxLength={60} autoComplete="off" defaultValue={g?.name} placeholder="Viaje" />
          </label>
          <label>
            Apartado ahora, en euros
            <input
              name="saved"
              inputMode="decimal"
              autoComplete="off"
              className="huge"
              defaultValue={g && asText(g.saved_cents)}
              placeholder="0,00"
            />
            <span className="meta">Ahorro que te queda sin objetivo: {eur(free)}.</span>
          </label>
          <label>
            Meta, en euros (opcional)
            <input name="target" inputMode="decimal" autoComplete="off" defaultValue={g && asText(g.target_cents)} />
          </label>
        </Form>
        {g && (
          <>
            <p className="form-error" role="alert">
              {error}
            </p>
            <button type="button" className="btn danger" aria-disabled={busy} onClick={remove}>
              Borrar objetivo
            </button>
            <p className="meta">Al borrarlo, lo apartado vuelve a estar disponible. No se mueve dinero.</p>
          </>
        )}
      </Revealed>
    </Sheet>
  );
}
