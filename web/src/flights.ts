/* Things that fly by on their own, without a layer: a new slip and an answered card. */
import { cage, calm, copyOf, INOUT, overlay, px, wide } from "./layers";

const root = document.documentElement;

/** The slip just written flies into the wallet. It asks for nothing: without a wallet in sight it simply is not played. */
export async function fly(slip: HTMLElement) {
  if (calm() || !document.querySelector(".slips")) return;
  const from = slip.getBoundingClientRect(),
    { host, inside } = overlay(),
    copy = copyOf(slip);
  slip.style.visibility = "hidden";
  Object.assign(copy.style, {
    position: "fixed",
    inset: "auto",
    left: "0",
    top: "0",
    width: px(from.width),
    margin: "0",
  });
  inside.append(copy);
  if (!wide()) scrollTo({ top: 0, behavior: "smooth" });
  const zone = document.querySelector<HTMLElement>(".hero")!,
    hero = zone.getBoundingClientRect();
  const x = wide() ? hero.left + 44 : from.left,
    y = (wide() ? hero.top : 0) + 22;
  const flight = copy.animate(
    [{ transform: `translate(${px(from.left)},${px(from.top)})` }, { transform: `translate(${px(x)},${px(y)})` }],
    { duration: 520, easing: INOUT, fill: "forwards" },
  );
  try {
    await flight.finished;
  } finally {
    flight.cancel();
    host.remove();
    tuckIn(copy);
  }
}

/** A paper drops in front of the cards and stays out of sight behind the wallet, also when that one is open. */
function tuckIn(copy: HTMLElement) {
  const slips = document.querySelector<HTMLElement>(".slips");
  if (!slips) return () => {};
  const paper = document.createElement("li"),
    end = () => paper.remove(),
    down = parseFloat(root.style.getPropertyValue("--down")) || 0;
  paper.className = "slip";
  paper.style.zIndex = "10";
  paper.setAttribute("aria-hidden", "true");
  copy.style.cssText = "width:100%;margin:0";
  paper.append(copy);
  slips.append(paper);
  paper
    .animate(
      [
        { transform: "translateY(-118px)", easing: "cubic-bezier(.45,0,.7,.6)" },
        { transform: `translateY(${px(down + 30)})` },
      ],
      { duration: 300, fill: "forwards" },
    )
    .finished.then(end, end);
  document
    .querySelector(".front")
    ?.animate([{ translate: "0 0" }, { translate: "0 7px", offset: 0.3 }, { translate: "0 0" }], {
      duration: 380,
      delay: 220,
      easing: "cubic-bezier(.23,1,.32,1)",
    });
  return end;
}

