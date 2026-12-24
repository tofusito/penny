/* Round buttons to say which category a payment belongs to: the most used in sight, the rest one tap away. */
import { useState } from "react";
import { Art } from "../art";
import type { Category } from "../contract";
import { NAME } from "../format";

interface Props {
  /** Most used first. */
  order: Category[];
  usual?: Category;
  /** Set only while the card is asked too: then a choice stays marked. */
  pressed: (on: boolean) => { "aria-pressed"?: boolean };
  selected?: Category;
  shut: boolean;
  pick: (c: Category) => void;
}

const FIRST = 6;
export function Picker({ order, usual, pressed, selected, shut, pick }: Props) {
  const [all, setAll] = useState(false);
  // The one from last time or already chosen is never folded away.
  const front = order.filter((c, n) => n < FIRST || c === usual || c === selected);
  const rest = order.filter(c => !front.includes(c));
  const one = (c: Category) => (
    <button key={c} className={`coin c-${c}`} {...pressed(selected === c)} aria-disabled={shut} onClick={() => pick(c)}>
      <span className="coin-disc">
        <Art of={c} />
      </span>
      <span>
        {NAME[c]}
        {usual === c && <span className="usual">Última vez</span>}
      </span>
    </button>
  );
  return (
    <>
      <div className="coins" role="group" aria-label="Categorías más usadas">
        {front.map(one)}
      </div>
      {rest.length > 0 && (
        <button className="btn more" aria-expanded={all} onClick={() => setAll(!all)}>
          {all ? "Ver menos" : `Ver las otras ${rest.length}`}
        </button>
      )}
      {all && (
        <div className="coins small" role="group" aria-label="Las demás categorías">
          {rest.map(one)}
        </div>
      )}
    </>
  );
}
