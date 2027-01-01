// Made-up data for local testing only. Never bundled: the build starts at index.html and src/.
// Not in the order of the app: the first eight are the ones that weigh most.
const CATS = ["casa", "super", "transporte", "ocio", "compras", "salud", "viajes", "otros", "fuera", "moto", "suscripciones", "ropa", "tecnologia", "deporte", "cuidado", "regalos", "formacion", "mascota", "seguros"];
const SHOPS = ["Recibo del piso", "Mercado del Puente", "Tranvía municipal", "Teatro Corral", "Zapatería Lis", "Óptica Sur", "Hostal Mirador", "Kiosco Plaza", "Mesón La Parra", "Taller Dos Ruedas", "Música al día", "Modas Alba", "Electrónica Sol", "Club de Remo", "Peluquería Nube", "Floristería Iris", "Academia Delta", "Clínica Bigotes", "Seguros Marea"];
const PRICES = [9500, 14200, 3100, 2800, 4600, 1900, 7300, 900, 5200, 2400, 1099, 3900, 2900, 2500, 1600, 2200, 1500, 1200, 1800];
/** The real day, or APP_TODAY so the checks do not depend on the calendar. */
export const today = process.env.APP_TODAY || new Intl.DateTimeFormat("sv-SE", { timeZone: "Europe/Madrid" }).format(new Date());
export const shift = (ym, n) => { const t = +ym.slice(0, 4) * 12 + +ym.slice(5, 7) - 1 + n; return `${Math.floor(t / 12)}-${String((t % 12) + 1).padStart(2, "0")}`; };
const now = today.slice(0, 7);
const day = (back, hm = "") => { const d = new Date(Date.parse(today) - back * 864e5).toISOString().slice(0, 10); return hm ? `${d}T${hm}:00` : d; };

let id = 0;
export function payment(p) {
  const cents = p.amount_cents === undefined ? 1000 : p.amount_cents;
  return {
    id: ++id, occurred_at: day(0, "10:00"), merchant: "", kind: "purchase", amount_cents: cents, currency: "EUR",
    eur_cents: p.currency && p.currency !== "EUR" ? null : cents, mine_cents: null, card_last4: "1111", category: null, proposal: null,
    note: "", counts: true, on_bill: false, excluded: null, issues: [], duplicate_of: null, for_payment: null, purchase: null, back_cents: 0, own_cents: null, account_id: null,
    receipts: [{ source: "wallet", by: "iphone", received_at: p.occurred_at ?? day(0, "10:00"), text: "" }], ...p,
  };
}
const P = (back, hm, merchant, cents, category, extra = {}) => payment({ occurred_at: day(back, hm), merchant, amount_cents: cents, category, ...extra });

