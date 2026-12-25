/* The house itself, where the other sections keep the wallet. A room lights up when its bill is noted. */
import type { Ref } from "react";
import type { House, HouseKey, HousePot } from "../../contract";
import { eur } from "../../format";
import { Amount } from "../../ui";
import { HouseIcon, ITEM, tint } from "./art";
import { leftOver, money, prev, words, type Bills } from "./rules";

const ROOF: HouseKey[] = ["internet", "insurance"];
const FLOORS: HouseKey[] = ["water", "power", "food", "community", "gas", "instalments", "mortgage"];
const STREET: HouseKey[] = ["property_tax", "waste", "gym"];

export function Stage({
  stage,
  house,
  data,
  bills,
  month,
  ahead,
  onRoom,
  onPot,
  onFirst,
  onSettings,
}: {
  stage: Ref<HTMLDivElement>;
  house: Ref<HTMLDivElement>;
  /** Undefined until it is known: the house stays dark. */
  data: House | undefined;
  bills: Bills;
  month: string;
  /** The month has not begun: what is on show is what it will bring. */
  ahead: boolean;
  onRoom: (key: HouseKey) => void;
  onPot: (pot: HousePot) => void;
  onFirst: () => void;
  onSettings: () => void;
}) {
  const room = (key: HouseKey, wide = false) => {
    const v = bills.get(key)?.get(month),
      on = v !== undefined,
      was = on ? prev(bills, key, month) : null,
      d = was ? v! - was.cents : null;
    const said = on
      ? `${ITEM[key].name}, ${eur(v)}${ahead ? ", previsto" : was ? ", " + words(d!, was.month, month) : ""}`
      : `${ITEM[key].name}, ${ahead ? "sin importe fijo" : "sin apuntar"}`;
    return (
      <button
        key={key}
        type="button"
        className={
          "h-room" + (wide ? " h-wide" : "") + (on ? " on" : "") + (on && money(v).length > 8 ? " h-long" : "")
        }
        style={tint(key)}
        data-item={key}
        aria-label={said}
        aria-disabled={!data}
        onClick={() => data && onRoom(key)}
      >
        <HouseIcon of={key} />
        <span>
          <span className="h-name">{ITEM[key].name}</span>
          {on && (
            <b>
              {money(v)}
              {!!d && (
                <svg className="h-arrow" viewBox="0 0 24 24" aria-hidden="true">
                  <path d={d > 0 ? "M12 20V5M5 12l7-7 7 7" : "M12 4v15M5 12l7 7 7-7"} />
                </svg>
              )}
            </b>
          )}
        </span>
      </button>
    );
  };
  const left = data && ahead ? leftOver(data) : null;
  return (
    <div className="h-stage" ref={stage}>
      <div className="h-total">
        {data && !data.pots.length ? (
          <div className="h-first">
            <h2>{data.bills.length ? "Falta una cuenta" : "La casa está apagada"}</h2>
            <p>
              Pon tu primera cuenta y verás lo que queda para la casa. Apuntar recibos ya puedes, tocando una
              habitación.
            </p>
            <div>
              <button type="button" className="h-light" onClick={onFirst}>
                Poner la primera cuenta
              </button>
              <button type="button" className="h-ghost" onClick={onSettings}>
                Ajustar recibos
              </button>
            </div>
          </div>
        ) : (
          <>
            <div className="h-total-line">
              <p>{left ? "Queda tras los fijos" : "Queda para la casa"}</p>
              <button type="button" className="h-ghost" onClick={onSettings} disabled={!data}>
                Cuentas y recibos
              </button>
            </div>
            <p className="h-big">
              {data ? <Amount cents={left?.cents ?? data.total_cents} /> : <span aria-hidden="true">···</span>}
            </p>
            <div className="h-pots">
              {left?.pots.map(p => (
                <div key={p.id}>
                  <span>{p.name}</span>
                  <b>{money(p.cents)}</b>
                </div>
              ))}
              {(left ? [] : data?.pots)?.map(p => (
                <button
                  key={p.id}
                  type="button"
                  aria-label={`${p.name}, ${eur(p.cents)}. Corregir saldo`}
                  onClick={() => onPot(p)}
                >
                  <span>{p.name}</span>
                  <b>{money(p.cents)}</b>
                </button>
              ))}
            </div>
          </>
        )}
      </div>
      <div className="h-house" ref={house}>
        <div className="h-floors">
          <div className="h-roof">{ROOF.map(k => room(k))}</div>
          {FLOORS.map(k => room(k, k === "mortgage"))}
        </div>
        <div className="h-street">{STREET.map(k => room(k))}</div>
      </div>
    </div>
  );
}
