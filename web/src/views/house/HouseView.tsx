/* "Casa": what the home costs and what is left for it. */
import { useEffect, useLayoutEffect, useMemo, useRef, useState } from "react";
import { api } from "../../api";
import type { House, HouseKey, HousePot } from "../../contract";
import { cap, monthName, shiftMonth, today } from "../../format";
import { Page } from "../../frame";
import { calm, wide } from "../../layers";
import { Failure, Loading, useLoad, type Ctx } from "../../ui";
import { MonthPicker } from "../MonthView";
import { ITEM, KEYS, Tile } from "./art";
import { byItem, coming, leftOver, money, named, prev, tone, used, words, type Bills } from "./rules";
import { BalanceSheet, BillSheet, FixedSheet, PotSheet, SettingsSheet } from "./sheets";
import { Stage } from "./Stage";
import { Trends } from "./Trends";

type Layer = { bill: HouseKey } | { pot: number } | "settings" | "first" | "fixed" | null;

export function HouseView({
  ctx,
  month: chosen,
  setMonth,
}: {
  ctx: Ctx;
  month: string;
  setMonth: (m: string) => void;
}) {
  const { data, stale, error, reload } = useLoad(ctx, "house", () => api<House>("GET", "/house"));
  const now = (data?.today ?? today()).slice(0, 7);
  // Next month can be seen before it begins, only here: the other sections share a month that has.
  const [next, setNext] = useState<string | null>(null);
  const month = next ?? chosen,
    ahead = month > now;
  const go = (m: string) => {
    setNext(m > now ? m : null);
    if (m <= now) setMonth(m);
  };
  const real = useMemo(() => byItem(data), [data]);
  const bills = useMemo(() => (ahead ? coming(data) : real), [ahead, data, real]);
  const [tab, setTab] = useState<"month" | "trends">("month");
  const [layer, setLayer] = useState<Layer>(null);
  const stage = useRef<HTMLDivElement>(null),
    house = useRef<HTMLDivElement>(null),
    noted = useRef(false);

  const room = layer && typeof layer === "object" && "bill" in layer ? layer.bill : null;
  // Opening a room brings the camera up to it; it stays a moment to see it light up.
  useLayoutEffect(() => {
    const h = house.current!,
      s = stage.current!;
    const back = () => {
      h.style.transform = "";
      s.classList.remove("zoomed");
    };
    if (!room) {
      const t = setTimeout(back, noted.current && !calm() ? 420 : 0);
      noted.current = false;
      return () => clearTimeout(t);
    }
    const e = h.querySelector<HTMLElement>(`[data-item="${room}"]`)!;
    let x = 0,
      y = 0;
    for (let n: HTMLElement | null = e; n && n !== h; n = n.offsetParent as HTMLElement | null) {
      x += n.offsetLeft;
      y += n.offsetTop;
    }
    const z = e.classList.contains("h-wide") ? 1.12 : 1.55,
      cx = s.clientWidth / 2 - h.offsetLeft,
      cy = (wide() ? s.clientHeight * 0.45 : 200) - h.offsetTop;
    s.scrollTop = 0;
    s.classList.add("zoomed");
    h.style.transform = `translate(${cx - (x + e.offsetWidth / 2) * z}px,${cy - (y + e.offsetHeight / 2) * z}px) scale(${z})`;
  }, [room]);
  // While a room is open the page does not step back: the house stays in sight above the sheet.
  useLayoutEffect(() => {
    if (!room) return;
    document.documentElement.dataset.peek = "";
    return () => {
      delete document.documentElement.dataset.peek;
    };
  }, [room]);
  // A month chosen elsewhere never runs ahead of today.
  useEffect(() => {
    if (chosen > now) setMonth(now);
  }, [now, chosen, setMonth]);

  const open = (bill: HouseKey) => {
    if (ahead) return setLayer("fixed");
    if (!wide() && scrollY > 0) scrollTo(0, 0);
    setLayer({ bill });
  };
  const pot = layer && typeof layer === "object" && "pot" in layer ? data?.pots.find(p => p.id === layer.pot) : null;

  return (
    <Page
      ctx={ctx}
      full
      name="h-page"
      mini={data?.pots.length ? (ahead ? leftOver(data).cents : data.total_cents) : null}
      left={
        <>
          <h1 className="sr" tabIndex={-1}>
            Casa
          </h1>
          <MonthPicker month={month} setMonth={go} last={shiftMonth(now, 1)} />
        </>
      }
      hero={
        <Stage
          stage={stage}
          house={house}
          data={data}
          bills={bills}
          month={month}
          ahead={ahead}
          onRoom={open}
          onPot={(p: HousePot) => setLayer({ pot: p.id })}
          onFirst={() => setLayer("first")}
          onSettings={() => setLayer("settings")}
        />
      }
    >
      <div className={"seg h-tabs" + (tab === "trends" ? " h-second" : "")} role="group" aria-label="Vistas de la casa">
        <button type="button" aria-pressed={tab === "month"} onClick={() => setTab("month")}>
          {cap(monthName(month))}
        </button>
        <button type="button" aria-pressed={tab === "trends"} onClick={() => setTab("trends")}>
          Tendencias
        </button>
      </div>
      {error && <Failure text={error} retry={reload} />}
      {!data && !error && <Loading />}
      {data && (
        <div className={"h-content" + (stale ? " stale" : "")}>
          {tab === "trends" ? (
            <Trends data={data} bills={real} month={ahead ? now : month} />
          ) : ahead ? (
            <Ahead data={data} noted={real} month={month} open={() => setLayer("fixed")} />
          ) : (
            <Month data={data} bills={bills} month={month} open={open} />
          )}
        </div>
      )}
      {data && room && (
        <BillSheet
          key={room + month}
          ctx={ctx}
          data={data}
          bills={bills}
          month={month}
          item={room}
          onClose={saved => {
            noted.current = saved;
            setLayer(null);
          }}
        />
      )}
      {pot && <BalanceSheet ctx={ctx} data={data!} pot={pot} onClose={() => setLayer(null)} />}
      {data && layer === "settings" && <SettingsSheet ctx={ctx} data={data} onClose={() => setLayer(null)} />}
      {data && layer === "fixed" && <FixedSheet ctx={ctx} data={data} onClose={() => setLayer(null)} />}
      {layer === "first" && (
        <PotSheet ctx={ctx} pot={null} onClose={() => setLayer(null)} onSaved={() => setLayer("settings")} />
      )}
    </Page>
  );
}

