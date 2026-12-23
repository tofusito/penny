import { useCallback, useEffect, useMemo, useRef, useState } from "react";
import { api, Expired, Locked } from "./api";
import { Coin, Icon } from "./art";
import { BRAND } from "./brand";
import type { Month } from "./contract";
import { hidden, setHidden, today } from "./format";
import { Form, useLoad, type Ctx, type Toast } from "./ui";
import { History } from "./views/History";
import { MonthView } from "./views/MonthView";
import { PaymentSheet, type Opened } from "./views/payments";
import { Pockets } from "./views/Pockets";
import { Review } from "./views/Review";
import { SettingsView } from "./views/SettingsView";
import { Investments, Savings } from "./views/Wealth";
import { YearView } from "./views/YearView";

const VIEWS = { mes: "Tu mes", bolsillos: "Categorías", historial: "Pagos", ano: "Tu año", inversiones: "Inversiones", ahorro: "Ahorro", revisar: "Por revisar", ajustes: "Ajustes" } as const;
type View = keyof typeof VIEWS;
/** Addresses from earlier versions. */
const MOVED: Record<string, View> = { inicio: "mes", gastos: "mes", patrimonio: "ahorro" };
/** Three ways to look at the month. */
const SPENDING = [["mes", "Mes"], ["bolsillos", "Categorías"], ["historial", "Pagos"]] as const;
const spending = (v: View) => SPENDING.some(([x]) => x === v);
const route = () => {
  const [, v, sub] = location.hash.split("/");
  let name: string | null = null;
  try { name = sub ? decodeURIComponent(sub) : null; } catch { /* a broken address opens the plain view */ }
  return { view: v && Object.hasOwn(VIEWS, v) ? (v as View) : v && Object.hasOwn(MOVED, v) ? MOVED[v] : "mes", sub: name };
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
  const veil = useCallback((v: boolean) => { setHidden(v); setVeiled(v); }, []);

  const fail = useCallback((e: unknown) => {
    if (e instanceof Locked) setSession("locked");
    if (e instanceof Expired) setSession("expired");
    return (e as Error).message;
  }, []);
  const say = useCallback((t: Toast) => setToast({ ...t, n: ++n.current }), []);
  const ctx = useMemo<Ctx>(() => ({
    version, fail, say, reveal: () => veil(false),
    changed: t => { setVersion(v => v + 1); if (t) say(t); },
  }), [version, fail, say, veil]);

  const first = useRef(true);
  useEffect(() => {
    const move = () => { setAt(route()); setOpen(null); };
    const net = () => { setOnline(navigator.onLine); if (navigator.onLine) setVersion(v => v + 1); };
    const seen = () => { if (document.visibilityState === "visible") setVersion(v => v + 1); };
    addEventListener("hashchange", move); addEventListener("online", net); addEventListener("offline", net);
    document.addEventListener("visibilitychange", seen);
    return () => { removeEventListener("hashchange", move); removeEventListener("online", net); removeEventListener("offline", net); document.removeEventListener("visibilitychange", seen); };
  }, []);
  // A new view starts at the top with focus on its title, so keyboard and screen reader follow.
  useEffect(() => {
    document.title = `${VIEWS[at.view]} | ${BRAND}`;
    if (first.current) { first.current = false; return; }
    scrollTo(0, 0);
    document.querySelector<HTMLElement>("main h1")?.focus({ preventScroll: true });
  }, [at]);
  // Toasts leave by themselves, but not while the keyboard or pointer is on them.
  const [held, setHeld] = useState(false);
  useEffect(() => {
    if (!toast || held || toast.bad) return;
    const t = setTimeout(() => setToast(null), toast.undo ? 9000 : 3500);
    return () => clearTimeout(t);
  }, [toast, held]);
  useEffect(() => setHeld(false), [toast]);

  const undo = async (run: () => Promise<unknown>) => {
    setToast(null);
    try { await run(); ctx.changed({ text: "Deshecho" }); } catch (e) { say({ text: fail(e), bad: true, undo: run }); }
    document.querySelector<HTMLElement>("main h1")?.focus({ preventScroll: true });
  };
  const leave = async () => { try { await api("DELETE", "/session"); setSession("locked"); } catch (e) { say({ text: fail(e), bad: true }); } };

  if (session === "locked") return <Login onIn={() => { setSession("in"); setVersion(v => v + 1); }} />;
  if (session === "expired") return (
    <main className="gate"><div className="gate-art"><Coin /></div><h1>Sesión caducada</h1><p>Por seguridad hay que volver a entrar. Lo que ya guardaste sigue ahí.</p><button className="btn pri" autoFocus onClick={() => location.reload()}>Recargar</button></main>
  );

  return (
    <div className="shell">
      <a className="skip" href="#contenido" onClick={e => { e.preventDefault(); document.querySelector<HTMLElement>("main h1")?.focus(); }}>Saltar al contenido</a>
      <Nav ctx={ctx} month={month} view={at.view} pending={pending} setPending={setPending} onAdd={() => setOpen({ mode: "new" })} />
      <main id="contenido" className={"view view-" + at.view}>
        <div className="top">
          <span className="top-brand"><Coin />{BRAND}</span>
          <a className="round only-phone" href="#/revisar" aria-current={at.view === "revisar" ? "page" : undefined}><span className="sr">Revisar</span><Icon of="review" /><Badge n={pending} /></a>
          <button className="round" aria-label="Ocultar cifras" aria-pressed={veiled} onClick={() => veil(!veiled)}><Icon of={veiled ? "eyeOff" : "eye"} /></button>
          <a className="round only-phone" href="#/ajustes" aria-label="Ajustes" aria-current={at.view === "ajustes" ? "page" : undefined}><Icon of="settings" /></a>
        </div>
        {!online && <p className="notice bad" role="alert">Sin conexión. Lo que ves puede estar atrasado y no se puede guardar.</p>}
        {spending(at.view) && <nav className="seg subnav" aria-label="Vistas del mes">{SPENDING.map(([v, label]) => <a key={v} href={"#/" + v} aria-current={at.view === v ? "page" : undefined}>{label}</a>)}</nav>}
        {at.view === "mes" && <MonthView ctx={ctx} month={month} setMonth={setMonth} setOpen={setOpen} />}
        {at.view === "bolsillos" && <Pockets ctx={ctx} month={month} setMonth={setMonth} open={at.sub} setOpen={setOpen} />}
        {at.view === "historial" && <History key={at.sub ?? ""} ctx={ctx} search={at.sub ?? ""} setOpen={setOpen} />}
        {at.view === "ano" && <YearView ctx={ctx} year={year} setYear={setYear} setMonth={setMonth} open={at.sub} />}
        {at.view === "inversiones" && <Investments ctx={ctx} />}
        {at.view === "ahorro" && <Savings ctx={ctx} />}
        {at.view === "revisar" && <Review ctx={ctx} setOpen={setOpen} />}
        {at.view === "ajustes" && <SettingsView ctx={ctx} month={month} setMonth={setMonth} onLeave={leave} />}
      </main>
      {open && <PaymentSheet key={open.mode === "new" ? "new" : open.mode + open.p.id} ctx={ctx} open={open} setOpen={setOpen} />}
      <div className="dock" role="status">
        {toast && <div key={toast.n} className={"toast" + (toast.bad ? " bad" : "")} onPointerEnter={() => setHeld(true)} onPointerLeave={() => setHeld(false)} onFocus={() => setHeld(true)} onBlur={() => setHeld(false)}>
          <span>{toast.text}</span>
          {toast.undo && <button onClick={() => undo(toast.undo!)}>{toast.bad ? "Reintentar" : "Deshacer"}</button>}
          <button className="icon-btn" aria-label="Cerrar aviso" onClick={() => setToast(null)}><Icon of="close" /></button>
        </div>}
      </div>
    </div>
  );
}

