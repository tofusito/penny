import { useState, type ReactNode } from "react";
import { api } from "../api";
import type { Account, AccountEdit, AccountNew, Group, UnitsEdit } from "../contract";
import { decimal, eur, shortDate, signedCents, units } from "../format";
import { Sheet } from "../layers";
import { Form, Revealed, useOnce, type Ctx } from "../ui";
import { AccountFacts, GROUP, MONEY } from "./Wealth";

const text = (f: FormData, name: string) => String(f.get(name) ?? "").trim();
const readUnits = (value: string) => {
  const u = units(value);
  if (u === null) throw new Error("Escribe las participaciones con hasta 6 decimales, por ejemplo 12,5");
  return u;
};

function Quote({ value }: { value?: string }) {
  return (
    <label>
      Código para buscar el precio
      <input
        name="quote"
        maxLength={20}
        autoComplete="off"
        autoCapitalize="characters"
        spellCheck={false}
        defaultValue={value}
      />
      <span className="meta">El ISIN del fondo, o el símbolo de Yahoo Finance si cotiza en bolsa.</span>
    </label>
  );
}

export function NewAccount({ ctx, invest, onClose }: { ctx: Ctx; invest: boolean; onClose: () => void }) {
  const what = invest ? "inversión" : "cuenta";
  return (
    <Sheet title={`Añadir ${what}`} onClose={onClose}>
      <Form
        ctx={ctx}
        submit={`Añadir ${what}`}
        onSubmit={async f => {
          const name = text(f, "name");
          if (!name) throw new Error("Pon un nombre");
          const cents = signedCents(text(f, "cents"));
          if (cents === null || (invest && cents < 0))
            throw new Error(
              invest ? "Escribe cuánto vale ahora, por ejemplo 1.200,00" : "Escribe el saldo, por ejemplo 1.200,00",
            );
          const quote = invest ? text(f, "quote").toUpperCase() : "";
          if (invest && !quote) throw new Error("Escribe el ISIN o el símbolo");
          const group = invest ? "investment" : (text(f, "group") as Group);
          const body: AccountNew = {
            name,
            group,
            cents,
            quote: invest ? quote : null,
            units: invest && text(f, "units") ? readUnits(text(f, "units")) : null,
          };
          await api("POST", "/accounts", body);
          onClose();
          ctx.changed({ text: `Añadida: ${name}` });
        }}
      >
        <label>
          Nombre
          <input name="name" maxLength={60} autoComplete="off" />
        </label>
        {!invest && (
          <label>
            Para qué es
            <select name="group">
              {MONEY.map(g => (
                <option key={g} value={g}>
                  {GROUP[g]}
                </option>
              ))}
            </select>
          </label>
        )}
        <label>
          {invest ? "Cuánto vale ahora, en euros" : "Saldo de ahora, en euros"}
          <input
            name="cents"
            inputMode={invest ? "decimal" : "text"}
            autoComplete="off"
            placeholder="0,00"
            className="huge"
          />
          {!invest && <span className="meta">En descubierto, con un menos delante.</span>}
        </label>
        {invest && (
          <>
            <Quote />
            <label>
              Participaciones (si las sabes)
              <input name="units" inputMode="decimal" autoComplete="off" />
              <span className="meta">Si lo dejas vacío, se estiman con el primer precio.</span>
            </label>
          </>
        )}
      </Form>
    </Sheet>
  );
}

type Mode = "view" | "balance" | "units" | "edit";
const TITLE: Record<Exclude<Mode, "view">, string> = {
  balance: "Poner el saldo real",
  units: "Cambiar participaciones",
  edit: "Editar cuenta",
};

