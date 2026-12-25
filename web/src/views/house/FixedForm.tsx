/* What costs the same every month, set once in Settings. The server notes it when each month begins. */
import { api } from "../../api";
import type { House, HouseFixed } from "../../contract";
import { asText, cents, monthName, shiftMonth } from "../../format";
import { Form, type Ctx } from "../../ui";
import { ITEM, KEYS, Tile } from "./art";

export function FixedForm({ ctx, data, onSaved }: { ctx: Ctx; data: House; onSaved?: () => void }) {
  const from = monthName(shiftMonth(data.today.slice(0, 7), 1));
  const monthly = KEYS.filter(k => data.items.find(i => i.key === k)?.every === 1);
  return (
    <Form
      ctx={ctx}
      submit="Guardar recibos fijos"
      onSubmit={async f => {
        const fixed = monthly.flatMap((key): HouseFixed[] => {
          const typed = String(f.get(key) ?? "").trim();
          if (!typed) return [];
          const amount = cents(typed);
          if (!amount) throw new Error(`Revisa ${ITEM[key].name}: escribe un importe como 48,20 o déjalo vacío`);
          return [{ key, cents: amount }];
        });
        await api("PUT", "/house/fixed", fixed);
        onSaved?.();
        ctx.changed({ text: `Recibos fijos guardados desde ${from}` });
      }}
    >
      <div className="h-fixed">
        {monthly.map(k => (
          <label key={k}>
            <Tile of={k} />
            <span>{ITEM[k].name}</span>
            <input
              name={k}
              inputMode="decimal"
              autoComplete="off"
              defaultValue={asText(data.fixed.find(x => x.key === k)?.cents ?? null)}
              placeholder="A mano"
            />
          </label>
        ))}
      </div>
    </Form>
  );
}