const Badge = ({ n }: { n: number }) => (n > 0 ? <span className="badge"><span className="sr">, </span>{n > 99 ? "99+" : n}<span className="sr"> pendientes</span></span> : null);

/** Bottom bar on phones, side rail on wide screens. */
function Nav({ ctx, month, view, pending, setPending, onAdd }: { ctx: Ctx; month: string; view: View; pending: number; setPending: (n: number) => void; onAdd: () => void }) {
  const { data } = useLoad(ctx, month, () => api<Month>("GET", `/month/${month}`));
  useEffect(() => { if (data) setPending(data.review_count); }, [data]);
  const link = (v: View, icon: Parameters<typeof Icon>[0]["of"], label: string, here = view === v) => (
    <a href={"#/" + v} aria-current={here ? "page" : undefined} className={"tab tab-" + v}>
      <span className="tab-icon"><Icon of={icon} />{v === "revisar" && <Badge n={pending} />}</span>
      <span>{label}</span>
    </a>
  );
  return (
    <nav aria-label="Secciones" className="nav">
      <span className="wordmark"><Coin />{BRAND}</span>
      {link("mes", "month", "Mes", spending(view))}
      {link("ano", "year", "Año")}
      <button className="add" aria-label="Añadir pago" onClick={onAdd}><span><Icon of="plus" /></span><span className="add-label">Añadir pago</span></button>
      {link("inversiones", "invest", "Inversiones")}
      {link("ahorro", "safe", "Ahorro")}
      {link("revisar", "review", "Revisar")}
      {link("ajustes", "settings", "Ajustes")}
    </nav>
  );
}

function Login({ onIn }: { onIn: () => void }) {
  const ctx: Ctx = { version: 0, reveal: () => {}, changed: () => {}, say: () => {}, fail: e => (e as Error).message };
  useEffect(() => { document.title = `Entrar | ${BRAND}`; }, []);
  return (
    <main className="gate">
      <div className="gate-art"><Coin /></div>
      <h1>Entra en {BRAND}</h1>
      <Form ctx={ctx} submit="Entrar" onSubmit={async f => {
        const password = String(f.get("password") ?? "");
        if (!password) throw new Error("Escribe tu contraseña");
        await api("POST", "/session", { password }); onIn();
      }}>
        <label>Contraseña<input type="password" name="password" autoFocus autoComplete="current-password" /></label>
      </Form>
    </main>
  );
}