function normal() {
  id = 0;
  const bread = { id: 900, occurred_at: day(1, "08:41"), merchant: "Horno La Espiga", eur_cents: 640, sources: ["wallet"] };
  const payments = [
    P(0, "09:14", "Café Lorenzo", 280, "super"),
    P(0, "13:52", "Mercado del Puente", 4385, "super", { card_last4: "2222" }),
    P(1, "08:42", "Horno La Espiga", 640, null, { counts: false, issues: ["duplicate"], duplicate_of: bread, receipts: [{ source: "notification", by: "iphone", received_at: day(1, "08:43"), text: "Compra de 6,40 € en Horno La Espiga con la tarjeta 1111" }] }),
    { ...P(1, "08:41", "Horno La Espiga", 640, "super"), id: 900 },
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
    P(9, "13:00", "Comida de empresa", 5400, "super", { counts: false, excluded: "person" }),
    P(10, "08:00", "Gimnasio Ribera", 3900, "salud", { receipts: [{ source: "subs", by: "dot", received_at: day(10, "08:00"), text: "" }] }),
    P(11, "", "Puesto del sábado", 800, "otros", { card_last4: null, receipts: [{ source: "manual", by: "person", received_at: day(11, "12:00"), text: "" }] }),
  ];
  for (let m = 1; m <= 14; m++) for (const [i, c] of CATS.entries()) if ((i + m) % 7) payments.push(payment({
    occurred_at: `${shift(now, -m)}-${String(3 + (i * 3) % 25).padStart(2, "0")}T12:00:00`, category: c, card_last4: i % 3 ? "1111" : "2222",
    merchant: SHOPS[i],
    amount_cents: PRICES[i] + m * 137 * (i % 3),
  }));
  return {
    payments,
    plans: { [shift(now, -11)]: { salary_cents: 215000, allocations: [{ name: "Cuenta conjunta", cents: 90000, kind: "joint" }, { name: "Colchón", cents: 30000, kind: "savings" }, { name: "Gimnasio y seguros", cents: 9500, kind: "other" }], caps: { super: 25000, ocio: 9000, transporte: 6000, compras: 2000 } } },
    cards: [{ last4: "1111", name: "Diario", type: "debit", account_id: 1, by_bill: false }, { last4: "2222", name: "Virtual", type: "debit", account_id: null, by_bill: false }, { last4: "3333", name: "Viajes", type: "credit", account_id: 1, by_bill: false }],
    rules: [{ id: 1, merchant: "Café Lorenzo", category: "super" }, { id: 2, merchant: "Tranvía municipal", category: "transporte" }],
  };
}

