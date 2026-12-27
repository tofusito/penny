import type { Card, Category, Kind, Payment, Source } from "./contract";

export const CATEGORIES: Category[] = [
  "casa",
  "super",
  "fuera",
  "tomar",
  "transporte",
  "moto",
  "suscripciones",
  "ocio",
  "compras",
  "ropa",
  "tecnologia",
  "salud",
  "deporte",
  "cuidado",
  "regalos",
  "formacion",
  "mascota",
  "seguros",
  "viajes",
  "credito",
  "otros",
];
export const NAME: Record<Category | "none", string> = {
  casa: "Casa",
  super: "Súper",
  fuera: "Comer fuera",
  tomar: "Tomar algo",
  transporte: "Transporte",
  moto: "Moto",
  suscripciones: "Suscripciones",
  ocio: "Ocio",
  compras: "Compras",
  ropa: "Ropa",
  tecnologia: "Tecnología",
  salud: "Salud",
  deporte: "Deporte",
  cuidado: "Cuidado personal",
  regalos: "Regalos",
  formacion: "Formación",
  mascota: "Mascota",
  seguros: "Seguros e impuestos",
  viajes: "Viajes",
  credito: "Pago de crédito",
  otros: "Otros",
  none: "Sin clasificar",
};
/** Biggest first, or in the fixed order while figures are hidden: an order by money gives it away. */
export const byMoney = <T extends { category: Category | null; spent_cents: number }>(list: T[]) => {
  const place = (x: T) => (x.category ? CATEGORIES.indexOf(x.category) : CATEGORIES.length);
  return [...list].sort((a, b) => (hidden() ? place(a) - place(b) : b.spent_cents - a.spent_cents));
};
export const SOURCE: Record<Source, string> = {
  manual: "A mano",
  wallet: "Cartera del iPhone",
  notification: "Aviso del banco",
  email: "Correo",
  subs: "Suscripciones",
  other: "Otro origen",
};
const MONTHS = [
  "enero",
  "febrero",
  "marzo",
  "abril",
  "mayo",
  "junio",
  "julio",
  "agosto",
  "septiembre",
  "octubre",
  "noviembre",
  "diciembre",
];
const DAYS = ["domingo", "lunes", "martes", "miércoles", "jueves", "viernes", "sábado"];

// "Hide figures" lives on this device. Every amount goes through these helpers.
const KEY = "hide-figures";
const stored = () => {
  try {
    return localStorage.getItem(KEY) === "1";
  } catch {
    return false;
  }
};
let hide = stored();
export const hidden = () => hide;
export const setHidden = (v: boolean) => {
  hide = v;
  try {
    localStorage.setItem(KEY, v ? "1" : "0");
  } catch {
    /* private mode: lasts until reload */
  }
};
export const MASK = "••••";
/** Free text that may quote figures (bank notices, notes). */
export const masked = (text: string) => (hide ? text.replace(/\d+(?:[.,\s]\d+)*/g, MASK) : text);

const number = (cents: number) =>
  (cents / 100).toLocaleString("es-ES", {
    minimumFractionDigits: 2,
    maximumFractionDigits: 2,
    useGrouping: "always",
  } as Intl.NumberFormatOptions);
export const eur = (cents: number) => (hide ? MASK : number(cents).replace("-", "−")) + " €";
export const money = (cents: number, currency: string) =>
  currency === "EUR" ? eur(cents) : `${hide ? MASK : number(cents)} ${currency}`;
/** Decimal text from the server ("1234.5") shown the Spanish way, without rounding it. */
export const decimal = (text: string) => {
  if (hide) return MASK;
  const [whole, part] = text.split(".");
  return whole.replace(/\B(?=(\d{3})+(?!\d))/g, ".") + (part ? "," + part : "");
};
/** "3,5" or "1.000" to the decimal text the server takes. Null when it is not a number of units. */
export function units(text: string): string | null {
  let t = text.replace(/\s/g, "");
  if (t.includes(",")) t = t.replace(/\./g, "").replace(",", ".");
  else if (/^\d{1,3}(\.\d{3}){2,}$/.test(t)) t = t.replace(/\./g, "");
  return /^\d{1,9}(\.\d{1,6})?$/.test(t) ? t : null;
}

