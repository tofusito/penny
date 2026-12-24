/* From one section to another: the wallet stays where it is and changes what it holds, and the sheet comes from the side you are going to. */
import { cage, calm, copyOf, DRAWER, INOUT, px, wide } from "./layers";

const root = document.documentElement,
  D = 440,
  SHADE = 0.18;
const one = <T extends HTMLElement>(q: string, from: ParentNode = document) => from.querySelector<T>(q);
const by = (x: number, y: number) => ({ translate: `${px(x)} ${px(y)}` });
/** The measures of the page, which change as soon as the next section takes over. */
const FIXED = ["--down", "--hw", "--gap", "--sw", "--x0", "--sx", "--sh2", "--st", "--pad", "--hero"];

/** What the last section looked like, taken before React replaces it. */
export type Left = {
  page: HTMLElement;
  vars: [string, string][];
  scroll: number;
  inner: number;
  p: number;
  solo: boolean;
  board: DOMRect;
  side?: DOMRect;
  front?: DOMRect;
  box?: DOMRect;
  /** How far each thing in the wallet still was from its place. */
  rising: string[];
};
export function depart(): Left | null {
  const page = one(".world>.page"),
    board = page && one(".board", page);
  if (!page || !board) return null;
  const now = getComputedStyle(root),
    zone = one(".hero", page),
    copy = copyOf(page);
  copy.querySelectorAll(".wake").forEach(x => x.remove());
  return {
    page: copy,
    vars: FIXED.map(v => [v, now.getPropertyValue(v)]),
    scroll: scrollY,
    inner: board.scrollTop,
    p: +(zone?.style.getPropertyValue("--p") || 0),
    solo: !zone,
    board: board.getBoundingClientRect(),
    side: one(".side", page)?.getBoundingClientRect(),
    front: one(".front", page)?.getBoundingClientRect(),
    box: one(".wallet-box", page)?.getBoundingClientRect(),
    rising: [...page.querySelectorAll(".l1>*")].map(x => getComputedStyle(x).translate),
  };
}

