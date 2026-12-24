import { useRef, useState } from "react";
import { api } from "../api";
import type { Plan } from "../contract";
import { asText, CATEGORIES, cents, monthName, NAME } from "../format";
import { Form, type Ctx } from "../ui";

const KINDS = { joint: "Cuenta conjunta", savings: "Ahorro", other: "Otro" } as const;

/** The salary budget of a saved plan. Without one, only the caps are asked for. */
export const budgeted = (p: Plan) => p.salary_cents !== null || p.allocations.length > 0;

type Row = { id: number; name: string; cents: number | null; kind: keyof typeof KINDS };

export function PlanForm({ ctx, month, plan }: { ctx: Ctx; month: string; plan: Plan }) {
  const budget = budgeted(plan);
  const next = useRef(0);
  // eslint-disable-next-line react-hooks/refs -- the counter only hands out row ids in the initial state
  const [rows, setRows] = useState<Row[]>(() =>
    (plan.allocations.length
      ? plan.allocations
      : [{ name: "Cuenta conjunta", cents: null, kind: "joint" as const }]
    ).map(a => ({ ...a, id: next.current++ })),
  );
  const list = useRef<HTMLFieldSetElement>(null);
  async function save(f: FormData) {
    const read = (name: string, what: string) => {
      const text = String(f.get(name) ?? "").trim();
      const v = cents(text);
      if (v === null) throw new Error(`Revisa ${what}: escribe un importe como 1.200,00`);
      return v;
    };
    const salary_cents = budget ? read("salary", "la nómina") : null;
    const allocations = (budget ? rows : []).flatMap(r => {
      const name = String(f.get(`name${r.id}`) ?? "").trim(),
        amount = String(f.get(`cents${r.id}`) ?? "").trim();
      if (!amount) return [];
      if (!name) throw new Error("Pon nombre a cada parte del reparto");
      return [{ name, cents: read(`cents${r.id}`, name), kind: String(f.get(`kind${r.id}`)) as keyof typeof KINDS }];
    });
    const limits: Plan["caps"] = {};
    for (const c of CATEGORIES)
      if (String(f.get("cap_" + c) ?? "").trim()) limits[c] = read("cap_" + c, `el tope de ${NAME[c]}`);
    await api("PUT", `/plan/${month}`, { salary_cents, allocations, caps: limits } satisfies Plan);
    ctx.changed({ text: `${budget ? "Plan guardado" : "Topes guardados"} desde ${monthName(month)}` });
  }
  return (
    <Form ctx={ctx} submit={`Guardar desde ${monthName(month)}`} onSubmit={save}>
      {budget && (
        <>
          <label>
            Nómina al mes, en euros
            <input
              name="salary"
              inputMode="decimal"
              autoComplete="off"
              className="huge"
              defaultValue={asText(plan.salary_cents)}
              placeholder="0,00"
            />
          </label>
          <fieldset ref={list}>
            <legend>Reparto antes de tu paga</legend>
            {rows.map((r, i) => (
              <div className="alloc" key={r.id}>
                <label>
                  Nombre
                  <input name={`name${r.id}`} maxLength={40} defaultValue={r.name} autoComplete="off" />
                </label>
                <label>
                  Euros
                  <input name={`cents${r.id}`} inputMode="decimal" defaultValue={asText(r.cents)} autoComplete="off" />
                </label>
                <label>
                  Clase
                  <select name={`kind${r.id}`} defaultValue={r.kind}>
                    {Object.entries(KINDS).map(([k, v]) => (
                      <option key={k} value={k}>
                        {v}
                      </option>
                    ))}
                  </select>
                </label>
                <button
                  type="button"
                  className="icon-btn"
                  aria-label={`Quitar la parte ${i + 1}`}
                  onClick={() => {
                    setRows(rows.filter(x => x.id !== r.id));
                    list.current?.querySelector<HTMLElement>(".add-row")?.focus();
                  }}
                >
                  <span aria-hidden="true" className="minus" />
                </button>
              </div>
            ))}
            <button
              type="button"
              className="btn add-row"
              onClick={() => setRows([...rows, { id: next.current++, name: "", cents: null, kind: "other" }])}
            >
              Añadir otra parte
            </button>
          </fieldset>
        </>
      )}
      <details>
        <summary>{budget ? "Topes por categoría (opcional)" : "Elegir los topes"}</summary>
        <div className="caps">
          {CATEGORIES.map(c => (
            <label key={c}>
              {NAME[c]}
              <input
                name={"cap_" + c}
                inputMode="decimal"
                autoComplete="off"
                defaultValue={asText(plan.caps[c] ?? null)}
                placeholder="Sin tope"
              />
            </label>
          ))}
        </div>
      </details>
    </Form>
  );
}
