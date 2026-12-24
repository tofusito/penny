import { BRAND } from "./brand";

/** No session: show the sign-in screen. */
export class Locked extends Error {}
/** The session in front of the app (Access) ran out: only a reload helps. */
export class Expired extends Error {}
export class ApiError extends Error {
  constructor(
    message: string,
    readonly status: number,
  ) {
    super(message);
  }
}

/** `keepalive`: it arrives even if the page closes right after. */
export async function api<T = void>(method: string, path: string, body?: unknown, keepalive = false): Promise<T> {
  let r: Response;
  try {
    r = await fetch("/api" + path, {
      method,
      redirect: "manual",
      keepalive,
      headers: body === undefined ? undefined : { "content-type": "application/json" },
      body: body === undefined ? undefined : JSON.stringify(body),
    });
  } catch {
    throw new ApiError(`No hay conexión con ${BRAND}. Comprueba tu red y vuelve a intentarlo.`, 0);
  }
  if (r.type === "opaqueredirect" || r.status === 403)
    throw new Expired("Tu sesión ha caducado. Recarga la página para volver a entrar.");
  if (!r.ok) {
    const e = await r.json().catch(() => null);
    const message: string =
      e?.error ??
      (r.status >= 500
        ? `${BRAND} ha fallado al responder. Vuelve a intentarlo.`
        : "Hay algún dato que no vale. Revísalo.");
    if (r.status === 401) throw new Locked(message);
    throw new ApiError(message, r.status);
  }
  try {
    return (r.status === 204 || (r.status === 201 && !r.headers.get("content-type")) ? undefined : await r.json()) as T;
  } catch {
    throw new ApiError(`${BRAND} ha respondido algo que no se entiende. Recarga la página.`, r.status);
  }
}