export function scenario(name) {
  if (name === "vacio") { id = 0; return { payments: [], plans: {}, cards: [], rules: [], accounts: [], goals: [], history: [], house: house("vacio") }; }
  const s = normal();
  if (name === "consumir") {
    s.payments = [
      P(0, "09:00", "Mesón Olivar", 3200, "fuera"),
      P(0, "10:00", "Cafetería Níspero", 450, "tomar"),
      P(0, "11:00", "Bar Limonero", 600, null, { issues: ["category"] }),
      P(0, "12:00", "Mercado del Puente", 2100, "super"),
    ];
    s.rules.push({ id: 3, merchant: "Mesón Olivar", category: "fuera" });
  }
  Object.assign(s, wealth(), { house: house(name) });
  if (name === "undia") { s.history = s.history.slice(-1); s.accounts = s.accounts.filter(a => a.group !== "investment"); }
  if (name === "uno") { s.accounts = [s.accounts[0]]; s.goals = []; s.history = []; }
  if (name === "corto") s.goals[0].saved_cents = 240000; // more set aside than there is
  if (name === "singoles") s.goals = [];
  if (name === "negativo") { s.accounts[0].money.reading.cents = -31240; s.accounts = s.accounts.slice(0, 1); s.goals = []; s.history = s.history.map((h, i) => point(h.date, { daily: -31240 + (s.history.length - i) * 900, savings: 0, reserve: 0, bills: 0, emergency: 0, investment: 0 })); }
  if (name === "negativo") s.payments.unshift(P(0, "12:00", "Vuelos Cierzo", 98050, "viajes", { card_last4: "3333" }));
  if (name === "reparto") Object.values(s.plans)[0].allocations[0].cents = 190000;
  if (name === "sintarjetas") {
    s.cards = [];
    s.payments = [
      P(0, "09:14", "Café Lorenzo", 280, "super", { counts: false, issues: ["card"] }),
      P(1, "12:00", "Farmacia Olmo", 1275, "salud", { card_last4: null, counts: false, issues: ["card"] }),
    ];
  }
  // Card and pocket missing together: a shop with history, one without, and enough others to fold the list.
  if (name === "juntos" || name === "apretado") {
    const both = { card_last4: null, counts: false, issues: ["card", "category"] };
    s.payments = s.payments.filter(p => !p.issues.length);
    s.payments.push(P(0, "09:20", "Mercado del Puente", 2135, null, both), P(0, "08:10", "Quiosco Luna", 460, null, both),
      ...["Uno", "Dos", "Tres", "Cuatro", "Cinco", "Seis"].map((n, i) => P(1, `0${i + 1}:00`, `Tienda ${n}`, 1000 + i, null, { issues: ["category"] })));
  }
  // The same with a bank name that has no spaces, also as a duplicate.
  if (name === "apretado") {
    const tight = "PAYPAL*NORTHWINDINDUSTRIESHOLDINGSLTD", twin = s.payments.find(p => p.merchant === "Tienda Uno");
    for (const p of s.payments.slice(-8, -5)) p.merchant = tight;
    Object.assign(twin, { eur_cents: 1000, issues: ["duplicate"], duplicate_of: { id: 1, occurred_at: twin.occurred_at, merchant: "OTRO" + tight, eur_cents: 1000, sources: ["email"] } });
  }
  // Money that comes in: a sale, a present, a part paid back and one that does not say of what.
  if (name === "cobros" || name === "largo") {
    const by = { card_last4: null, receipts: [{ source: "manual", by: "person", received_at: day(0, "12:00"), text: "" }] };
    s.payments.push({ ...P(4, "21:30", "Cena en La Terraza", 6000, "fuera"), id: 950 },
      P(1, "18:00", "Venta de la bici", 8000, null, { ...by, kind: "income", account_id: 1 }), P(3, "10:00", "", 2000, null, { ...by, kind: "income" }),
      P(2, "12:15", name === "largo" ? "Persona_con_un_nombre_sin_espacios_larguísimo_que_no_cabe" : "Alba", 3000, null, { ...by, kind: "payback", for_payment: 950, account_id: 1 }),
      P(0, "08:30", "Bizum de Bruno", 1200, null, { ...by, kind: "payback", receipts: [{ source: "other", by: "dot", received_at: day(0, "08:31"), text: "Bizum recibido de 12,00 €" }] }));
  }
  // A credit card that counts by its bill, and last month's one paid.
  if (name === "recibo") { s.cards[2].by_bill = true; s.payments.push(P(1, "10:00", "", 31250, "credito", { receipts: [{ source: "manual", by: "person", received_at: day(1, "10:00"), text: "" }] })); }
  // Both notices are due whatever the day is: last month's pay, marked on the 1st, and a card paid by its bill.
  // In "avisosin" that card has no account of its own.
  if (name === "avisos" || name === "avisosin") {
    s.cards[2].by_bill = true;
    if (name === "avisosin") s.cards[2].account_id = null;
    const last = shift(now, -1);
    s.payrolls = { [last]: { received_cents: 215000, parts: [{ name: "Piso", cents: 70000, account_id: null, until: null }, { name: "Ahorro", cents: 20000, account_id: 2, until: null }] } };
    s.paydays = { [last]: { at: `${last}-01`, account_id: 1 } };
    s.payments.push(payment({ occurred_at: `${last}-12T12:00:00`, merchant: "Trenes del Valle", amount_cents: 4200, category: "viajes", card_last4: "3333" }));
  }
  if (name === "devuelto") s.payments = [P(0, "09:14", "Librería Faro", 1500, "compras", { kind: "refund" })];
  if (name === "largo") {
    const long = "Cooperativa de consumo responsable y productos de proximidad de la Ribera Alta, sociedad limitada unipersonal";
    Object.assign(s.payments[0], { merchant: long, amount_cents: 123456789, eur_cents: 123456789, note: "nota_sin_espacios_".repeat(12) });
    s.payments[1].merchant = "X"; s.payments[4].merchant = "مخبز السنبلة 東京書店 Żółć";
    const plan = Object.values(s.plans)[0];
    plan.salary_cents = 999999999; plan.allocations[0].name = "Aportación mensual a la cuenta conjunta del piso nuevo";
    s.cards[0].name = "Tarjeta principal del banco de siempre"; s.rules[0].merchant = long;
    s.accounts[0].name = "Cuenta nómina del banco de siempre con un nombre larguísimo que nadie acorta";
    s.accounts[1].name = "cuenta_de_ahorro_sin_espacios_".repeat(3);
    s.goals = [{ id: 1, name: "viaje_sin_espacios_".repeat(3).slice(0, 60), saved_cents: 99999999999, target_cents: 100000000000 }, { id: 2, name: "X", saved_cents: 0, target_cents: 1 }, ...Array.from({ length: 12 }, (_, i) => ({ id: 3 + i, name: i % 2 ? "東京 مخبز" : "Curso de cerámica y torno de los sábados por la mañana", saved_cents: i * 999, target_cents: i % 3 ? 100000 : null }))];
    s.accounts[2].money.reading.cents = 999999999999; s.accounts[3].investment.units = "123456789.123456"; s.accounts[3].value = 888888888888; s.accounts[3].investment.added_cents = 99999999999;
    s.accounts[5].value = 0; s.accounts[5].investment.start_cents = 0;
    for (let i = s.accounts.length; i < 30; i++) s.accounts.push(money(100 + i, `Hucha ${i + 1}`, "savings", i % 7 ? i * 1000 : 0));
    s.history = s.history.map(h => point(h.date, { ...h.groups, emergency: h.groups.emergency + 999999999999 }));
    for (let i = 0; i < 180; i++) s.payments.push(P(12 + (i % 15), "10:00", `Puesto ${i + 1}`, 100 + i, "otros"));
    CATS.forEach((c, i) => s.payments.push(P(i % 9, "11:00", SHOPS[i], PRICES[i] * (i % 4 ? 1 : 90), c)));
  }
  return s;
}

