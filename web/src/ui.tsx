import { useCallback, useEffect, useLayoutEffect, useRef, useState, type FormEvent, type ReactNode } from "react";
import { flushSync } from "react-dom";
import { Coin, Icon } from "./art";
import { eur, hidden } from "./format";

export type Toast = { text: string; undo?: () => Promise<unknown>; bad?: boolean };
export type Ctx = {
  /** Changes after every saved change, so views read again. */
  version: number;
  changed: (toast?: Toast) => void;
  /** Ends "hide figures". */
  reveal: () => void;
  say: (toast: Toast) => void;
  /** Handles session errors; returns the message for anything else. */
  fail: (e: unknown) => string;
};

/** Reads data and reads it again when `key` or the version changes. Old answers never replace new ones. */
export function useLoad<T>(ctx: Ctx, key: string, read: () => Promise<T>) {
  const [state, set] = useState<{ key: string; data?: T; error: string }>({ key, error: "" });
  const turn = useRef(0);
  const load = useCallback(async () => {
    const mine = ++turn.current;
    set(s => ({ ...s, error: "" }));
    try {
      const data = await read();
      if (mine === turn.current) set({ key, data, error: "" });
    } catch (e) {
      const error = ctx.fail(e);
      if (mine === turn.current) set(s => ({ key, data: s.key === key ? s.data : undefined, error }));
    }
  }, [key]);
  useEffect(() => { load(); return () => { turn.current++; }; }, [load, ctx.version]);
  return { data: state.data, stale: state.key !== key, error: state.error, reload: load };
}

export const Failure = ({ text, retry }: { text: string; retry: () => void }) => (
  <div className="notice bad" role="alert"><p>{text}</p><button className="btn" onClick={retry}>Reintentar</button></div>
);
export const Loading = () => <div className="loading" role="status"><span className="spin"><Coin /></span>Cargando</div>;
export const Empty = ({ art, title, children }: { art: ReactNode; title: string; children?: ReactNode }) => (
  <div className="empty"><div className="empty-art">{art}</div><h2>{title}</h2>{children}</div>
);

/** The big figure: each digit is a reel that turns to its value. Screen readers get the plain text. */
export function Amount({ cents, className = "" }: { cents: number; className?: string }) {
  const text = eur(cents);
  // The reels spin up only the first time; later changes still roll from the old figure.
  const [ready, setReady] = useState(() => document.documentElement.classList.contains("seen"));
  useEffect(() => { const f = requestAnimationFrame(() => setReady(true)); return () => cancelAnimationFrame(f); }, []);
  const chars = [...text];
  return (
    <span className={"amount " + className} style={{ "--len": chars.length } as React.CSSProperties}>
      <span className="sr">{hidden() ? "Cifra oculta" : text}</span>
      <span aria-hidden="true">{chars.map((c, i) => /\d/.test(c)
        ? <span className="reel" key={chars.length - i}><span style={{ transform: `translateY(${-(ready ? +c : 0)}em)`, transitionDelay: `${i * 30}ms` }}>0<br />1<br />2<br />3<br />4<br />5<br />6<br />7<br />8<br />9</span></span>
        : <span className="sign" key={chars.length - i}>{c}</span>)}</span>
    </span>
  );
}

/** Forms that arrive filled with figures wait until the person shows them. */
export function Revealed({ show, children }: { show: () => void; children: ReactNode }) {
  if (!hidden()) return <>{children}</>;
  return <div className="veil"><p>Las cifras están ocultas. Muéstralas para cambiarlas.</p><button type="button" className="btn" onClick={show}>Mostrar cifras</button></div>;
}

/** A native modal dialog: a bottom sheet on phones, a centred card on wide screens. Focus returns on close. */
export function Sheet({ title, onClose, children }: { title: string; onClose: () => void; children: ReactNode }) {
  const ref = useRef<HTMLDialogElement>(null);
  const down = useRef(false);
  useLayoutEffect(() => {
    const d = ref.current!, from = document.activeElement as HTMLElement | null;
    if (!d.open) d.showModal();
    d.querySelector<HTMLElement>("h2")?.focus();
    return () => {
      d.close();
      // If what opened it is gone (deleted row), land on the page title.
      queueMicrotask(() => { if (!document.querySelector("dialog[open]")) (d.dataset.return !== "title" && from?.isConnected && from !== document.body ? from : document.querySelector<HTMLElement>("main h1"))?.focus(); });
    };
  }, []);
  // Browsers may force-close after repeated Escape presses: keep React in step.
  const forced = () => { if (ref.current && !ref.current.open) flushSync(onClose); };
  return (
    <dialog ref={ref} aria-labelledby="sheet-title" onCancel={e => { e.preventDefault(); onClose(); }} onClose={forced}
      onPointerDown={e => { down.current = e.target === ref.current; }} onClick={e => { if (e.target === ref.current && down.current) onClose(); }}>
      <div className="sheet">
        <header><h2 id="sheet-title" tabIndex={-1}>{title}</h2><button type="button" className="icon-btn" aria-label="Cerrar" onClick={onClose}><Icon of="close" /></button></header>
        {children}
      </div>
    </dialog>
  );
}

/** A form that submits once at a time and shows what went wrong under it. */
export function Form({ ctx, onSubmit, submit, children, extra }: { ctx: Ctx; onSubmit: (data: FormData) => Promise<unknown>; submit: string; children: ReactNode; extra?: ReactNode }) {
  const [error, setError] = useState("");
  const [busy, setBusy] = useState(false);
  const running = useRef(false);
  async function send(e: FormEvent<HTMLFormElement>) {
    e.preventDefault();
    if (running.current) return;
    running.current = true; setBusy(true); setError("");
    try { await onSubmit(new FormData(e.currentTarget)); } catch (err) { setError(ctx.fail(err)); }
    running.current = false; setBusy(false);
  }
  return (
    <form className="stack" onSubmit={send} noValidate>
      {children}
      <p className="form-error" role="alert">{error}</p>
      <div className="actions"><button className="btn pri" aria-disabled={busy}>{busy ? "Guardando" : submit}</button>{extra}</div>
    </form>
  );
}

/** One-tap actions: ignores a second tap while the first is on its way. */
export function useOnce() {
  const running = useRef(false);
  const [busy, set] = useState(false);
  const once = async (f: () => Promise<unknown>) => {
    if (running.current) return;
    running.current = true; set(true);
    try { await f(); } finally { running.current = false; set(false); }
  };
  return [busy, once] as const;
}
