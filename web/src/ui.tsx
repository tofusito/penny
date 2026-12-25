import { useCallback, useEffect, useRef, useState, type FormEvent, type ReactNode } from "react";
import { Coin } from "./art";
import { eur, hidden } from "./format";

export type Toast = { text: string; undo?: () => Promise<unknown>; bad?: boolean };
export type Ctx = {
  /** Changes after every saved change, so views read again. */
  version: number;
  changed: (toast?: Toast) => void;
  /** Ends "hide figures". */
  reveal: () => void;
  /** Hide figures, review and settings: every page draws them in its bar. */
  corner?: ReactNode;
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
    // eslint-disable-next-line react-hooks/exhaustive-deps -- read and ctx change on every render; key says when the request changes
  }, [key]);
  useEffect(() => {
    // eslint-disable-next-line react-hooks/set-state-in-effect -- loading is what this effect is for
    load();
    return () => {
      // eslint-disable-next-line react-hooks/exhaustive-deps -- turn is a request counter, not a DOM node: bump its latest value
      turn.current++;
    };
  }, [load, ctx.version]);
  return { data: state.data, stale: state.key !== key, error: state.error, reload: load };
}

export const Failure = ({ text, retry }: { text: string; retry: () => void }) => (
  <div className="notice bad" role="alert">
    <p>{text}</p>
    <button className="btn" onClick={retry}>
      Reintentar
    </button>
  </div>
);
export const Loading = () => (
  <div className="loading" role="status">
    <span className="spin">
      <Coin />
    </span>
    Cargando
  </div>
);
export const Empty = ({
  art,
  title,
  children,
  focusable,
}: {
  art: ReactNode;
  title: string;
  children?: ReactNode;
  focusable?: boolean;
}) => (
  <div className="empty">
    <div className="empty-art">{art}</div>
    <h2 tabIndex={focusable ? -1 : undefined}>{title}</h2>
    {children}
  </div>
);

/** The last big figure on screen: the next section's rolls on from it. */
let shown = "";
/** The big figure: each digit is a reel that turns to its value. Screen readers get the plain text. */
export function Amount({ cents, className = "" }: { cents: number; className?: string }) {
  const text = eur(cents);
  // It starts at the figure it follows, or at zero, and fades in so that the old digits are never read as the new ones.
  const [ready, setReady] = useState(false),
    [from] = useState(shown);
  useEffect(() => {
    shown = text;
  }, [text]);
  useEffect(() => {
    const f = requestAnimationFrame(() => setReady(true));
    return () => cancelAnimationFrame(f);
  }, []);
  const chars = [...text],
    pace = from ? 12 : 30,
    start = (i: number) => +(from[from.length - chars.length + i] ?? 0) || 0;
  return (
    <span className={"amount " + className} style={{ "--len": chars.length } as React.CSSProperties}>
      <span className="sr">{hidden() ? "Cifra oculta" : text}</span>
      <span aria-hidden="true">
        {chars.map((c, i) =>
          /\d/.test(c) ? (
            <span className="reel" key={chars.length - i}>
              <span
                style={{
                  transform: `translateY(${-(ready ? +c : start(i))}em)`,
                  opacity: ready ? 1 : 0,
                  transitionDelay: `${i * pace}ms`,
                }}
              >
                0<br />1<br />2<br />3<br />4<br />5<br />6<br />7<br />8<br />9
              </span>
            </span>
          ) : (
            <span
              className="sign"
              key={chars.length - i}
              style={{ opacity: ready ? 1 : 0, transitionDelay: `${i * pace}ms` }}
            >
              {c}
            </span>
          ),
        )}
      </span>
    </span>
  );
}

/** Forms that arrive filled with figures wait until the person shows them. */
export function Revealed({ show, children }: { show: () => void; children: ReactNode }) {
  if (!hidden()) return <>{children}</>;
  return (
    <div className="veil">
      <p>Las cifras están ocultas. Muéstralas para cambiarlas.</p>
      <button type="button" className="btn" onClick={show}>
        Mostrar cifras
      </button>
    </div>
  );
}

/** A form that submits once at a time and shows what went wrong under it. */
export function Form({
  ctx,
  onSubmit,
  submit,
  children,
  extra,
  id,
  stay,
}: {
  id?: string;
  /** The button stays in sight. */ stay?: boolean;
  ctx: Ctx;
  onSubmit: (data: FormData) => Promise<unknown>;
  submit: string;
  children: ReactNode;
  extra?: ReactNode;
}) {
  const [error, setError] = useState("");
  const [busy, setBusy] = useState(false);
  const running = useRef(false);
  async function send(e: FormEvent<HTMLFormElement>) {
    e.preventDefault();
    if (running.current) return;
    running.current = true;
    setBusy(true);
    setError("");
    try {
      await onSubmit(new FormData(e.currentTarget));
    } catch (err) {
      setError(ctx.fail(err));
    }
    running.current = false;
    setBusy(false);
  }
  return (
    <form id={id} className="stack" onSubmit={send} noValidate>
      {children}
      <p className="form-error" role="alert">
        {error}
      </p>
      <div className={stay ? "save" : "actions"}>
        <button className="btn pri" aria-disabled={busy}>
          {busy ? "Guardando" : submit}
        </button>
        {extra}
      </div>
    </form>
  );
}

/** One-tap actions: ignores a second tap while the first is on its way. */
export function useOnce() {
  const running = useRef(false);
  const [busy, set] = useState(false);
  const once = async (f: () => Promise<unknown>) => {
    if (running.current) return;
    running.current = true;
    set(true);
    try {
      await f();
    } finally {
      running.current = false;
      set(false);
    }
  };
  return [busy, once] as const;
}
