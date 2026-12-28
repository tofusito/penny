/* The page every section shares: a bar, a wallet and the sheet that slides over it. */
import { useEffect, useLayoutEffect, useRef, useState, type CSSProperties, type ReactNode } from "react";
import { eur } from "./format";
import { calm, useRoomy, wide } from "./layers";
import { Amount, type Ctx } from "./ui";

const root = document.documentElement;
type Vars = CSSProperties & Record<`--${string}`, string | number>;

/** `left`: what the page is about, in the bar. `mini`: the wallet's figure, once the wallet is out of sight. `side`: what goes under the wallet when there is room; the views keep it in the sheet otherwise. */
export function Page({
  ctx,
  left,
  mini,
  hero,
  taller,
  side,
  full,
  name,
  children,
}: {
  ctx: Ctx;
  left: ReactNode;
  mini?: number | null;
  hero?: ReactNode;
  taller?: boolean;
  side?: ReactNode;
  /** The wallet's place takes the whole column: nothing goes under it. */
  full?: boolean;
  /** A class of its own, for a section that dresses the page differently. */
  name?: string;
  children: ReactNode;
}) {
  const board = useRef<HTMLDivElement>(null),
    zone = useRef<HTMLElement>(null),
    bar = useRef<HTMLDivElement>(null),
    solo = !hero,
    sided = useRoomy() && !solo && !full;
  useLayoutEffect(() => {
    if (solo) root.dataset.solo = "";
    else delete root.dataset.solo;
    if (sided) root.dataset.side = "";
    else delete root.dataset.side;
  }, [solo, sided]);
  useEffect(() => {
    const see = () => {
      const p = wide() ? 0 : Math.min(1, Math.max(0, scrollY / 300));
      // Only on what moves, so scrolling never restyles the whole page.
      for (const el of [zone.current, bar.current]) el?.style.setProperty("--p", p.toFixed(3));
      bar.current?.toggleAttribute("data-mini", p > 0.72);
    };
    see();
    addEventListener("scroll", see, { passive: true });
    addEventListener("resize", see);
    return () => {
      removeEventListener("scroll", see);
      removeEventListener("resize", see);
    };
  }, [solo]);
  // On a big screen the wallet follows the pointer a little, each layer at its own pace.
  useEffect(() => {
    const el = zone.current;
    if (!el || calm() || !matchMedia("(hover: hover) and (pointer: fine)").matches) return;
    let f = 0;
    const lean = (e: PointerEvent) => {
      if (!wide() || f) return;
      f = requestAnimationFrame(() => {
        f = 0;
        el.style.setProperty("--mx", (e.clientX / innerWidth - 0.5).toFixed(3));
        el.style.setProperty("--my", (e.clientY / innerHeight - 0.5).toFixed(3));
      });
    };
    // The wheel over the wallet moves the sheet: there is nothing else to scroll.
    const wheel = (e: WheelEvent) => {
      if (wide() && !e.ctrlKey) board.current?.scrollBy({ top: e.deltaY });
    };
    addEventListener("pointermove", lean, { passive: true });
    el.addEventListener("wheel", wheel, { passive: true });
    return () => {
      cancelAnimationFrame(f);
      removeEventListener("pointermove", lean);
      el.removeEventListener("wheel", wheel);
    };
  }, [solo]);
  return (
    <div className={"page" + (solo ? " solo" : sided ? " sided" : "") + (name ? " " + name : "")}>
      <div className="bar" ref={bar}>
        <div className="bar-left">
          {left}
          {mini != null && (
            <span className="mini" aria-hidden="true">
              {eur(mini)}
            </span>
          )}
        </div>
        <div className="corner">{ctx.corner}</div>
      </div>
      {hero && (
        <section ref={zone} className={"hero" + (taller ? " taller" : "")} aria-label="Resumen">
          {hero}
        </section>
      )}
      {sided && <div className={"side" + (taller ? " lower" : "")}>{side}</div>}
      <div className="board" ref={board}>
        {children}
      </div>
    </div>
  );
}

/** Something kept in the wallet. The first one is in front. */
export type Slip = {
  key: string;
  /** Paper or a card finish. */
  look: string;
  face: ReactNode;
  open?: () => void;
};

