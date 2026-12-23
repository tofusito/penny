import type { Category, Payment, Source } from "./contract";

export const CATEGORIES: Category[] = ["casa", "comida", "transporte", "ocio", "compras", "salud", "viajes", "otros"];
export const NAME: Record<Category | "none", string> = {
  casa: "Casa", comida: "Comida", transporte: "Transporte", ocio: "Ocio", compras: "Compras",
  salud: "Salud", viajes: "Viajes", otros: "Otros", none: "Sin clasificar",
};
export const SOURCE: Record<Source, string> = { manual: "A mano", wallet: "Cartera del iPhone", notification: "Aviso del banco", email: "Correo", subs: "Suscripciones", other: "Otro origen" };
const MONTHS = ["enero", "febrero", "marzo", "abril", "mayo", "junio", "julio", "agosto", "septiembre", "octubre", "noviembre", "diciembre"];
const DAYS = ["domingo", "lunes", "martes", "miércoles", "jueves", "viernes", "sábado"];

const number = (cents: number) => (cents / 100).toLocaleString("es-ES", { minimumFractionDigits: 2, maximumFractionDigits: 2, useGrouping: "always" } as Intl.NumberFormatOptions);
export const eur = (cents: number) => number(cents).replace("-", "−") + " €";
export const money = (cents: number, currency: string) => (currency === "EUR" ? eur(cents) : `${number(cents)} ${currency}`);

export const today = () => new Intl.DateTimeFormat("sv-SE", { timeZone: "Europe/Madrid" }).format(new Date());
export const cap = (s: string) => s.charAt(0).toUpperCase() + s.slice(1);
export const monthName = (ym: string) => MONTHS[+ym.slice(5, 7) - 1];
export const monthTitle = (ym: string) => `${cap(monthName(ym))} ${ym.slice(0, 4)}`;
export const shiftMonth = (ym: string, n: number) => {
  const t = +ym.slice(0, 4) * 12 + +ym.slice(5, 7) - 1 + n;
  return `${Math.floor(t / 12)}-${String((t % 12) + 1).padStart(2, "0")}`;
};
export const dayTitle = (iso: string, now = today()) => {
  const d = iso.slice(0, 10), diff = Math.round((Date.parse(now) - Date.parse(d)) / 864e5);
  if (diff === 0) return "Hoy";
  if (diff === 1) return "Ayer";
  return `${cap(DAYS[new Date(d + "T00:00:00Z").getUTCDay()])} ${+d.slice(8)} de ${monthName(d)}${d.slice(0, 4) === now.slice(0, 4) ? "" : " de " + d.slice(0, 4)}`;
};
export const time = (iso: string) => (iso.length > 10 ? iso.slice(11, 16) : "");

/** "12,99", "1.234,5" or "12.99" to cents. Null when it is not an amount. */
export function cents(text: string): number | null {
  let t = text.replace(/[\s€]/g, "");
  if (t.includes(",")) t = t.replace(/\./g, "").replace(",", ".");
  else if (/^\d{1,3}(\.\d{3})+$/.test(t)) t = t.replace(/\./g, "");
  return /^\d{1,7}(\.\d{1,2})?$/.test(t) ? Math.round(+t * 100) : null;
}
export const asText = (c: number | null) => (c === null ? "" : (c / 100).toFixed(2).replace(".", ","));

export const merchantName = (p: { merchant: string }) => p.merchant || "Comercio sin leer";
/** Why a payment is left out of the totals. The server decides `counts`; this only words it. */
export function whyNot(p: Payment): string {
  if (p.counts) return "";
  if (p.excluded === "person") return "No suma: no es tuyo";
  if (p.excluded === "untracked_card") return "No suma: tarjeta no seguida";
  if (p.kind === "settlement") return "No suma: liquidación de la tarjeta";
  if (p.kind === "transfer") return "No suma: traspaso entre cuentas";
  return "Aún no suma: por revisar";
}
