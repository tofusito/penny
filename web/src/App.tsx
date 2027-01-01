import { useCallback, useEffect, useLayoutEffect, useMemo, useRef, useState } from "react";
import { api, Expired, Locked } from "./api";
import { Coin, Icon } from "./art";
import { BRAND } from "./brand";
import type { Month } from "./contract";
import { hidden, setHidden, today } from "./format";
import { arrive, depart, type Left } from "./travel";
import { Form, useLoad, type Ctx, type Toast } from "./ui";
import { SPENDING, Spending, type SpendingView } from "./views/MonthView";
import { HouseView } from "./views/house/HouseView";
import { PaymentSheet, type Opened } from "./views/payments";
import { PayrollView } from "./views/payroll";
import { Review } from "./views/Review";
import { SettingsView } from "./views/SettingsView";
import { Investments, Savings } from "./views/Wealth";
import { YearView } from "./views/YearView";

const VIEWS = {
  mes: "Tu mes",
  bolsillos: "Categorías",
  historial: "Pagos",
  nomina: "Tu nómina",
  casa: "Casa",
  ano: "Tu año",
  inversiones: "Inversiones",
  ahorro: "Ahorro",
  revisar: "Por revisar",
  ajustes: "Ajustes",
} as const;
type View = keyof typeof VIEWS;
/** Addresses from earlier versions. */
const MOVED: Record<string, View> = { inicio: "mes", gastos: "mes", patrimonio: "ahorro" };
const spending = (v: View): v is SpendingView => SPENDING.some(([x]) => x === v);
/** The month views and the year: tabs of one place in the menu. */
const tabbed = (v: View) => spending(v) || v === "ano";
const PLACES: View[] = ["mes", "nomina", "casa", "inversiones", "ahorro", "revisar", "ajustes"];
const place = (v: View) => PLACES.indexOf(tabbed(v) ? "mes" : v);
/** Views whose second part is a layer over them, not another page. */
const layered = (v: View) => v === "mes" || v === "bolsillos" || v === "ano";
const route = () => {
  const [, v, sub] = location.hash.split("/");
  let name: string | null = null;
  try {
    name = sub ? decodeURIComponent(sub) : null;
  } catch {
    /* a broken address opens the plain view */
  }
  return {
    view: v && Object.hasOwn(VIEWS, v) ? (v as View) : v && Object.hasOwn(MOVED, v) ? MOVED[v] : "mes",
    sub: name,
  };
};

