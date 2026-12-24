/* Things that fly by on their own, without a layer: a new slip and an answered card. */
import { calm, copyOf, INOUT, overlay, px, wide } from "./layers";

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
    const slips = document.querySelector<HTMLElement>(".slips");
    if (slips) {
      // It drops in front of the cards and stays out of sight behind the wallet, also when that one is open.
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
    }
  }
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
