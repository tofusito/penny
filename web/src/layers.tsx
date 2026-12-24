/* What opens on top of what: the page steps back while a layer is up, and every layer returns to where it came from. */
import { useId, useLayoutEffect, useRef, useSyncExternalStore, type PointerEvent, type ReactNode } from "react";
import { createPortal, flushSync } from "react-dom";
import { Icon } from "./art";

const root = document.documentElement;
export const calm = () => matchMedia("(prefers-reduced-motion: reduce)").matches;
/** Two columns: the wallet on the left and everything else opening on the right. */
export const wide = () => matchMedia("(min-width: 900px)").matches;
/** Room for a block of its own under the wallet. Same measures as `data-side` in the styles. */
const ROOMY = matchMedia("(min-width: 900px) and (min-height: 700px)");
const onRoomy = (f: () => void) => { ROOMY.addEventListener("change", f); return () => ROOMY.removeEventListener("change", f); };
export const useRoomy = () => useSyncExternalStore(onRoomy, () => ROOMY.matches);
export const DRAWER = "cubic-bezier(.32,.72,0,1)", INOUT = "cubic-bezier(.77,0,.175,1)";

// Safari does not focus a tapped button, so what opened a layer is remembered here.
let touched: { el: HTMLElement; at: number } | null = null;
addEventListener("click", e => {
  const el = e.target instanceof Element ? e.target.closest<HTMLElement>("button,a") : null;
  if (el) touched = { el, at: performance.now() };
}, true);
const opener = () => (touched && performance.now() - touched.at < 1500 ? touched.el : document.activeElement instanceof HTMLElement ? document.activeElement : null);

const open: HTMLDialogElement[] = [];
/** What the layer that has just gone came from: "Editar" replaces one layer with another. */
let handed: HTMLElement | null = null;
let settle = 0;
const flat = () => { clearTimeout(settle); root.classList.remove("layered"); };
/** 0: the page is in front. 1: it has stepped back. */
function depth(v: number) {
  clearTimeout(settle);
  if (v && !(+root.style.getPropertyValue("--v") > 0)) { root.style.setProperty("--y", `${scrollY}px`); root.classList.add("layered"); void root.offsetWidth; }
  root.style.setProperty("--v", String(v));
  if (!v) { settle = window.setTimeout(flat, 520); addEventListener("scroll", () => { if (!open.length) flat(); }, { once: true }); }
}
const arrange = () => { open.forEach((d, i) => d.classList.toggle("under", i < open.length - 1)); depth(open.length ? 1 : 0); };

let rules: CSSStyleSheet | null = null;
/** A place for copies that only pass by: outside the page for keyboard, readers and clicks. */
export function cage(parent: HTMLElement) {
  if (!rules) {
    rules = new CSSStyleSheet();
    rules.replaceSync([...document.styleSheets].flatMap(s => [...s.cssRules].map(r => r.cssText)).join("") + "*{animation:none!important;transition:none!important}");
  }
  const host = document.createElement("div");
  host.setAttribute("aria-hidden", "true"); host.inert = true;
  const inside = host.attachShadow({ mode: "closed" });
  inside.adoptedStyleSheets = [rules];
  parent.append(host);
  return { host, inside };
}
function overlay() {
  const { host, inside } = cage(document.body);
  host.className = "overlay";
  // Above any open dialog where the browser can.
  if ("showPopover" in host) { host.popover = "manual"; host.showPopover(); }
  return { host, inside };
}
export function copyOf(d: HTMLElement) {
  const copy = d.cloneNode(true) as HTMLElement;
  const from = d.querySelectorAll<HTMLInputElement>("input,select,textarea");
  copy.querySelectorAll<HTMLInputElement>("input,select,textarea").forEach((x, i) => { x.value = from[i].value; });
  return copy;
}