type WalletProps = {
  label: string;
  /** Null until it is known. */
  cents: number | null;
  sub?: ReactNode;
  /** What the account holds now, on a line of its own. */
  balance?: { label: string; cents: number } | null;
  personal?: { budget: string | null; income?: { label: string; open: () => void } };
  /** From 0 to 1, along the seam. Null: nothing is drawn. */
  progress?: number | null;
  over?: boolean;
  slips?: Slip[];
  /** What sticks out instead of slips, taller. */
  strips?: ReactNode;
  /** What is inside, for "Abrir la cartera". */
  inside?: string;
};
export function Wallet({
  label,
  cents,
  sub,
  balance,
  personal,
  progress = null,
  over,
  slips = [],
  strips,
  inside = "la cartera",
}: WalletProps) {
  const [open, setOpen] = useState(false),
    [fresh, setFresh] = useState(true);
  const n = slips.length,
    opens = slips.some(s => s.open),
    out = open && opens;
  const step = n > 1 ? Math.min(58, 324 / (n - 1)) : 58,
    tuck = n > 1 ? Math.min(11, 33 / (n - 1)) : 0;
  const down = out ? step * (n - 1) - 14 : 0;
  useEffect(() => {
    return () => root.classList.add("seen");
  }, []);
  // What it holds comes up from inside once, whenever it is known.
  const holds = strips ? cents !== null : n > 0;
  useEffect(() => {
    if (!holds) return;
    const t = setTimeout(() => setFresh(false), 1000);
    return () => clearTimeout(t);
  }, [holds]);
  useLayoutEffect(() => {
    root.style.setProperty("--down", `${down}px`);
    return () => {
      root.style.setProperty("--down", "0px");
    };
  }, [down]);
  useEffect(() => {
    if (!out) return;
    const see = () => {
      if (!wide() && scrollY > 24) setOpen(false);
    };
    const esc = (e: KeyboardEvent) => {
      if (e.key === "Escape" && !document.querySelector("dialog[open]")) setOpen(false);
    };
    // Once the page has gone back to the top.
    const t = setTimeout(() => addEventListener("scroll", see, { passive: true }), 450);
    addEventListener("keydown", esc);
    return () => {
      clearTimeout(t);
      removeEventListener("scroll", see);
      removeEventListener("keydown", esc);
    };
  }, [out]);
  const toggle = () => {
    if (!opens) return;
    if (!out && !wide() && scrollY > 0) scrollTo({ top: 0, behavior: calm() ? "auto" : "smooth" });
    setOpen(!out);
  };
  return (
    <div
      className={
        "wallet-box" +
        (out ? " out" : "") +
        (strips ? " with-strips" : "") +
        (over ? " over" : "") +
        (fresh ? " filling" : "")
      }
    >
      <div className="layer l0">
        <div className="wallet-back" />
      </div>
      {strips ? (
        <div className="layer l1 strips">{strips}</div>
      ) : (
        <ul className="layer l1 slips" inert={!out}>
          {slips.map((s, i) => {
            const style: Vars = {
              "--i": i,
              "--ty": `${out ? step * (n - 1 - i) - 72 : -36 - tuck * i}px`,
              "--peek": `${n > 1 ? Math.min(18, 56 / (n - 1) - tuck) : 0}px`,
              "--sc": out ? 1 - 0.015 * i : 1 - (n > 1 ? Math.min(0.037, 0.11 / (n - 1)) : 0) * i,
              zIndex: 9 - i,
            };
            return (
              <li key={s.key} className={"slip " + s.look} style={style}>
                {s.open ? (
                  <button data-strip={step} onClick={s.open}>
                    {s.face}
                  </button>
                ) : (
                  <div className="slip-face">{s.face}</div>
                )}
              </li>
            );
          })}
        </ul>
      )}
      <div className="layer l2">
        {opens && !out && <button className="mouth" tabIndex={-1} aria-hidden="true" onClick={toggle} />}
        <div className={personal ? "front front-personal" : "front"}>
          <p className="front-label">{label}</p>
          {cents === null ? <span className="amount" /> : <Amount cents={cents} />}
          <span className="seam" aria-hidden="true">
            {progress !== null && (
              <span style={{ clipPath: `inset(0 ${100 - Math.max(0, Math.min(1, progress)) * 100}% 0 0 round 2px)` }} />
            )}
          </span>
          {sub && <p className="front-sub">{sub}</p>}
          {personal?.budget && <p className="front-budget">{personal.budget}</p>}
          {balance && (
            <p className="front-balance">
              <span>{balance.label}</span> <b>{eur(balance.cents)}</b>
            </p>
          )}
          {personal?.income && (
            <button type="button" className="front-income" aria-haspopup="dialog" onClick={personal.income.open}>
              <span>Ingresos extra</span>
              <b>{personal.income.label}</b>
              <span aria-hidden="true">›</span>
            </button>
          )}
          {opens && (
            <button
              className="front-btn"
              aria-expanded={out}
              aria-label={`${out ? "Cerrar" : "Abrir"} ${inside}`}
              onClick={toggle}
            />
          )}
        </div>
      </div>
    </div>
  );
}
