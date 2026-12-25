import type { Card, Month, Payment } from "../contract";
import { eur, monthName } from "../format";
import type { Slip } from "../frame";
import { Sheet } from "../layers";
import { Row, type Opened } from "./payments";

/** The finish says what the card is: graphite for credit, white for a virtual one, steel for the rest. */
const finish = (c: Card) => (c.type === "credit" ? "graphite" : /virtual/i.test(c.name) ? "white" : "steel");
const KIND = { graphite: "Crédito", white: "Virtual", steel: "Débito" } as const;

export const MiniCard = ({ c }: { c: Card }) => (
  <span className={"plastic " + finish(c)} aria-hidden="true">
    {c.last4}
  </span>
);

export const MiniCash = () => (
  <span className="plastic cash" aria-hidden="true">
    <svg viewBox="0 0 32 20" focusable="false">
      <rect x="1" y="1" width="30" height="18" rx="3" />
      <circle cx="16" cy="10" r="4" />
      <path d="M6 10h.01M26 10h.01" />
    </svg>
  </span>
);

/** What the card has paid. With a bill at the end of the month it adds up here, though not yet in the month. */
const adds = (p: Payment) => p.counts || (p.on_bill && !p.excluded && !p.issues.length);
const net = (of: Payment[]) =>
  of.reduce((t, p) => t + (adds(p) ? (p.kind === "refund" ? -1 : 1) * (p.own_cents ?? 0) : 0), 0);
const many = (n: number) => (n === 0 ? "sin pagos" : n === 1 ? "un pago" : `${n} pagos`);
const paid = (m: Month, c: Card) =>
  m.payments.filter(p => p.card_last4 === c.last4 && p.kind !== "settlement" && p.kind !== "transfer");

function Face({ c, of }: { c: Card; of: Payment[] }) {
  return (
    <>
      <span className="slip-top">
        <span>{c.name}</span>
        <span className="slip-money">{eur(net(of))}</span>
      </span>
      <span className="slip-sub">
        <span>
          <span className="sr">, acabada en </span>
          <span aria-hidden="true">•• </span>
          {c.last4}
        </span>
        <span>
          <span className="sr">, </span>
          {many(of.filter(adds).length)}
        </span>
      </span>
      <span className="slip-foot" aria-hidden="true">
        <svg viewBox="0 0 44 34" focusable="false">
          <rect x="1.5" y="1.5" width="41" height="31" rx="7" />
          <path d="M1.5 12h13v10h-13M42.5 12h-13v10h13M14.5 12V1.5M29.5 12V1.5M14.5 22v10.5M29.5 22v10.5" fill="none" />
        </svg>
        <span>{KIND[finish(c)]}</span>
      </span>
    </>
  );
}

/** One card in the wallet, with what the month has paid with it. */
export const cardSlip = (m: Month, c: Card, open: () => void): Slip => ({
  key: c.last4,
  look: finish(c),
  face: <Face c={c} of={paid(m, c)} />,
  open,
});

/** The card leaves the wallet and its payments come up under it. */
export function CardSheet({
  m,
  card,
  onClose,
  setOpen,
}: {
  m: Month;
  card: Card;
  onClose: () => void;
  setOpen: (o: Opened) => void;
}) {
  const of = paid(m, card);
  return (
    <Sheet
      title={card.name}
      lift
      tall
      card={
        <div className={"face slip-face " + finish(card)}>
          <Face c={card} of={of} />
        </div>
      }
      onClose={onClose}
    >
      {of.length ? (
        <ul className="rows">
          {of.map(p => (
            <Row key={p.id} p={p} date onOpen={p => setOpen({ mode: "view", p })} />
          ))}
        </ul>
      ) : (
        <p className="meta">Nada pagado con ella en {monthName(m.month)}.</p>
      )}
    </Sheet>
  );
}
