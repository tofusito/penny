/* How bills are read: each one against the previous bill of the same thing, whatever month that was.
   Nothing here touches balances: the server keeps those. */
import type { House, HouseKey } from "../../contract";
import { eur, hidden, monthName, shiftMonth } from "../../format";

/** Whole euros stay short; cents show when there are any. The sign never falls to the next line. */
export const money = (cents: number) =>
  (hidden() || cents % 100 ? eur(cents) : eur(cents).replace(/,00(?=\s)/, "")).replace(/\s€/, "\u00a0€");
export const signed = (cents: number) => (cents > 0 ? "+" : "−") + money(Math.abs(cents));

export type Bills = Map<HouseKey, Map<string, number>>;
export function byItem(house: House | undefined): Bills {
  const all: Bills = new Map();
  for (const b of house?.bills ?? []) {
    let mine = all.get(b.key);
    if (!mine) all.set(b.key, (mine = new Map()));
    mine.set(b.month, b.cents);
  }
  return all;
}
/** The fixed bills as they will be noted when next month begins. */
export function coming(house: House | undefined): Bills {
  const month = house ? shiftMonth(house.today.slice(0, 7), 1) : "";
  return new Map(house?.fixed.map(f => [f.key, new Map([[month, f.cents]])]));
}
/** What a month's money leaves once its fixed bills are paid, in all and in each account. */
export function leftOver(house: House) {
  const pots = house.pots.map(p => ({
    ...p,
    cents: house.fixed.reduce(
      (left, f) => left - (house.items.find(i => i.key === f.key)!.pot_id === p.id ? f.cents : 0),
      p.monthly_cents,
    ),
  }));
  return { pots, cents: pots.reduce((a, p) => a + p.cents, 0) };
}
/** Bills of one thing before a month, oldest first. */
export const earlier = (bills: Bills, key: HouseKey, month: string) =>
  [...(bills.get(key) ?? [])].filter(([m]) => m < month).sort(([a], [b]) => a.localeCompare(b));
export const prev = (bills: Bills, key: HouseKey, month: string) => {
  const last = earlier(bills, key, month).at(-1);
  return last ? { month: last[0], cents: last[1] } : null;
};

/** "noviembre", with its year once the name alone would point to the wrong one. */
export const named = (m: string, seenFrom: string) =>
  m <= shiftMonth(seenFrom, -12) ? `${monthName(m)} de ${m.slice(0, 4)}` : monthName(m);

export const tone = (d: number) => (d > 0 ? "up" : d < 0 ? "down" : "");
export const words = (d: number, than: string, seenFrom: string) =>
  d
    ? `${money(Math.abs(d))} ${d > 0 ? "más" : "menos"} que en ${named(than, seenFrom)}`
    : `Igual que en ${named(than, seenFrom)}`;

/** A short remark on a bill: a run of three or more is worth telling, else what came before. */
export function note(bills: Bills, key: HouseKey, month: string): string {
  const v = bills.get(key)?.get(month),
    before = earlier(bills, key, month),
    last = before.at(-1);
  if (v === undefined || !last) return "";
  for (const [higher, word] of [
    [true, "alto"],
    [false, "bajo"],
  ] as const) {
    let i = before.length;
    while (i && (higher ? before[i - 1][1] < v : before[i - 1][1] > v)) i--;
    if (before.length - i >= 3)
      return i ? `Lo más ${word} desde ${named(before[i - 1][0], month)}` : `Lo más ${word} que has apuntado`;
  }
  return `En ${named(last[0], month)}, ${money(last[1])}`;
}

export const list = (a: string[]) => (a.length < 2 ? a.join("") : a.slice(0, -1).join(", ") + " y " + a.at(-1));

export const EVERY: Record<number, string> = {
  1: "Cada mes",
  2: "Cada 2 meses",
  3: "Cada 3 meses",
  6: "Cada 6 meses",
  12: "Una vez al año",
};
/** "Consumo de octubre", for bills that arrive after what they charge for. */
export const used = (month: string, lag: number) =>
  lag > 0 ? `Consumo de ${named(shiftMonth(month, -lag), month)}` : "";