export const px = (n: number) => `${Math.round(n * 10) / 10}px`;
/** The layer as if it were still the row it came from. */
function folded(d: DOMRect, r: DOMRect, round: string) {
  return { transform: `translateY(${px(r.top - d.top)})`, clipPath: `inset(0 ${px(Math.max(0, d.right - r.right))} ${px(Math.max(0, d.height - r.height))} ${px(Math.max(0, r.left - d.left))} round ${round})` };
}
/** The card as it shows in the wallet, while its sheet is still `drop` below. */
function tucked(card: DOMRect, r: DOMRect, drop: number, strip: number) {
  const z = r.width / card.width;
  return { transform: `translate(${px(r.left - card.left)},${px(r.top - card.top - drop)}) scale(${z})`, clipPath: `inset(0 0 ${px(Math.max(0, card.height - strip / z))} 0 round 16px 16px 0 0)` };
}
const RISEN = { transform: "translateY(40px)", opacity: 0 };
const FLAT = { transform: "none", clipPath: "inset(0 0 0 0 round 16px)" };
const stripOf = (el: HTMLElement) => +(el.dataset.strip ?? 0) || el.offsetHeight;
const inSight = (r: DOMRect) => r.width > 0 && r.bottom > 0 && r.top < innerHeight;

function enter(d: HTMLDialogElement, from: HTMLElement | null, lift: boolean) {
  if (calm()) return;
  const box = d.getBoundingClientRect(), o = { duration: 460, easing: DRAWER };
  const r = lift && from ? from.getBoundingClientRect() : null, card = d.querySelector<HTMLElement>(".sheet-card"), face = d.querySelector<HTMLElement>(".sheet-face")!;
  if (r && inSight(r) && !card) {
    if (from!.dataset.strip) r.height = stripOf(from!);
    d.animate([folded(box, r, getComputedStyle(from!).borderRadius), { transform: "none", clipPath: `inset(0 round ${getComputedStyle(d).borderRadius})` }], o);
    d.querySelector(".sheet")?.animate([{ opacity: 0 }, { opacity: 1 }], { duration: 250, easing: "ease-out" });
  } else if (wide()) {
    // Beside the wallet there is no edge to come from: it settles in its place.
    if (r && card) card.animate([tucked(card.getBoundingClientRect(), r, 0, stripOf(from!)), FLAT], o);
    (card ? face : d).animate([RISEN, { transform: "none", opacity: 1 }], { ...o, duration: 320 });
  } else {
    const drop = innerHeight - box.top + 60;
    if (r && card) card.animate([tucked(card.getBoundingClientRect(), r, drop, stripOf(from!)), FLAT], o);
    d.animate([{ transform: `translateY(${px(drop)})` }, { transform: "none" }], o);
  }
  if (r) from!.dataset.lifted = "";
}

/** Plays the way back on a copy, so the page answers at once. */
function leave(d: HTMLDialogElement, from: HTMLElement | null, lift: boolean) {
  const back = () => { if (from && !open.some(x => x.dataset.from === from.dataset.liftedBy)) { delete from.dataset.lifted; delete from.dataset.liftedBy; } };
  if (calm()) return back;
  const box = d.getBoundingClientRect(), top = d.querySelector(".sheet")?.scrollTop ?? 0, copy = copyOf(d);
  return (replaced: boolean) => {
    const { host, inside } = overlay();
    inside.append(copy);
    const body = copy.querySelector(".sheet"); if (body) body.scrollTop = top;
    const o = { duration: replaced ? 160 : 360, easing: DRAWER, fill: "forwards" as const }, now = getComputedStyle(copy).transform;
    const start = { transform: now === "none" ? "translateY(0px)" : now };
    const r = lift && from?.isConnected && !replaced ? from.getBoundingClientRect() : null, card = copy.querySelector<HTMLElement>(".sheet-card");
    let run: Animation;
    if (replaced) run = copy.animate([{ opacity: 1 }, { opacity: 0 }], o);
    else if (r && inSight(r) && !card) {
      if (from!.dataset.strip) r.height = stripOf(from!);
      const rest = new DOMRect(box.x, copy.getBoundingClientRect().y - (now === "none" ? 0 : new DOMMatrix(now).f), box.width, box.height);
      body?.animate([{ opacity: 1 }, { opacity: 0 }], { ...o, duration: 220 });
      run = copy.animate([{ ...start, clipPath: `inset(0 0 0 0 round ${getComputedStyle(copy).borderRadius})` }, folded(rest, r, getComputedStyle(from!).borderRadius)], o);
    } else if (wide()) {
      if (r && card) card.animate([FLAT, tucked(card.getBoundingClientRect(), r, 0, stripOf(from!))], o);
      const face = copy.querySelector<HTMLElement>(".sheet-face")!;
      if (card) copy.querySelector(".shut")?.remove();
      const out = (r && card ? face : copy).animate([{ transform: "none", opacity: 1 }, RISEN], { ...o, duration: 240 });
      run = r && card ? card.getAnimations()[0] : out;
    } else {
      const drop = innerHeight - box.top + 60;
      if (r && card) card.animate([FLAT, tucked(card.getBoundingClientRect(), r, drop, stripOf(from!))], o);
      run = copy.animate([start, { transform: `translateY(${px(drop)})` }], o);
    }
    const end = () => { host.remove(); back(); };
    run.finished.then(end, end);
  };
}

