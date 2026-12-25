/* What the person probably has to write down by now. The server says what; this only asks. */
import { api } from "../api";
import { Icon } from "../art";
import type { Due } from "../contract";
import { monthName } from "../format";
import { useOnce, type Ctx } from "../ui";
import type { Opened } from "./payments";

export function Dues({ ctx, due, setOpen }: { ctx: Ctx; due: Due[]; setOpen: (o: Opened) => void }) {
  const [busy, once] = useOnce();
  const dismiss = (d: Due) =>
    void once(async () => {
      const path = `/due/${encodeURIComponent(d.key)}/dismissed`;
      try {
        await api("PUT", path);
      } catch (e) {
        return ctx.say({ text: ctx.fail(e), bad: true });
      }
      // The button goes away with its line: the keyboard goes back to the top of the page.
      document.querySelector<HTMLElement>("main h1, h1")?.focus({ preventScroll: true });
      ctx.changed({ text: "Aviso quitado", undo: () => api("DELETE", path) });
    });
  if (!due.length) return null;
  return (
    <ul className="dues" aria-label="Pendiente de apuntar">
      {due.map(d => {
        const text =
          d.kind === "payday" ? `¿Ha llegado la nómina de ${monthName(d.month)}?` : `Falta el recibo de ${d.name}`;
        const inside = (
          <>
            <span>{text}</span>
            <Icon of="right" />
          </>
        );
        return (
          <li key={d.key} className="due">
            {d.kind === "payday" ? (
              <a className="due-go" href={"#/nomina/" + d.month}>
                {inside}
              </a>
            ) : (
              <button
                type="button"
                className="due-go"
                onClick={() => setOpen({ mode: "new", bill: { last4: d.last4, name: d.name } })}
              >
                {inside}
              </button>
            )}
            <button
              type="button"
              className="icon-btn"
              aria-label={`Quitar aviso: ${text}`}
              aria-disabled={busy}
              onClick={() => dismiss(d)}
            >
              <Icon of="close" />
            </button>
          </li>
        );
      })}
    </ul>
  );
}
