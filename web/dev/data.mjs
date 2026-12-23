// Made-up data for local testing only. Never bundled: the build starts at index.html and src/.
const CATS = ["casa", "comida", "transporte", "ocio", "compras", "salud", "viajes", "otros"];
export const today = new Intl.DateTimeFormat("sv-SE", { timeZone: "Europe/Madrid" }).format(new Date());
export const shift = (ym, n) => { const t = +ym.slice(0, 4) * 12 + +ym.slice(5, 7) - 1 + n; return `${Math.floor(t / 12)}-${String((t % 12) + 1).padStart(2, "0")}`; };
const now = today.slice(0, 7);
const day = (back, hm = "") => { const d = new Date(Date.parse(today) - back * 864e5).toISOString().slice(0, 10); return hm ? `${d}T${hm}:00` : d; };

let id = 0;
export function payment(p) {
  const cents = p.amount_cents === undefined ? 1000 : p.amount_cents;
  return {
    id: ++id, occurred_at: day(0, "10:00"), merchant: "", kind: "purchase", amount_cents: cents, currency: "EUR",
    eur_cents: p.currency && p.currency !== "EUR" ? null : cents, mine_cents: null, card_last4: "1111", category: null, proposal: null,
    note: "", counts: true, excluded: null, issues: [], duplicate_of: null,
    receipts: [{ source: "wallet", by: "iphone", received_at: p.occurred_at ?? day(0, "10:00"), text: "" }], ...p,
  };
}
const P = (back, hm, merchant, cents, category, extra = {}) => payment({ occurred_at: day(back, hm), merchant, amount_cents: cents, category, ...extra });

function normal() {
  id = 0;
  const bread = { id: 900, occurred_at: day(1, "08:41"), merchant: "Horno La Espiga", eur_cents: 640, sources: ["wallet"] };
  const payments = [
    P(0, "09:14", "Café Lorenzo", 280, "comida"),
    P(0, "13:52", "Mercado del Puente", 4385, "comida", { card_last4: "2222" }),
    P(1, "08:42", "Horno La Espiga", 640, null, { counts: false, issues: ["duplicate"], duplicate_of: bread, receipts: [{ source: "notification", by: "iphone", received_at: day(1, "08:43"), text: "Compra de 6,40 € en Horno La Espiga con la tarjeta 1111" }] }),
    { ...P(1, "08:41", "Horno La Espiga", 640, "comida"), id: 900 },
    P(1, "19:05", "Tranvía municipal", 1220, "transporte"),
    P(2, "21:30", "Cine Alameda", 1850, "ocio", { card_last4: "3333", mine_cents: 925, note: "A medias" }),
    P(2, "17:10", "Papelería Norte", 2390, null, { issues: ["category"], proposal: { category: "compras", by: "dot" } }),
    P(3, "", "", null, null, { eur_cents: null, counts: false, issues: ["amount"], receipts: [{ source: "notification", by: "iphone", received_at: day(3, "11:02"), text: "Has pagado en TIENDA RIO 1,234 con tu tarjeta 2222" }] }),
    P(3, "16:20", "Harbour Books", 1800, "ocio", { currency: "GBP", counts: false, issues: ["fx"], card_last4: "3333" }),
    P(4, "12:00", "Farmacia Olmo", 1275, "salud", { card_last4: null, counts: false, issues: ["card"], receipts: [{ source: "notification", by: "iphone", received_at: day(4, "12:00"), text: "Pago de 12,75 € en Farmacia Olmo" }] }),
    P(4, "18:00", "Librería Faro", 1500, "compras", { kind: "refund", counts: false, issues: ["share"], receipts: [{ source: "email", by: "dot", received_at: day(4, "18:00"), text: "Devolución de 15,00 € en Librería Faro" }] }),
    P(5, "10:30", "Ferretería Siete", 3420, "casa"),
    P(5, "14:10", "Trenes del Valle", 6280, "viajes", { card_last4: "3333" }),
    P(6, "09:00", "Cargo de la tarjeta", 41200, null, { kind: "settlement", counts: false, card_last4: "2222" }),
    P(7, "11:45", "Traspaso a mi ahorro", 10000, null, { kind: "transfer", counts: false }),
    P(8, "22:12", "Bar El Recodo", 2600, "ocio", { card_last4: "9999", counts: false, excluded: "untracked_card" }),
    P(9, "13:00", "Comida de empresa", 5400, "comida", { counts: false, excluded: "person" }),
    P(10, "08:00", "Gimnasio Ribera", 3900, "salud", { receipts: [{ source: "subs", by: "dot", received_at: day(10, "08:00"), text: "" }] }),
    P(11, "", "Puesto del sábado", 800, "otros", { card_last4: null, receipts: [{ source: "manual", by: "person", received_at: day(11, "12:00"), text: "" }] }),
  ];
  for (let m = 1; m <= 5; m++) for (const [i, c] of CATS.entries()) if ((i + m) % 7) payments.push(payment({
    occurred_at: `${shift(now, -m)}-${String(3 + i * 3).padStart(2, "0")}T12:00:00`, category: c, card_last4: i % 3 ? "1111" : "2222",
    merchant: ["Recibo del piso", "Mercado del Puente", "Tranvía municipal", "Teatro Corral", "Zapatería Lis", "Óptica Sur", "Hostal Mirador", "Kiosco Plaza"][i],
    amount_cents: [9500, 14200, 3100, 2800, 4600, 1900, 7300, 900][i] + m * 137 * (i % 3),
  }));
  return {
    payments,
    plans: { [shift(now, -11)]: { salary_cents: 215000, allocations: [{ name: "Cuenta conjunta", cents: 90000, kind: "joint" }, { name: "Colchón", cents: 30000, kind: "savings" }, { name: "Gimnasio y seguros", cents: 9500, kind: "other" }], caps: { comida: 25000, ocio: 9000, transporte: 6000, compras: 2000 } } },
    cards: [{ last4: "1111", name: "Diario", type: "debit" }, { last4: "2222", name: "Compartida", type: "debit" }, { last4: "3333", name: "Viajes", type: "credit" }],
    rules: [{ id: 1, merchant: "Café Lorenzo", category: "comida" }, { id: 2, merchant: "Tranvía municipal", category: "transporte" }],
  };
}

export function scenario(name) {
  if (name === "vacio") { id = 0; return { payments: [], plans: {}, cards: [], rules: [] }; }
  const s = normal();
  if (name === "negativo") s.payments.unshift(P(0, "12:00", "Vuelos Cierzo", 98050, "viajes", { card_last4: "3333" }));
  if (name === "reparto") Object.values(s.plans)[0].allocations[0].cents = 190000;
  if (name === "largo") {
    const long = "Cooperativa de consumo responsable y productos de proximidad de la Ribera Alta, sociedad limitada unipersonal";
    Object.assign(s.payments[0], { merchant: long, amount_cents: 123456789, eur_cents: 123456789, note: "nota_sin_espacios_".repeat(12) });
    s.payments[1].merchant = "X"; s.payments[4].merchant = "مخبز السنبلة 東京書店 Żółć";
    const plan = Object.values(s.plans)[0];
    plan.salary_cents = 999999999; plan.allocations[0].name = "Aportación mensual a la cuenta conjunta del piso nuevo";
    s.cards[0].name = "Tarjeta principal del banco de siempre"; s.rules[0].merchant = long;
    for (let i = 0; i < 180; i++) s.payments.push(P(12 + (i % 15), "10:00", `Puesto ${i + 1}`, 100 + i, "otros"));
  }
  return s;
}