const stamp = back => day(back, "10:00");
const point = (date, groups) => ({ date, groups, total_cents: Object.values(groups).reduce((t, v) => t + v, 0) });
function money(aid, name, group, cents, back = 3, by = "person") {
  return { id: aid, name, group, closed: false, money: { reading: { cents, at: stamp(back), by }, older: [] }, investment: null };
}
function fund(aid, name, value, extra) {
  return { id: aid, name, group: "investment", closed: false, value, money: null,
    investment: { quote: "IE00B4L5Y983", units: "120.5", units_estimated: false, price: "98.42", price_date: day(1), price_state: "ok", new_price: null, start_cents: value, added_cents: 0, ...extra } };
}
function wealth() {
  const accounts = [
    money(1, "Banco del día a día", "daily", 84250, 3, "fino"),
    money(2, "Ahorro para el verano", "savings", 215000, 9),
    money(3, "Colchón", "emergency", 640000, 6),
    fund(4, "Fondo mundial", 1186000, { start_cents: 900000, added_cents: 150000 }),
    fund(5, "Acciones de chips", 742500, { quote: "NVD.DE", units: "45", price: "165.00", price_state: "check", new_price: "82.60", start_cents: 800000 }),
    fund(6, "Plan indexado", 350000, { units: "33.108221", units_estimated: true, price: "105.71", price_date: day(12), price_state: "stale", start_cents: 320000, added_cents: 20000 }),
    fund(7, "Fondo nuevo", 100000, { units: null, price: null, price_date: null, price_state: "waiting" }),
    fund(9, "Mercados emergentes", 240000, { quote: "IE00B4L5YC18", start_cents: 251000 }),
    fund(10, "Lingote de oro", 315000, { quote: "GLD", units: "9", price: "350.00", start_cents: 300000 }),
    fund(11, "Apple", 98000, { quote: "AAPL", units: "4", price: "245.00" }),
    fund(12, "Cervezas del Norte", 14000, { quote: "BEER.MC", units: "10", price: "14.00", start_cents: 15000 }),
    { ...money(8, "Cuenta antigua", "savings", 0, 60), closed: true },
    money(20, "Banco de los recibos", "reserve", 38000, 4),
    money(21, "Cuenta de la nómina", "bills", 52500, 4),
  ];
  accounts[0].money.older = [{ cents: 90000, at: stamp(20), by: "person" }];
  const history = [];
  for (let back = 120; back >= 0; back--) {
    if ((back > 63 && back < 71) || back === 30 || back === 32) continue; // days the server was not running
    const w = Math.round(Math.sin(back / 9) * 42000 + Math.sin(back / 3.1) * 11000);
    history.push(point(day(back), { daily: 84250 + (back % 30) * 1500, savings: 215000 - back * 300, reserve: 38000, bills: 52500, emergency: 640000 - back * 500, investment: 3045500 - back * 2100 + w }));
  }
  const goals = [{ id: 1, name: "Viaje a la costa", saved_cents: 60000, target_cents: 90000 }, { id: 2, name: "Bici nueva", saved_cents: 25000, target_cents: null }];
  return { accounts, goals, history };
}