type SheetProps = {
  title: string;
  /** Drawn instead of the title, with the same words in it. */
  head?: ReactNode;
  /** A card that leaves the wallet and stays on top of its sheet. */
  card?: ReactNode;
  /** Paper that shows behind the top edge. */
  above?: ReactNode;
  /** Grows from what was tapped instead of coming from below. */
  lift?: boolean;
  /** As tall as it can be, for lists. */
  tall?: boolean;
  onClose: () => void;
  children: ReactNode;
};
let count = 0;
/** One layer: a native modal dialog that can also be dragged down to close. Focus returns on close. */
export function Sheet({ title, head, card, above, lift = false, tall = false, onClose, children }: SheetProps) {
  const ref = useRef<HTMLDialogElement>(null), id = useId();
  const down = useRef(false), pull = useRef<{ y: number; at: number; d: number } | null>(null);
  useLayoutEffect(() => {
    const d = ref.current!;
    let from = opener();
    if (!from?.isConnected || from === document.body) from = handed;
    if (!d.open) d.showModal();
    open.push(d);
    const mine = String(++count); d.dataset.from = mine;
    if (lift && from) from.dataset.liftedBy = mine;
    enter(d, from, lift);
    arrange();
    d.querySelector<HTMLElement>("h2")?.focus();
    return () => {
      const out = leave(d, from, lift);
      d.close(); open.splice(open.indexOf(d), 1);
      const before = open.length; handed = from;
      queueMicrotask(() => {
        handed = null;
        out(open.length > before);
        arrange();
        // If what opened it is gone (deleted row), land on the page title.
        if (open.length > before) return;
        const under = open.at(-1);
        (d.dataset.return !== "title" && from?.isConnected && from !== document.body ? from : under?.querySelector<HTMLElement>("h2") ?? document.querySelector<HTMLElement>("main h1"))?.focus({ preventScroll: true });
      });
    };
  }, []);
  // Browsers may force-close after repeated Escape presses: keep React in step.
  const forced = () => { if (ref.current && !ref.current.open) flushSync(onClose); };
  const only = () => open.length === 1;
  const grab = (e: PointerEvent<HTMLElement>) => {
    if (e.button !== 0 || (e.target as Element).closest("button,a,input,select")) return;
    e.currentTarget.setPointerCapture(e.pointerId);
    pull.current = { y: e.clientY, at: e.timeStamp, d: 0 }; root.classList.add("pulling");
  };
  const move = (e: PointerEvent<HTMLElement>) => {
    const g = pull.current; if (!g) return;
    const by = e.clientY - g.y; g.d = by > 0 ? by : by * .15;
    ref.current!.style.transform = `translateY(${g.d}px)`;
    if (only()) depth(Math.max(.01, 1 - Math.max(0, g.d) / 520));
  };
  const drop = (e: PointerEvent<HTMLElement>) => {
    const g = pull.current; if (!g) return;
    pull.current = null; root.classList.remove("pulling");
    // Far enough, or a quick flick.
    if (e.type === "pointerup" && (g.d > 110 || (g.d > 16 && g.d / Math.max(1, e.timeStamp - g.at) > .5))) return onClose();
    ref.current!.style.transform = ""; arrange();
  };
  const hold = { onPointerDown: grab, onPointerMove: move, onPointerUp: drop, onPointerCancel: drop };
  return createPortal(
    <dialog ref={ref} className={(tall ? "tall" : "") + (card ? " with-card" : "")} aria-labelledby={id} onCancel={e => { e.preventDefault(); onClose(); }} onClose={forced}
      onPointerDown={e => { down.current = e.target === ref.current; }} onClick={e => { if (e.target === ref.current && down.current) onClose(); }}>
      {above}
      {card && <div className="sheet-card" {...hold}>{card}</div>}
      <div className="sheet-face">
        <header {...hold}><h2 id={id} tabIndex={-1} aria-label={head ? title : undefined} className={card ? "sr" : head ? "sheet-head" : ""}>{head ?? title}</h2></header>
        <div className="sheet">{children}</div>
      </div>
      <button type="button" className="icon-btn shut" aria-label="Cerrar" onClick={onClose}><Icon of="close" /></button>
    </dialog>, document.body);
}