export function AccountSheet({
  ctx,
  a,
  onClose,
  children,
}: {
  ctx: Ctx;
  a: Account;
  onClose: () => void;
  children?: ReactNode;
}) {
  const [mode, setMode] = useState<Mode>("view");
  const [busy, once] = useOnce();
  const [error, setError] = useState("");
  const [split, setSplit] = useState(false); // came from the doubtful price: the holding was split
  const path = `/accounts/${a.id}`;
  const done = (toast: Parameters<Ctx["changed"]>[0]) => {
    onClose();
    ctx.changed(toast);
  };
  const tap = (run: () => Promise<unknown>, after: () => void) =>
    once(async () => {
      setError("");
      try {
        await run();
        after();
      } catch (e) {
        setError(ctx.fail(e));
      }
    });
  const back = (
    <button
      type="button"
      className="btn"
      onClick={() => {
        setMode("view");
        setSplit(false);
        [...document.querySelectorAll<HTMLElement>("dialog[open] h2")].at(-1)?.focus();
      }}
    >
      Volver
    </button>
  );
  const v = a.investment,
    m = a.money;
  return (
    <Sheet title={mode === "view" ? a.name : TITLE[mode]} onClose={onClose}>
      {mode === "view" && (
        <>
          <div className={"ticket c-" + a.group}>
            <b>{eur(a.value_cents)}</b>
            <span>
              {GROUP[a.group]}
              {a.closed ? ", cerrada" : ""}
            </span>
          </div>
          {v?.price_state === "check" && !a.closed && v.new_price !== null && (
            <section className="ask-price" aria-labelledby="ask-price">
              <h3 id="ask-price">¿Es bueno el precio nuevo?</h3>
              <p>
                Llega {decimal(v.new_price)}
                {" € y el último era "}
                {v.price !== null ? `${decimal(v.price)} €` : "desconocido"}. Cambia tanto que aún no se ha aplicado.
              </p>
              <div className="actions">
                <button
                  className="btn pri"
                  aria-disabled={busy}
                  onClick={() =>
                    tap(
                      () => api("POST", path + "/price", { accept: true }),
                      () => done({ text: "Precio nuevo aplicado" }),
                    )
                  }
                >
                  Es correcto
                </button>
                <button
                  className="btn"
                  aria-disabled={busy}
                  onClick={() =>
                    tap(
                      () => api("POST", path + "/price", { accept: false }),
                      () => done({ text: "Precio nuevo descartado" }),
                    )
                  }
                >
                  No lo uses
                </button>
                <button
                  className="btn"
                  onClick={() => {
                    setSplit(true);
                    setMode("units");
                  }}
                >
                  La acción se ha dividido
                </button>
              </div>
              <p className="meta">
                Si la acción se ha dividido, no des el precio por bueno sin más: saldría una pérdida que no existe.
              </p>
            </section>
          )}
          <div className="facts">
            <AccountFacts a={a} />
            {m && m.estimated && (
              <p className="meta">
                El saldo real fue de {eur(m.reading.cents)}. Después cuentan los cargos en cuenta, los pagos con sus
                tarjetas, tus traspasos y tu nómina.
              </p>
            )}
            {m && (
              <p className="meta">
                Último saldo puesto por {m.reading.by === "fino" ? "tu asistente" : "ti"} el {shortDate(m.reading.at)}.
              </p>
            )}
            {v && (
              <p className="meta">
                Participaciones: {v.units === null ? "sin calcular todavía" : decimal(v.units)}. Código: {v.quote}
              </p>
            )}
            {v?.price_state === "waiting" && <p className="meta">Mientras tanto, vale lo que pusiste al empezar.</p>}
            {v?.price_state === "stale" && (
              <p className="meta">No llega un precio nuevo desde hace días. El valor usa el último.</p>
            )}
          </div>
          {children}
          <p className="form-error" role="alert">
            {error}
          </p>
          {a.closed ? (
            <div className="actions">
              <button
                className="btn pri"
                aria-disabled={busy}
                onClick={() =>
                  tap(
                    () => api("POST", path + "/reopen"),
                    () => done({ text: `Reabierta: ${a.name}` }),
                  )
                }
              >
                Reabrir cuenta
              </button>
            </div>
          ) : (
            <>
              <div className="actions">
                {m && (
                  <button className="btn pri" onClick={() => setMode("balance")}>
                    Poner saldo real
                  </button>
                )}
                {v && (
                  <button className="btn pri" onClick={() => setMode("units")}>
                    Cambiar participaciones
                  </button>
                )}
                <button className="btn" onClick={() => setMode("edit")}>
                  Editar
                </button>
              </div>
              <div className="actions">
                {m?.can_undo && (
                  <button
                    className="btn"
                    aria-disabled={busy}
                    onClick={() =>
                      tap(
                        () => api("DELETE", path + "/reading"),
                        () => done({ text: "Último saldo deshecho" }),
                      )
                    }
                  >
                    Deshacer último saldo
                  </button>
                )}
                <button
                  className="btn danger"
                  aria-disabled={busy}
                  onClick={() =>
                    tap(
                      () => api("POST", path + "/close"),
                      () => done({ text: `Cerrada: ${a.name}`, undo: () => api("POST", path + "/reopen") }),
                    )
                  }
                >
                  Cerrar cuenta
                </button>
              </div>
              <p className="meta">Al cerrarla deja de sumar desde hoy. Su historial se queda.</p>
            </>
          )}
        </>
      )}
      {mode === "balance" && (
        <Form
          ctx={ctx}
          submit="Guardar saldo"
          extra={back}
          onSubmit={async f => {
            const cents = signedCents(text(f, "cents"));
            if (cents === null) throw new Error("Escribe el saldo, por ejemplo 1.200,00");
            await api("POST", path + "/reading", { cents });
            done({ text: `Saldo guardado en ${a.name}`, undo: () => api("DELETE", path + "/reading") });
          }}
        >
          <label>
            Lo que hay ahora en {a.name}, en euros
            <input name="cents" autoFocus autoComplete="off" className="huge" placeholder="0,00" />
            <span className="meta">En descubierto, con un menos delante.</span>
          </label>
        </Form>
      )}
      {mode === "units" && v && (
        <Revealed show={ctx.reveal}>
          <Form
            ctx={ctx}
            submit="Guardar participaciones"
            extra={back}
            onSubmit={async f => {
              const reason = text(f, "reason") as UnitsEdit["reason"] | "";
              const body = { units: readUnits(text(f, "units")), reason };
              if (!reason) throw new Error("Di por qué cambian las participaciones");
              if (reason === "split" && v.units !== null && Number(body.units) === Number(v.units))
                throw new Error("Pon las participaciones que tienes después de la división");
              await api("PUT", path + "/units", body);
              done({
                text:
                  v.price === null ? "Guardado. Se verán cuando llegue el primer precio" : "Participaciones guardadas",
              });
            }}
          >
            <label>
              Participaciones que tienes ahora
              <input
                name="units"
                inputMode="decimal"
                autoFocus
                autoComplete="off"
                className="huge"
                defaultValue={split ? "" : (v.units?.replace(".", ",") ?? "")}
              />
            </label>
            <fieldset>
              <legend>¿Por qué cambian?</legend>
              {v.price !== null && (
                <label className="option">
                  <input type="radio" name="reason" value="trade" />
                  <span>
                    <b>He comprado o vendido</b>
                    <span>La diferencia cuenta como dinero que pones o sacas.</span>
                  </span>
                </label>
              )}
              <label className="option">
                <input type="radio" name="reason" value="correction" defaultChecked={v.price === null} />
                <span>
                  <b>Corrijo el dato</b>
                  <span>Estaba mal apuntado. No es dinero nuevo ni ganancia.</span>
                </span>
              </label>
              {v.price !== null && (
                <label className="option">
                  <input type="radio" name="reason" value="split" defaultChecked={split} />
                  <span>
                    <b>La acción se ha dividido</b>
                    <span>
                      Solo cambian las participaciones. Ni lo aportado ni el resultado.
                      {v.price_state === "check" && " El precio nuevo se da por bueno."}
                    </span>
                  </span>
                </label>
              )}
              {v.price === null && (
                <p className="meta">
                  Para apuntar compras, ventas o una división hace falta el primer precio, que puede tardar hasta una
                  hora.
                </p>
              )}
            </fieldset>
          </Form>
        </Revealed>
      )}
      {mode === "edit" && (
        <Form
          ctx={ctx}
          submit="Guardar cuenta"
          extra={back}
          onSubmit={async f => {
            const name = text(f, "name");
            if (!name) throw new Error("Pon un nombre a la cuenta");
            const quote = v ? text(f, "quote").toUpperCase() : "";
            if (v && !quote) throw new Error("Escribe el ISIN o el símbolo");
            const body: AccountEdit = {
              name,
              group: v ? "investment" : (text(f, "group") as Group),
              quote: v ? quote : null,
            };
            await api("PUT", path, body);
            done({ text: "Cuenta guardada" });
          }}
        >
          <label>
            Nombre
            <input name="name" autoFocus maxLength={60} autoComplete="off" defaultValue={a.name} />
          </label>
          {m && (
            <label>
              Para qué es
              <select name="group" defaultValue={a.group}>
                {MONEY.map(g => (
                  <option key={g} value={g}>
                    {GROUP[g]}
                  </option>
                ))}
              </select>
            </label>
          )}
          {v && <Quote value={v.quote} />}
        </Form>
      )}
    </Sheet>
  );
}