// The house: made-up bills for the fourteen months up to today. The current month is half noted.
export function house(name) {
  const now = today.slice(0, 7),
    keys = [
      "mortgage",
      "food",
      "instalments",
      "community",
      "power",
      "gas",
      "internet",
      "gym",
      "water",
      "insurance",
      "property_tax",
      "waste",
    ];
  const every = { water: 3, insurance: 12, property_tax: 12, waste: 12 };
  const items = keys.map(key => ({ key, pot_id: null, every: every[key] ?? 1, lag_months: key === "gas" ? 2 : 0 }));
  if (name === "vacio") return { pots: [], items, fixed: [], bills: [] };
  const pot = (id, name, monthly_cents, day, cents) => ({ id, name, monthly_cents, day, cents });
  const pots = [
    pot(1, "Cuenta común", 90000, 1, 79500),
    pot(2, "Recibos", 15500, 5, 20800),
    pot(3, "Comida", 60000, 1, 63000),
  ];
  for (const i of items) i.pot_id = i.key === "food" ? 3 : ["power", "internet", "gym"].includes(i.key) ? 2 : 1;
  // Oldest first, ending with the month before this one. Zero: no bill that month.
  const past = {
    mortgage: Array(13).fill(620),
    food: [288, 301, 296, 291, 305, 288, 310, 296, 302, 275, 260, 308, 312],
    instalments: Array(13).fill(75),
    community: Array(13).fill(65),
    power: [52, 60, 68, 71, 66, 58, 49, 44, 46, 61, 63, 50, 57],
    gas: [15, 41, 78, 74, 92, 88, 64, 38, 19, 12, 11, 14, 33],
    internet: Array(13).fill(35),
    gym: Array(13).fill(30),
    water: [0, 36, 0, 0, 38, 0, 0, 41, 0, 0, 47, 0, 0],
    insurance: [228, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 240],
    property_tax: [0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 384, 0, 0],
    waste: [0, 0, 0, 0, 0, 0, 0, 96, 0, 0, 0, 0, 0],
  };
  const bills = [];
  for (let i = 0; i < 13; i++)
    for (const key of keys) if (past[key][i]) bills.push({ key, month: shift(now, i - 13), cents: past[key][i] * 100 });
  for (const [key, cents] of [
    ["mortgage", 62000],
    ["community", 6500],
    ["internet", 3500],
  ])
    bills.push({ key, month: now, cents });
  if (name === "negativo") pots[0].cents = -31240;
  if (name === "largo") {
    pots[0].name = "Cuenta común para todos los gastos";
    pots[1].name = "cuenta_de_recibos_sin_espacios_larga";
    pots[2].cents = -999999999;
    pots.push(
      pot(4, "Vacaciones", 0, 1, 99999999999),
      pot(5, "X", 100, 28, 0),
      pot(6, "Reformas y arreglos de la casa", 5000, 12, -5),
    );
    pots[0].cents = 123456789;
    for (const b of bills) if (b.month === now) b.cents = 99999999;
  }
  const fixed = [
    ["mortgage", 62000],
    ["community", 6500],
    ["internet", 3500],
  ].map(([key, cents]) => ({ key, cents }));
  return { pots, items, fixed, bills };
}