let halt = () => {};
/** The pay, dealt out: what is left goes into the wallet and every part to its row. `land` runs once, when the wallet has it or as soon as anything cuts it short. */
export function deal(strip: HTMLElement, rest: HTMLElement | null, land: () => void) {
  halt();
  const zone = document.querySelector<HTMLElement>(".hero"),
    front = document.querySelector<HTMLElement>(".front");
  if (calm() || !zone || !front || (!wide() && scrollY > 8)) return land();
  // Under the menu, over the page.
  const { host, inside } = cage(document.body),
    runs: Animation[] = [],
    from = scrollY;
  host.className = "dealing";
  let live = true,
    landed = false,
    drop = () => {},
    timer = 0;
  // Its paper in the wallet is the one on its way.
  if (rest) root.classList.add("paying");
  const arrived = () => {
    root.classList.remove("paying");
    if (!landed) land();
    landed = true;
  };
  const stop = () => {
    if (!live) return;
    live = false;
    clearTimeout(timer);
    removeEventListener("scroll", moved);
    removeEventListener("resize", stop);
    runs.forEach(a => a.cancel());
    host.remove();
    drop();
    arrived();
  };
  const moved = () => {
    if (Math.abs(scrollY - from) > 4) stop();
  };
  halt = stop;
  addEventListener("scroll", moved, { passive: true });
  addEventListener("resize", stop);
  const run = (el: Element, frames: Keyframe[], o: KeyframeAnimationOptions) => {
    const a = el.animate(frames, { duration: 460, fill: "both", ...o });
    runs.push(a);
    return a.finished.catch(() => {});
  };
  const board = document.querySelector(".board")!.getBoundingClientRect(),
    all: Promise<unknown>[] = [];

  // Each part curves to its row: across at once, down a moment later.
  let wait = 40,
    gap = 60;
  for (const seg of strip.querySelectorAll<HTMLElement>("[data-part]")) {
    const chip = document.querySelector<HTMLElement>(`.part-chip[data-part="${seg.dataset.part}"]`),
      a = seg.getBoundingClientRect(),
      b = chip?.getBoundingClientRect();
    if (!chip || !b || b.top > Math.min(innerHeight, board.bottom)) continue;
    const across = document.createElement("div"),
      ticket = document.createElement("div");
    across.className = "ticket-way";
    ticket.className = `ticket-piece ${seg.className}`;
    across.append(ticket);
    inside.append(across);
    const x = a.left + a.width / 2 - b.width / 2,
      y = a.top + a.height / 2 - b.height / 2,
      o = { delay: wait };
    run(across, [{ transform: `translateX(${px(x)})` }, { transform: `translateX(${px(b.left)})` }], {
      ...o,
      easing: "cubic-bezier(.23,1,.32,1)",
    });
    all.push(
      run(
        ticket,
        [
          { transform: `translateY(${px(y)}) scale(.6)`, opacity: 0 },
          { opacity: 1, offset: 0.12 },
          { transform: `translateY(${px(b.top)}) scale(1)`, opacity: 1 },
        ],
        { ...o, easing: INOUT },
      ),
    );
    // The row's own mark shows when its part gets there.
    run(chip, [{ opacity: 0 }, { opacity: 0 }], { duration: wait + 460, fill: "none" });
    wait += gap;
    gap = Math.max(20, gap - 10);
  }

  const seg = strip.querySelector(".seg-rest"),
    f = front.getBoundingClientRect(),
    w = f.width - 40;
  if (rest && seg) {
    const a = seg.getBoundingClientRect(),
      s = Math.min(1, Math.max(0.3, a.width / w)),
      top = (wide() ? zone.getBoundingClientRect().top : 0) + 22;
    Object.assign(rest.style, { width: px(w), transformOrigin: "0 0" });
    const way = document.createElement("div");
    way.className = "ticket-way";
    way.append(rest);
    inside.append(way);
    all.push(
      run(
        way,
        [
          { transform: `translate(${px(a.left + a.width / 2 - (w * s) / 2)},${px(a.top)}) scale(${s})`, opacity: 0 },
          { opacity: 1, offset: 0.12 },
          { transform: `translate(${px(f.left + 20)},${px(top)}) scale(1)`, opacity: 1 },
        ],
        { duration: 500, easing: INOUT },
      ).then(() => {
        if (!live) return;
        way.remove();
        drop = tuckIn(rest);
        return new Promise<void>(done => {
          timer = window.setTimeout(() => {
            arrived();
            done();
          }, 200);
        });
      }),
    );
  } else arrived();
  Promise.all(all).then(() => {
    if (!live) return;
    drop = () => {};
    stop();
  });
}

/** What has just been answered leaves the deck. */
export function toss(el: HTMLElement | null) {
  if (calm() || !el) return;
  const r = el.getBoundingClientRect(),
    { host, inside } = overlay(),
    copy = copyOf(el);
  Object.assign(copy.style, {
    position: "fixed",
    left: px(r.left),
    top: px(r.top),
    width: px(r.width),
    height: px(r.height),
    margin: "0",
  });
  inside.append(copy);
  const end = () => host.remove();
  copy
    .animate(
      [
        { transform: "none", opacity: 1 },
        { transform: "translate(60%,-24px) rotate(7deg)", opacity: 0 },
      ],
      { duration: 340, easing: "cubic-bezier(.4,0,.6,1)", fill: "forwards" },
    )
    .finished.then(end, end);
}