export const today = () => new Intl.DateTimeFormat("sv-SE", { timeZone: "Europe/Madrid" }).format(new Date());
export const cap = (s: string) => s.charAt(0).toUpperCase() + s.slice(1);
export const monthName = (ym: string) => MONTHS[+ym.slice(5, 7) - 1];
export const monthTitle = (ym: string) => `${cap(monthName(ym))} ${ym.slice(0, 4)}`;
export const shiftMonth = (ym: string, n: number) => {
  const t = +ym.slice(0, 4) * 12 + +ym.slice(5, 7) - 1 + n;
  return `${Math.floor(t / 12)}-${String((t % 12) + 1).padStart(2, "0")}`;
};
export const dayTitle = (iso: string, now = today()) => {
  const d = iso.slice(0, 10),
    diff = Math.round((Date.parse(now) - Date.parse(d)) / 864e5);
  if (diff === 0) return "Hoy";
  if (diff === 1) return "Ayer";
  return `${cap(DAYS[new Date(d + "T00:00:00Z").getUTCDay()])} ${+d.slice(8)} de ${monthName(d)}${d.slice(0, 4) === now.slice(0, 4) ? "" : " de " + d.slice(0, 4)}`;
};
export const time = (iso: string) => (iso.length > 10 ? iso.slice(11, 16) : "");

export const shortDate = (iso: string, now = today()) =>
  `${+iso.slice(8, 10)} de ${monthName(iso)}${iso.slice(0, 4) === now.slice(0, 4) ? "" : " de " + iso.slice(0, 4)}`;
/** Like `cents`, also accepting an overdrawn balance. */
export const signedCents = (text: string) => {
  const t = text.trim(),
    below = /^[-−]/.test(t),
    v = cents(below ? t.slice(1) : t);
  return v === null ? null : below && v ? -v : v;
};

/** "12,99", "1.234,5" or "12.99" to cents. Null when it is not an amount. */
export function cents(text: string): number | null {
  let t = text.replace(/[\s€]/g, "");
  if (t.includes(",")) t = t.replace(/\./g, "").replace(",", ".");
  else if (/^\d{1,3}(\.\d{3})+$/.test(t)) t = t.replace(/\./g, "");
  return /^\d{1,7}(\.\d{1,2})?$/.test(t) ? Math.round(+t * 100) : null;
}
export const asText = (c: number | null) => (c === null ? "" : (c / 100).toFixed(2).replace(".", ","));

/** The same shop written two ways, near enough to the server's rule. */
export const plain = (s: string) =>
  s
    .normalize("NFD")
    .replace(/\p{M}/gu, "")
    .toLowerCase()
    .split(/[^\p{L}\p{N}]+/u)
    .filter(Boolean)
    .join(" ");
export const merchantName = (p: { merchant: string; kind?: Kind; category?: Category | null }) =>
  p.merchant ||
  (p.category === "credito"
    ? NAME.credito
    : p.kind === "income"
      ? "Ingreso"
      : p.kind === "payback"
        ? "Te pagan su parte"
        : "Comercio sin leer");
/** Money that came in and is not a refund: no card, no category, never part of the spending. */
export const received = (p: { kind: Kind }) => p.kind === "payback" || p.kind === "income";
/** The card already chosen, or null for cash. */
export const usualCard = (cards: Card[]) => cards.find(c => c.default && !c.archived)?.last4 ?? null;
/** What a credit card bill is paid with. Without an account of its own, a debit card, so that a balance goes down. */
export const billCard = (cards: Card[], last4: string) => {
  if (cards.some(c => c.last4 === last4 && c.account_id !== null)) return last4;
  const debit = cards.filter(c => c.type === "debit" && !c.archived);
  return (debit.find(c => c.default) ?? debit.find(c => c.account_id !== null))?.last4 ?? last4;
};
/** Spent without a card, once nobody has to say which one it was. */
export const inCash = (p: Payment) =>
  !p.card_last4 &&
  p.account_id === null &&
  !p.excluded &&
  (p.kind === "purchase" || p.kind === "refund") &&
  p.category !== "credito" &&
  !p.issues.includes("card");
/** Which drawing and colour a payment wears. */
export const look = (p: Payment) => (received(p) ? "in" : (p.category ?? p.proposal?.category ?? "none"));
/** Why a payment is left out of the totals. The server decides `counts`; this only words it. */
export function whyNot(p: Payment): string {
  if (p.counts) return "";
  if (p.excluded === "person") return "No suma: no es tuyo";
  if (p.excluded === "untracked_card") return "No suma: tarjeta no seguida";
  if (p.kind === "settlement") return "No suma: liquidación de la tarjeta";
  if (p.kind === "transfer") return "No suma: traspaso entre cuentas";
  if (received(p)) return p.issues.length ? "Por revisar" : "";
  return p.on_bill && !p.issues.length ? "No suma: va en el pago de crédito" : "Aún no suma: por revisar";
}
