/* The month as bubbles: the bigger the circle, the more money. */
import { useLayoutEffect, useRef, useState } from "react";
import { Art } from "../art";
import type { Category } from "../contract";
import { eur, hidden, NAME } from "../format";

/** One category with something in it this month. `id` is the address of its detail. */
export interface Item {
  id: Category | "sin";
  key: Category | "none";
  spent: number;
  cap: number | null;
  count: number;
}
/** Never while figures are hidden: it would tell which is bigger. */
export const isOver = (i: Pick<Item, "spent" | "cap">) => !hidden() && i.cap !== null && i.spent > i.cap;
export const href = (i: Item) => `#/bolsillos/${i.id}`;
/** How much of the cap is used, from 0 to 1. A month of refunds uses none; any spend uses up a cap of zero. */
export const usedOf = (spent: number, cap: number) => (cap ? Math.max(0, Math.min(1, spent / cap)) : spent > 0 ? 1 : 0);

const MIN = 100,
  GAP = 6;

/** Biggest first, each circle drops to the highest free spot, nearest the middle. Never leaves the width. */
function pack(sizes: number[], width: number) {
  const placed: { x: number; y: number; r: number }[] = [];
  for (const size of sizes) {
    const r = size / 2;
    let best = { x: width / 2, y: Infinity, r };
    for (let x = r; x <= width - r + 0.5; x += 2) {
      let y = r;
      for (const p of placed) {
        const dx = Math.abs(p.x - x),
          reach = p.r + r + GAP;
        if (dx < reach) y = Math.max(y, p.y + Math.sqrt(reach * reach - dx * dx));
      }
      if (y < best.y - 1 || (Math.abs(y - best.y) <= 1 && Math.abs(x - width / 2) < Math.abs(best.x - width / 2)))
        best = { x, y, r };
    }
    placed.push(best);
  }
  return { placed, height: Math.ceil(Math.max(0, ...placed.map(p => p.y + p.r))) };
}

/** `items`: most spent first; in the fixed order while amounts are hidden, so that nothing gives them away. */
export function Bubbles({ items }: { items: Item[] }) {
  const box = useRef<HTMLUListElement>(null);
  const [width, setWidth] = useState(0);
  useLayoutEffect(() => {
    const el = box.current!;
    const see = () => setWidth(el.clientWidth);
    see();
    const ro = new ResizeObserver(see);
    ro.observe(el);
    return () => ro.disconnect();
  }, []);
  const top = Math.max(1, ...items.map(i => i.spent));
  const max = Math.max(MIN + 20, Math.min(200, width * 0.54));
  // Area, not width, follows the money, above a floor that keeps the name readable.
  const size = (i: Item) =>
    hidden()
      ? Math.min(112, (width - GAP * 2) / 3)
      : Math.round(Math.sqrt(MIN * MIN + ((max * max - MIN * MIN) * Math.max(0, i.spent)) / top));
  const sizes = items.map(size);
  const { placed, height } = pack(sizes, width);
  return (
    <ul className="bubbles" ref={box} style={{ height }}>
      {width > 0 &&
        items.map((i, n) => {
          const over = isOver(i),
            p = placed[n],
            d = sizes[n];
          const part = i.cap === null || hidden() ? null : usedOf(i.spent, i.cap);
          return (
            <li
              key={i.id}
              style={{ left: p.x - p.r, top: p.y - p.r, width: d, height: d, "--n": n } as React.CSSProperties}
            >
              <a className={`bubble c-${i.key}` + (over ? " is-over" : "") + (d >= 140 ? " large" : "")} href={href(i)}>
                {part !== null && (
                  <svg className="bubble-ring" viewBox="0 0 100 100" aria-hidden="true">
                    <circle cx="50" cy="50" r="47" />
                    {part > 0 && (
                      <circle cx="50" cy="50" r="47" pathLength="100" strokeDasharray={`${part * 100} 100`} />
                    )}
                  </svg>
                )}
                <span className="bubble-art">
                  <Art of={i.key} />
                </span>
                <span className="bubble-name">{NAME[i.key]}</span>
                <b style={{ fontSize: Math.max(10, Math.min(d >= 140 ? 24 : 16, (d * 1.45) / eur(i.spent).length)) }}>
                  {eur(i.spent)}
                </b>
                {over && (
                  <span className="flag" aria-hidden="true">
                    !
                  </span>
                )}
                {i.cap !== null && (
                  <span className="sr">
                    {over ? "Pasa del tope de " : "Tope "}
                    {eur(i.cap)}
                  </span>
                )}
              </a>
            </li>
          );
        })}
    </ul>
  );
}