let stop = () => {};
/** `way`: 1 towards the end of the menu, -1 back. Runs before the new section is painted; a new trip ends the one before. */
export function arrive(left: Left | null, way: 1 | -1) {
  stop();
  scrollTo(0, 0);
  const page = one(".world>.page"),
    board = page && one(".board", page),
    wake = one(".world>.wakes");
  if (!left || !page || !board || !wake) return;
  if (calm()) {
    board.animate([{ opacity: 0 }, { opacity: 1 }], { duration: 150 });
    return;
  }

  const runs: Animation[] = [],
    hosts: HTMLElement[] = [];
  const play = (el: Element | null | undefined, frames: Keyframe[], o: KeyframeAnimationOptions = {}) => {
    if (el) runs.push(el.animate(frames, { duration: D, easing: DRAWER, fill: "both", ...o }));
  };
  const cast = (parent: HTMLElement, z: number) => {
    const { host, inside } = cage(parent);
    host.className = "wake";
    host.style.zIndex = String(z);
    hosts.push(host);
    return { host, inside };
  };
  stop = () => {
    stop = () => {};
    runs.forEach(a => a.cancel());
    hosts.forEach(h => h.remove());
    root.classList.remove("travelling");
  };
  // From here on, what comes in belongs to a trip and not to the opening.
  root.classList.add("travelling", "seen");

  const big = wide(),
    solo = !one(".hero", page),
    rises = solo !== left.solo,
    now = board.getBoundingClientRect();
  // Between a wallet and a page without one, the one without comes and goes from below.
  const forward = rises ? solo : way > 0;

  // The old sheet, under the new one when going forward and over it when coming back.
  const { host, inside } = cast(wake, forward ? 1 : 2);
  left.vars.forEach(([k, v]) => host.style.setProperty(k, v));
  const stage = document.createElement("div"),
    shade = document.createElement("div");
  stage.className = "wake-stage";
  shade.className = "wake-shade";
  if (big) shade.style.borderRadius = "28px";
  stage.append(left.page);
  inside.append(stage);
  if (forward) inside.append(shade);
  else inside.prepend(shade);
  stage.scrollTop = left.scroll;
  const old = one(".board", left.page)!,
    oldBar = one(".bar", left.page),
    oldHero = one(".hero", left.page),
    side = one(".side", page),
    oldSide = one(".side", left.page);
  old.scrollTop = left.inner;
  const at = old.getBoundingClientRect(),
    dx = left.board.left - at.left,
    dy = left.board.top - at.top;
  // Scrolled far down, only the part in sight goes: a sheet with its corners where the screen starts.
  const top = big ? left.board.top : Math.max(0, left.board.top);
  if (top > left.board.top) old.style.clipPath = `inset(${px(top - left.board.top)} 0 0 round 28px 28px 0 0)`;
  const over = (r: { left: number; top: number; width: number }, h: number) =>
    Object.assign(shade.style, { left: px(r.left), top: px(r.top), width: px(r.width), height: px(h) });
  const dim = (frames: [Keyframe, Keyframe]) =>
    play(shade, [
      { ...frames[0], opacity: forward ? 0 : SHADE },
      { ...frames[1], opacity: forward ? SHADE : 0 },
    ]);

  if (big || rises) {
    const away = innerHeight - (forward ? now.top : top) + 20,
      back = { scale: ".95" },
      here = { scale: "1" };
    if (forward) {
      play(board, [by(0, away), by(0, 0)]);
      if (big) {
        over(left.board, left.board.height);
        play(old, [here, back]);
        if (!rises) dim([here, back]);
      } else {
        over({ left: 0, top: now.top, width: innerWidth }, innerHeight);
        dim([{}, {}]);
      }
    } else {
      play(old, [by(dx, dy), by(dx, dy + away)]);
      if (big) {
        over(now, now.height);
        play(board, [back, here]);
        if (!rises) dim([back, here]);
      } else {
        over({ left: 0, top, width: innerWidth }, innerHeight);
        dim([{}, {}]);
      }
    }
    if (big && rises)
      (forward ? [old, oldHero, oldSide] : [board, one(".hero", page), side]).forEach(el =>
        play(el, forward ? [{ opacity: 1 }, { opacity: 0 }] : [{ opacity: 0 }, { opacity: 1 }], {
          duration: 240,
          easing: "ease-out",
        }),
      );
  } else {
    const w = innerWidth,
      near = w * 0.26,
      lift = now.top - top;
    if (forward) {
      over({ left: left.board.left, top, width: w }, innerHeight * 1.5);
      const go = [by(0, 0), by(-near, lift)] as const;
      play(old, [by(dx, dy), by(dx - near, dy + lift)]);
      dim([go[0], go[1]]);
      play(board, [by(w, -lift), by(0, 0)]);
    } else {
      over({ left: 0, top: now.top, width: w }, innerHeight * 1.5);
      play(old, [by(dx, dy), by(dx + w, dy + lift)]);
      play(board, [by(-near, -lift), by(0, 0)]);
      dim([by(-near, -lift), by(0, 0)]);
    }
  }

  // The block under the wallet stays, at its new height, and only changes what it says.
  if (side && oldSide && left.side && !rises) {
    const lag = left.side.top - side.getBoundingClientRect().top,
      was = left.side.top - oldSide.getBoundingClientRect().top;
    play(side, [by(0, lag), by(0, 0)]);
    play(oldSide, [by(0, was), by(0, was - lag)]);
    play(oldSide, [{ opacity: 1 }, { opacity: 0 }], { duration: 130, easing: "ease-out" });
    play(
      side.firstElementChild,
      [
        { opacity: 0, ...by(0, 10 * way) },
        { opacity: 1, ...by(0, 0) },
      ],
      { duration: 280, delay: 40 },
    );
  }

  // The title: the old one goes at once, the new one comes from the same side as the sheet.
  play(oldBar, [{ opacity: 1 }, { opacity: 0 }], { duration: 120, easing: "ease-out" });
  play(
    one(".bar-left", page),
    [
      { opacity: 0, ...(big || rises ? by(0, 10 * way) : by(18 * way, 0)) },
      { opacity: 1, ...by(0, 0) },
    ],
    { duration: 280, delay: 40 },
  );

  // The wallet: same place, other things inside.
  if (oldHero && !rises) oldHero.style.visibility = "hidden";
  const box = one(".wallet-box", page),
    front = box && one(".front", box);
  if (box && front && oldHero && left.front && left.box && left.p < 0.3) {
    const f = front.getBoundingClientRect(),
      b = box.getBoundingClientRect(),
      ax = left.front.left - f.left,
      ay = left.front.top - f.top;
    play(front, [by(ax, ay), by(0, 0)]);
    play(front, [by(0, 0), { ...by(0, 6), offset: 0.3 }, by(0, 0)], { composite: "add", easing: "ease-out" });
    play(one(".l0", box), [by(0, left.box.top - b.top), by(0, 0)]);
    /** One layer of the old wallet, moving along with the front. */
    const keep = (layer: string, z: number) => {
      const from = one(".wallet-box", left.page)!,
        shell = from.cloneNode(false) as HTMLElement,
        part = one(layer, from)!.cloneNode(true) as HTMLElement,
        c = cast(box, z);
      c.host.style.setProperty("--p", String(left.p));
      c.host.style.setProperty("--down", left.vars[0][1]);
      shell.classList.toggle("filling", layer === ".l1");
      shell.append(part);
      c.inside.append(shell);
      const x = left.box!.left - b.left,
        y = left.box!.top - b.top;
      play(shell, [by(x, y), by(x - ax, y - ay)]);
      return part;
    };
    [...keep(".l1", 1).children].forEach((x, i) => {
      const sunk = left.front!.top + 44 - x.getBoundingClientRect().top;
      play(x, [{ translate: left.rising[i] ?? "none" }, by(0, Math.max(0, sunk))], { duration: 220, easing: INOUT });
    });
    const face = keep(".l2", 11);
    face.style.filter = "none";
    play(face, [{ opacity: 1 }, { opacity: 0 }], { duration: 130, easing: "ease-out" });
    play(one(".front-label", front), [{ opacity: 0 }, { opacity: 1 }], {
      duration: 200,
      delay: 90,
      easing: "ease-out",
    });
  }

  const mine = stop;
  Promise.all(runs.map(a => a.finished)).then(
    () => {
      if (stop === mine) mine();
    },
    () => {},
  );
}
