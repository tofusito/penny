import { useState } from "react";
import { api } from "../api";
import type { Card, Month, Payment, Settings } from "../contract";
import { eur, monthName } from "../format";
import { Failure, Sheet, useLoad, type Ctx } from "../ui";
import { Row, type Opened } from "./payments";

/** The finish says what the card is: graphite for credit, white for a virtual one, steel for the rest. */
const finish = (c: Card) => (c.type === "credit" ? "graphite" : /virtual/i.test(c.name) ? "white" : "steel");
const KIND = { graphite: "Crédito", white: "Virtual", steel: "Débito" } as const;

export const MiniCard = ({ c }: { c: Card }) => <span className={"plastic " + finish(c)} aria-hidden="true">{c.last4}</span>;

const net = (of: Payment[]) => of.reduce((t, p) => t + (p.counts ? (p.kind === "refund" ? -1 : 1) * (p.mine_cents ?? p.eur_cents ?? 0) : 0), 0);
const many = (n: number) => (n === 0 ? "sin pagos" : n === 1 ? "un pago" : `${n} pagos`);

function Face({ c, of }: { c: Card; of: Payment[] }) {
  return (
    <>
      <span className="face-top"><b>{c.name}</b><b className="face-money">{eur(net(of))}</b></span>
      <span className="face-sub"><span><span className="sr">Acabada en </span><span aria-hidden="true">•• </span>{c.last4}</span><span><span className="sr">, </span>{many(of.filter(p => p.counts).length)}</span></span>
      <span className="face-foot" aria-hidden="true">
        <svg viewBox="0 0 44 34" focusable="false"><rect x="1.5" y="1.5" width="41" height="31" rx="7" /><path d="M1.5 12h13v10h-13M42.5 12h-13v10h13M14.5 12V1.5M29.5 12V1.5M14.5 22v10.5M29.5 22v10.5" /></svg>
        <span>{KIND[finish(c)]}</span>
      </span>
    </>
  );
}

/** The month by card, stacked as in a phone wallet: every strip shows its figure, a tap opens its payments. */
export function Cards({ ctx, m, setOpen }: { ctx: Ctx; m: Month; setOpen: (o: Opened) => void }) {
  const { data, error, reload } = useLoad(ctx, "settings", () => api<Settings>("GET", "/settings"));
  const [shown, setShown] = useState<string | null>(null);
  if (error) return <Failure text={error} retry={reload} />;
  if (!data?.cards.length) return null;
  const paid = (c: Card) => m.payments.filter(p => p.card_last4 === c.last4 && p.kind !== "settlement" && p.kind !== "transfer");
  const card = data.cards.find(c => c.last4 === shown);
  return (
    <section aria-labelledby="cards">
      <h2 id="cards">Tus tarjetas</h2>
      <ul className="purse">{data.cards.map(c => <li key={c.last4}><button className={"face " + finish(c)} onClick={() => setShown(c.last4)}><Face c={c} of={paid(c)} /></button></li>)}</ul>
      {card && <Sheet title={card.name} onClose={() => setShown(null)}>
        <div className={"face " + finish(card)}><Face c={card} of={paid(card)} /></div>
        {paid(card).length ? <ul className="rows">{paid(card).map(p => <Row key={p.id} p={p} date onOpen={p => { setShown(null); setOpen({ mode: "view", p }); }} />)}</ul>
          : <p className="meta">Nada pagado con ella en {monthName(m.month)}.</p>}
      </Sheet>}
    </section>
  );
}