/** What a bill with no amount this month says: how often it comes and what the last one was. */
function unnoted(data: House, bills: Bills, k: HouseKey, month: string) {
  const set = data.items.find(i => i.key === k)!,
    was = prev(bills, k, month);
  if (set.every === 12) return was ? `Una vez al año, en ${named(was.month, month)}` : "Una vez al año";
  const last = was ? `En ${named(was.month, month)}, ${money(was.cents)}` : "";
  if (set.every > 1) return [`Cada ${set.every} meses`, last].filter(Boolean).join(". ");
  return [used(month, set.lag_months), last].filter(Boolean).join(". ") || "Sin recibos todavía";
}

/** Next month before it begins: the fixed bills it will bring. Nothing here is noted yet. */
function Ahead({ data, noted, month, open }: { data: House; noted: Bills; month: string; open: () => void }) {
  const sum = data.fixed.reduce((a, f) => a + f.cents, 0),
    comes = data.pots.reduce((a, p) => a + p.monthly_cents, 0);
  return (
    <div className="h-block">
      <div>
        <h2>{sum ? `${money(sum)} fijos en ${monthName(month)}` : "Aún no hay recibos fijos"}</h2>
        <p className="h-mut">
          {sum
            ? `${comes ? `Entran ${money(comes)}. ` : ""}Es una previsión: se apuntan solos al empezar ${monthName(month)} y hasta entonces no se restan de ningún saldo.`
            : `Pon lo que cuesta igual cada mes y ${monthName(month)} saldrá ya hecho.`}
        </p>
      </div>
      <button type="button" className="btn" onClick={open}>
        {sum ? "Cambiar los fijos" : "Poner recibos fijos"}
      </button>
      <ul className="h-rows">
        {KEYS.map(k => {
          const f = data.fixed.find(x => x.key === k);
          return (
            <li key={k} className="h-row">
              <Tile of={k} />
              <span>
                <b>{ITEM[k].name}</b>
                <span>{f ? "Fijo cada mes" : unnoted(data, noted, k, month)}</span>
              </span>
              <span className={f ? "h-amount" : "h-amount h-todo"}>{f ? money(f.cents) : "A mano"}</span>
            </li>
          );
        })}
      </ul>
    </div>
  );
}

function Month({
  data,
  bills,
  month,
  open,
}: {
  data: House;
  bills: Bills;
  month: string;
  open: (k: HouseKey) => void;
}) {
  const sum = KEYS.reduce((a, k) => a + (bills.get(k)?.get(month) ?? 0), 0);
  const any = KEYS.some(k => bills.get(k)?.has(month));
  const status = (k: HouseKey) => {
    const v = bills.get(k)?.get(month),
      was = prev(bills, k, month);
    if (v !== undefined) {
      if (!was) return data.fixed.some(f => f.key === k && f.cents === v) ? "Fijo cada mes" : "Primer recibo apuntado";
      return <span className={tone(v - was.cents)}>{words(v - was.cents, was.month, month)}</span>;
    }
    return unnoted(data, bills, k, month);
  };
  // Set this month, so they start with the next one.
  const waiting = month === data.today.slice(0, 7) && data.fixed.some(f => !bills.get(f.key)?.has(month));
  return (
    <div className="h-block">
      <div>
        <h2>{any ? `${money(sum)} apuntados` : "Aún no has apuntado nada"}</h2>
        <p className="h-mut">
          Apunta solo lo que llegue.{data.pots.length ? " Se resta de su cuenta." : ""}
          {waiting
            ? ` Los fijos se apuntan solos desde ${monthName(shiftMonth(month, 1))}.`
            : data.fixed.length
              ? " Los fijos se apuntan solos cada mes."
              : ""}
        </p>
      </div>
      <ul className="h-rows">
        {KEYS.map(k => {
          const v = bills.get(k)?.get(month);
          return (
            <li key={k}>
              <button type="button" className="h-row" onClick={() => open(k)}>
                <Tile of={k} />
                <span>
                  <b>{ITEM[k].name}</b>
                  <span>{status(k)}</span>
                </span>
                <span className={v === undefined ? "h-amount h-todo" : "h-amount"}>
                  {v === undefined ? "Apuntar" : money(v)}
                </span>
              </button>
            </li>
          );
        })}
      </ul>
    </div>
  );
}