export function App() {
  const [at, setAt] = useState(route);
  const [session, setSession] = useState<"in" | "locked" | "expired">("in");
  const [version, setVersion] = useState(0);
  const [toast, setToast] = useState<(Toast & { n: number }) | null>(null);
  const [online, setOnline] = useState(navigator.onLine);
  const [month, setMonth] = useState(() => today().slice(0, 7));
  const [year, setYear] = useState(() => +today().slice(0, 4));
  const [pending, setPending] = useState(0);
  const [open, setOpen] = useState<Opened>(null);
  const n = useRef(0);
  const [veiled, setVeiled] = useState(hidden);
  const veil = useCallback((v: boolean) => {
    setHidden(v);
    setVeiled(v);
  }, []);

  const fail = useCallback((e: unknown) => {
    if (e instanceof Locked) setSession("locked");
    if (e instanceof Expired) setSession("expired");
    return (e as Error).message;
  }, []);
  const say = useCallback((t: Toast) => setToast({ ...t, n: ++n.current }), []);
  const ctx = useMemo<Ctx>(
    () => ({
      version,
      fail,
      say,
      reveal: () => veil(false),
      changed: t => {
        setVersion(v => v + 1);
        if (t) say(t);
      },
      corner: (
        <>
          <a className="icon-btn only-phone" href="#/revisar" aria-current={at.view === "revisar" ? "page" : undefined}>
            <span className="sr">Revisar</span>
            <Icon of="review" />
            <Badge n={pending} />
          </a>
          <button className="icon-btn" aria-label="Ocultar cifras" aria-pressed={veiled} onClick={() => veil(!veiled)}>
            <Icon of={veiled ? "eyeOff" : "eye"} />
          </button>
          <a
            className="icon-btn only-phone"
            href="#/ajustes"
            aria-label="Ajustes"
            aria-current={at.view === "ajustes" ? "page" : undefined}
          >
            <Icon of="settings" />
          </a>
        </>
      ),
    }),
    [version, fail, say, veil, veiled, pending, at.view],
  );

  const was = useRef(at),
    before = useRef(at),
    left = useRef<Left | null>(null),
    stood = useRef(at.view);
  useEffect(() => {
    // Where the browser has already drawn its own way back, nothing is drawn on top.
    let drawn = false;
    const pop = (e: PopStateEvent) => {
      drawn = !!(e as { hasUAVisualTransition?: boolean }).hasUAVisualTransition;
    };
    const move = () => {
      const to = route();
      left.current = !drawn && place(to.view) !== place(was.current.view) ? depart() : null;
      drawn = false;
      before.current = was.current;
      was.current = to;
      setAt(to);
      setOpen(null);
    };
    const net = () => {
      setOnline(navigator.onLine);
      if (navigator.onLine) setVersion(v => v + 1);
    };
    const seen = () => {
      if (document.visibilityState === "visible") setVersion(v => v + 1);
    };
    addEventListener("popstate", pop);
    addEventListener("hashchange", move);
    addEventListener("online", net);
    addEventListener("offline", net);
    document.addEventListener("visibilitychange", seen);
    return () => {
      removeEventListener("popstate", pop);
      removeEventListener("hashchange", move);
      removeEventListener("online", net);
      removeEventListener("offline", net);
      document.removeEventListener("visibilitychange", seen);
    };
  }, []);
  useLayoutEffect(() => {
    const way = place(at.view) - place(stood.current);
    stood.current = at.view;
    if (way) arrive(left.current, way > 0 ? 1 : -1);
    left.current = null;
  }, [at]);
  // A new view starts at the top with focus on its title, so keyboard and screen reader follow.
  const shown = useRef(at);
  useEffect(() => {
    const from = shown.current;
    shown.current = at;
    document.title = `${VIEWS[at.view]} | ${BRAND}`;
    // A layer that opens or closes looks after its own focus, and another payroll month keeps its place.
    if (from === at || (from.view === at.view && (layered(at.view) || at.view === "nomina"))) return;
    // These tabs share the wallet: it stays as far away as it was.
    const tabs = tabbed(from.view) && tabbed(at.view);
    scrollTo(0, tabs ? Math.min(scrollY, 328) : 0);
    document.querySelector(".board")?.scrollTo(0, 0);
    document.querySelector<HTMLElement>("main h1")?.focus({ preventScroll: true });
  }, [at]);
  /** Closes a layer that has an address: back to where it was opened from, so the phone's back button never finds it again. */
  const back = useCallback(() => {
    const here = was.current,
      from = before.current;
    if (from !== here && from.view === here.view && !from.sub) history.back();
    else location.replace("#/" + here.view);
  }, []);
  // Toasts leave by themselves, but not while the keyboard or pointer is on them.
  const [held, setHeld] = useState(false);
  useEffect(() => {
    if (!toast || held || toast.bad) return;
    const t = setTimeout(() => setToast(null), toast.undo ? 9000 : 3500);
    return () => clearTimeout(t);
  }, [toast, held]);
  // eslint-disable-next-line react-hooks/set-state-in-effect -- a new toast starts not held
  useEffect(() => setHeld(false), [toast]);

  const undo = async (run: () => Promise<unknown>) => {
    setToast(null);
    try {
      await run();
      ctx.changed({ text: "Deshecho" });
    } catch (e) {
      say({ text: fail(e), bad: true, undo: run });
    }
    document.querySelector<HTMLElement>("main h1")?.focus({ preventScroll: true });
  };
  const leave = async () => {
    try {
      await api("DELETE", "/session");
      setSession("locked");
    } catch (e) {
      say({ text: fail(e), bad: true });
    }
  };

  if (session === "locked")
    return (
      <Login
        onIn={() => {
          setSession("in");
          setVersion(v => v + 1);
        }}
      />
    );
  if (session === "expired")
    return (
      <main className="gate">
        <div className="gate-art">
          <Coin />
        </div>
        <h1>Sesión caducada</h1>
        <p>Por seguridad hay que volver a entrar. Lo que ya guardaste sigue ahí.</p>
        <button className="btn pri" autoFocus onClick={() => location.reload()}>
          Recargar
        </button>
      </main>
    );

  return (
    <div className="shell">
      <a
        className="skip"
        href="#contenido"
        onClick={e => {
          e.preventDefault();
          document.querySelector<HTMLElement>("main h1")?.focus();
        }}
      >
        Saltar al contenido
      </a>
      <main id="contenido" className="world">
        {!online && (
          <p className="notice bad offline" role="alert">
            Sin conexión. Lo que ves puede estar atrasado y no se puede guardar.
          </p>
        )}
        {spending(at.view) && (
          <Spending
            ctx={ctx}
            view={at.view}
            sub={at.sub}
            back={back}
            month={month}
            setMonth={setMonth}
            setOpen={setOpen}
          />
        )}
        {at.view === "nomina" && <PayrollView ctx={ctx} sub={at.sub} />}
        {at.view === "casa" && <HouseView ctx={ctx} month={month} setMonth={setMonth} />}
        {at.view === "ano" && (
          <YearView ctx={ctx} year={year} setYear={setYear} setMonth={setMonth} open={at.sub} back={back} />
        )}
        {at.view === "inversiones" && <Investments ctx={ctx} />}
        {at.view === "ahorro" && <Savings ctx={ctx} sub={at.sub} setOpen={setOpen} />}
        {at.view === "revisar" && <Review ctx={ctx} setOpen={setOpen} />}
        {at.view === "ajustes" && <SettingsView ctx={ctx} month={month} setMonth={setMonth} onLeave={leave} />}
        <div className="wakes" aria-hidden="true" />
      </main>
      <Nav
        ctx={ctx}
        month={month}
        view={at.view}
        pending={pending}
        setPending={setPending}
        onAdd={() => setOpen({ mode: "new" })}
      />
      <div className="scrim" aria-hidden="true" />
      {open && (
        <PaymentSheet
          key={open.mode === "new" ? "new" : open.mode + open.p.id}
          ctx={ctx}
          open={open}
          setOpen={setOpen}
        />
      )}
      <div className="dock" role="status">
        {toast && (
          <div
            key={toast.n}
            className={"toast" + (toast.bad ? " bad" : "")}
            onPointerEnter={() => setHeld(true)}
            onPointerLeave={() => setHeld(false)}
            onFocus={() => setHeld(true)}
            onBlur={() => setHeld(false)}
          >
            <span>{toast.text}</span>
            {toast.undo && <button onClick={() => undo(toast.undo!)}>{toast.bad ? "Reintentar" : "Deshacer"}</button>}
            <button className="icon-btn" aria-label="Cerrar aviso" onClick={() => setToast(null)}>
              <Icon of="close" />
            </button>
          </div>
        )}
      </div>
    </div>
  );
}

