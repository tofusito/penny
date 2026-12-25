/* "Casa": what the home costs and what is left for it. */
import { useEffect, useLayoutEffect, useMemo, useRef, useState } from "react";
import { api } from "../../api";
import type { House, HouseKey, HousePot } from "../../contract";
import { cap, monthName, today } from "../../format";
import { Page } from "../../frame";
import { calm, wide } from "../../layers";
import { Failure, Loading, useLoad, type Ctx } from "../../ui";
import { MonthPicker } from "../MonthView";
import { ITEM, KEYS, Tile } from "./art";
import { byItem, money, named, prev, tone, used, words, type Bills } from "./rules";
import { BalanceSheet, BillSheet, PotSheet, SettingsSheet } from "./sheets";
import { Stage } from "./Stage";
import { Trends } from "./Trends";

type Layer = { bill: HouseKey } | { pot: number } | "settings" | "first" | null;

export function HouseView({ ctx, month, setMonth }: { ctx: Ctx; month: string; setMonth: (m: string) => void }) {
  const { data, stale, error, reload } = useLoad(ctx, "house", () => api<House>("GET", "/house"));
  const bills = useMemo(() => byItem(data), [data]);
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
    const now = (data?.today ?? today()).slice(0, 7);
    if (month > now) setMonth(now);
  }, [data, month, setMonth]);

  const open = (bill: HouseKey) => {
    if (!wide() && scrollY > 0) scrollTo(0, 0);
    setLayer({ bill });
  };
  const pot = layer && typeof layer === "object" && "pot" in layer ? data?.pots.find(p => p.id === layer.pot) : null;

  return (
    <Page
      ctx={ctx}
      full
      name="h-page"
      mini={data?.pots.length ? data.total_cents : null}
      left={
        <>
          <h1 className="sr" tabIndex={-1}>
            Casa
          </h1>
          <MonthPicker month={month} setMonth={setMonth} />
        </>
      }
      hero={
        <Stage
          stage={stage}
          house={house}
          data={data}
          bills={bills}
          month={month}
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
          {tab === "month" ? (
            <Month data={data} bills={bills} month={month} open={open} />
          ) : (
            <Trends data={data} bills={bills} month={month} />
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
      {layer === "first" && (
        <PotSheet ctx={ctx} pot={null} onClose={() => setLayer(null)} onSaved={() => setLayer("settings")} />
      )}
    </Page>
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
    const set = data.items.find(i => i.key === k)!,
      v = bills.get(k)?.get(month),
      was = prev(bills, k, month);
    if (v !== undefined) {
      if (!was) return data.fixed.some(f => f.key === k && f.cents === v) ? "Fijo cada mes" : "Primer recibo apuntado";
      return <span className={tone(v - was.cents)}>{words(v - was.cents, was.month, month)}</span>;
    }
    const from = used(month, set.lag_months);
    if (set.every === 12) return was ? `Una vez al año, en ${named(was.month, month)}` : "Una vez al año";
    const last = was ? `En ${named(was.month, month)}, ${money(was.cents)}` : "";
    if (set.every > 1) return [`Cada ${set.every} meses`, last].filter(Boolean).join(". ");
    return [from, last].filter(Boolean).join(". ") || "Sin recibos todavía";
  };
  return (
    <div className="h-block">
      <div>
        <h2>{any ? `${money(sum)} apuntados` : "Aún no has apuntado nada"}</h2>
        <p className="h-mut">
          Apunta solo lo que llegue.{data.pots.length ? " Se resta de su cuenta." : ""}
          {data.fixed.length ? " Los fijos se apuntan solos cada mes." : ""}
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