/** The slip just written flies into the wallet. It asks for nothing: without a wallet in sight it simply is not played. */
export async function fly(slip: HTMLElement) {
  if (calm() || !document.querySelector(".slips")) return;
  const from = slip.getBoundingClientRect(), { host, inside } = overlay(), copy = copyOf(slip);
  slip.style.visibility = "hidden";
  Object.assign(copy.style, { position: "fixed", inset: "auto", left: "0", top: "0", width: px(from.width), margin: "0" });
  inside.append(copy);
  if (!wide()) scrollTo({ top: 0, behavior: "smooth" });
  const zone = document.querySelector<HTMLElement>(".hero")!, hero = zone.getBoundingClientRect();
  const x = wide() ? hero.left + 44 : from.left, y = (wide() ? hero.top : 0) + 22;
  const flight = copy.animate([{ transform: `translate(${px(from.left)},${px(from.top)})` }, { transform: `translate(${px(x)},${px(y)})` }], { duration: 520, easing: INOUT, fill: "forwards" });
  try { await flight.finished; } finally {
    flight.cancel(); host.remove();
    const slips = document.querySelector<HTMLElement>(".slips");
    if (slips) {
      // It drops in front of the cards and stays out of sight behind the wallet, also when that one is open.
      const paper = document.createElement("li"), end = () => paper.remove(), down = parseFloat(root.style.getPropertyValue("--down")) || 0;
      paper.className = "slip"; paper.style.zIndex = "10"; paper.setAttribute("aria-hidden", "true");
      copy.style.cssText = "width:100%;margin:0"; paper.append(copy); slips.append(paper);
      paper.animate([{ transform: "translateY(-118px)", easing: "cubic-bezier(.45,0,.7,.6)" }, { transform: `translateY(${px(down + 30)})` }], { duration: 300, fill: "forwards" }).finished.then(end, end);
      document.querySelector(".front")?.animate([{ translate: "0 0" }, { translate: "0 7px", offset: .3 }, { translate: "0 0" }], { duration: 380, delay: 220, easing: "cubic-bezier(.23,1,.32,1)" });
    }
  }
}

/** What has just been answered leaves the deck. */
export function toss(el: HTMLElement | null) {
  if (calm() || !el) return;
  const r = el.getBoundingClientRect(), { host, inside } = overlay(), copy = copyOf(el);
  Object.assign(copy.style, { position: "fixed", left: px(r.left), top: px(r.top), width: px(r.width), height: px(r.height), margin: "0" });
  inside.append(copy);
  const end = () => host.remove();
  copy.animate([{ transform: "none", opacity: 1 }, { transform: "translate(60%,-24px) rotate(7deg)", opacity: 0 }], { duration: 340, easing: "cubic-bezier(.4,0,.6,1)", fill: "forwards" }).finished.then(end, end);
}