const Badge = ({ n }: { n: number }) =>
  n > 0 ? (
    <span className="badge">
      <span className="sr">, </span>
      {n > 99 ? "99+" : n}
      <span className="sr"> pendientes</span>
    </span>
  ) : null;

/** Bottom bar on phones, side rail on wide screens. */
function Nav({
  ctx,
  month,
  view,
  pending,
  setPending,
  onAdd,
}: {
  ctx: Ctx;
  month: string;
  view: View;
  pending: number;
  setPending: (n: number) => void;
  onAdd: () => void;
}) {
  const { data } = useLoad(ctx, month, () => api<Month>("GET", `/month/${month}`));
  useEffect(() => {
    if (data) setPending(data.review_count);
    // eslint-disable-next-line react-hooks/exhaustive-deps -- setPending is a state setter; only new data matters
  }, [data]);
  const link = (v: View, icon: Parameters<typeof Icon>[0]["of"], label: string, here = view === v) => (
    <a href={"#/" + v} aria-current={here ? "page" : undefined} className={"tab tab-" + v}>
      <span className="tab-icon">
        <Icon of={icon} />
        {v === "revisar" && <Badge n={pending} />}
      </span>
      <span>{label}</span>
    </a>
  );
  // The mark slides to the section in use, behind the round button.
  const mark = useRef<HTMLSpanElement>(null);
  useLayoutEffect(() => {
    const el = mark.current!,
      nav = el.parentElement!;
    const set = () => {
      const tab = nav.querySelector<HTMLElement>("[aria-current]"),
        on = !!tab?.offsetWidth;
      el.style.opacity = on ? "1" : "0";
      if (on)
        Object.assign(el.style, {
          width: `${tab.offsetWidth}px`,
          height: `${tab.offsetHeight}px`,
          translate: `${tab.offsetLeft}px ${tab.offsetTop}px`,
        });
    };
    set();
    const ro = new ResizeObserver(set);
    ro.observe(nav);
    return () => ro.disconnect();
  }, [view]);
  return (
    <nav aria-label="Secciones" className="nav">
      <span ref={mark} className="nav-mark" aria-hidden="true" />
      {link("mes", "month", "Mes", tabbed(view))}
      {link("nomina", "pay", "Nómina")}
      {link("casa", "house", "Casa")}
      <button className="add" aria-label="Añadir pago" onClick={onAdd}>
        <Icon of="plus" />
      </button>
      {link("inversiones", "invest", "Inversiones")}
      {link("ahorro", "safe", "Ahorro")}
      {link("revisar", "review", "Revisar")}
      {link("ajustes", "settings", "Ajustes")}
    </nav>
  );
}

function Login({ onIn }: { onIn: () => void }) {
  const ctx: Ctx = { version: 0, reveal: () => {}, changed: () => {}, say: () => {}, fail: e => (e as Error).message };
  useEffect(() => {
    document.title = `Entrar | ${BRAND}`;
  }, []);
  return (
    <main className="gate">
      <div className="gate-art">
        <Coin />
      </div>
      <h1>Entra en {BRAND}</h1>
      <Form
        ctx={ctx}
        submit="Entrar"
        onSubmit={async f => {
          const password = String(f.get("password") ?? "");
          if (!password) throw new Error("Escribe tu contraseña");
          await api("POST", "/session", { password });
          onIn();
        }}
      >
        <label>
          Contraseña
          <input type="password" name="password" autoFocus autoComplete="current-password" />
        </label>
      </Form>
    </main>
  );
}
