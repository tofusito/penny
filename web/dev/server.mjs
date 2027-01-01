// Local test server: serves dist/ with the production CSP and a made-up /api. Never shipped.
// Scenario per browser: open /?s=vacio | negativo | reparto | largo | error | caducada | clave | guardar | undia | uno | normal | avisos | avisosin
// --scenario NAME picks the one used without a cookie (handy for scripts that only call the API).
import { createServer } from "node:http";
import { readFile } from "node:fs/promises";
import { extname, join, normalize } from "node:path";
import { payment, scenario, shift, today } from "./data.mjs";

const port = +(process.argv[process.argv.indexOf("--port") + 1] || 0) || 4178;
const byDefault = process.argv.includes("--scenario") ? process.argv[process.argv.indexOf("--scenario") + 1] : "normal";
const dist = new URL("../dist/", import.meta.url).pathname;
const CSP = "default-src 'self'; style-src 'self' 'unsafe-inline'; img-src 'self' data:; frame-ancestors 'none'; base-uri 'none'; form-action 'none'";
const TYPES = { ".html": "text/html; charset=utf-8", ".js": "text/javascript", ".css": "text/css", ".svg": "image/svg+xml", ".png": "image/png", ".woff2": "font/woff2", ".webmanifest": "application/manifest+json", ".txt": "text/plain" };
const CATS = ["casa", "super", "fuera", "tomar", "transporte", "moto", "suscripciones", "ocio", "compras", "ropa", "tecnologia", "salud", "deporte", "cuidado", "regalos", "formacion", "mascota", "seguros", "viajes", "credito", "otros"];
const states = new Map();
const state = name => states.get(name) ?? states.set(name, { ...scenario(name), deleted: new Map(), signed: name !== "clave" }).get(name);

function derive(p, s) {
  // The same rules as the server: paybacks lower their purchase, income is apart.
  const live = s.payments, of = p.kind === "payback" ? live.find(x => x.id === p.for_payment && !x.excluded) : undefined;
  if (p.kind === "payback" && !p.excluded) { p.issues = p.issues.filter(i => i !== "purchase"); if (!of) p.issues.push("purchase"); }
  p.purchase = of ? { id: of.id, occurred_at: of.occurred_at, merchant: of.merchant, eur_cents: of.eur_cents } : null;
  p.back_cents = p.kind === "purchase" ? live.filter(x => x.kind === "payback" && x.for_payment === p.id && !x.excluded).reduce((t, x) => t + (x.eur_cents ?? 0), 0) : 0;
  p.own_cents = p.eur_cents === null ? null : Math.max(0, Math.min(p.mine_cents ?? p.eur_cents, p.eur_cents - p.back_cents));
  const spending = p.kind === "purchase" || p.kind === "refund";
  p.on_bill = spending && p.category !== "credito" && s.cards.some(c => c.last4 === p.card_last4 && c.by_bill);
  if (p.on_bill) p.issues = p.issues.filter(i => i !== "category" && i !== "share");
  p.counts = spending && !p.on_bill && p.eur_cents !== null && !p.excluded && !p.issues.some(i => i !== "category");
  return p;
}
const value = p => (p.kind === "refund" ? -1 : 1) * p.own_cents;
const arrived = p => (p.kind === "payback" || p.kind === "income") && !p.excluded && p.issues.every(i => i === "purchase");
/** Another person's card, told by an automatic notice: kept, but shown nowhere. */
const shown = p => p.excluded !== "untracked_card" || p.receipts.some(r => r.source === "manual");
const cardRoutes = new WeakMap();
const cardAccount = (s, last4) => s.cards.find(c => c.last4 === last4)?.account_id ?? null;
const movementAccount = (s, p) => p.account_id ?? (cardRoutes.has(p) ? cardRoutes.get(p) : cardAccount(s, p.card_last4));
const newest = (a, b) => b.occurred_at.localeCompare(a.occurred_at) || b.id - a.id;
const sum = list => list.reduce((t, p) => t + value(p), 0);
/** Spent the month before, up to the same day while `m` is the current month. Null when nothing counted. */
function before(s, m) {
  const last = shift(m, -1), until = m === today.slice(0, 7) ? last + today.slice(7) : last + "-99";
  const list = s.payments.filter(p => p.occurred_at.startsWith(last) && derive(p, s).counts);
  return list.length ? sum(list.filter(p => p.occurred_at.slice(0, 10) <= until)) : null;
}
function shops(list) {
  const by = Map.groupBy(list, p => p.merchant);
  return [...by].map(([merchant, of]) => ({ merchant, spent_cents: sum(of), count: of.length })).sort((a, b) => b.spent_cents - a.spent_cents);
}
function year(s, y) {
  const counted = s.payments.filter(p => derive(p, s).counts), now = today.slice(0, 7), list = counted.filter(p => p.occurred_at.startsWith(y + "-"));
  const months = Array.from({ length: 12 }, (_, i) => `${y}-${String(i + 1).padStart(2, "0")}`).filter(m => m <= now);
  const first = list.map(p => p.occurred_at.slice(0, 7)).sort()[0], whole = first ? months.filter(m => m >= first && m < now) : [];
  const average = of => whole.length ? Math.round(sum(of.filter(p => whole.includes(p.occurred_at.slice(0, 7)))) / whole.length) : null;
  const by = of => [...Map.groupBy(of, p => p.category)];
  return {
    year: y, today, first_year: Math.min(y, ...counted.map(p => +p.occurred_at.slice(0, 4))), spent_cents: sum(list), count: list.length, average_cents: average(list),
    months: months.map(m => { const of = list.filter(p => p.occurred_at.startsWith(m)); return { month: m, spent_cents: sum(of), by_category: Object.fromEntries(by(of).map(([c, x]) => [c ?? "none", sum(x)])) }; }),
    categories: by(list).map(([category, of]) => ({ category, spent_cents: sum(of), count: of.length, average_cents: average(of), merchants: shops(of) })).sort((a, b) => b.spent_cents - a.spent_cents),
    merchants: shops(list),
  };
}
function month(s, m) {
  const from = Object.keys(s.plans).filter(k => k <= m).sort().at(-1) ?? null;
  const plan = from ? s.plans[from] : { salary_cents: null, allocations: [], caps: {} };
  const list = s.payments.filter(p => shown(p) && p.occurred_at.startsWith(m)).sort(newest);
  const counted = list.filter(p => derive(p, s).counts);
  const spent = counted.reduce((t, p) => t + value(p), 0);
  const income = list.filter(p => p.kind === "income" && arrived(p)).reduce((t, p) => t + p.eur_cents, 0);
  const allowance = plan.salary_cents === null ? null : plan.salary_cents - plan.allocations.reduce((t, a) => t + a.cents, 0);
  const pockets = [...CATS, null].map(c => {
    const of = counted.filter(p => p.category === c);
    return { category: c, spent_cents: of.reduce((t, p) => t + value(p), 0), cap_cents: c ? plan.caps[c] ?? null : null, count: of.length };
  });
  return {
    month: m, today, plan, plan_from: from, allowance_cents: allowance, spent_cents: spent, income_cents: income, previous_cents: before(s, m), left_cents: allowance === null ? null : allowance - spent + income,
    pockets, payments: list, due: m === today.slice(0, 7) ? dues(s, m) : [], review_count: s.payments.filter(p => derive(p, s) && p.issues.length).length,
    uncounted_cents: list.filter(p => !p.counts && p.issues.length && p.eur_cents !== null).reduce((t, p) => t + p.eur_cents, 0), password: true,
  };
}
const paydays = s => (s.paydays ??= {});
const payrolls = s => (s.payrolls ??= {});
const aside = p => p.parts.reduce((t, x) => t + (x.cents ?? 0), 0);
const left = p => (p.received_cents === null ? null : p.received_cents - aside(p));
const openMoney = (s, id) => s.accounts.find(a => a.id === id && a.money && !a.closed);
/** What a payday or a transfer puts into an account, or takes out of it: [at, account, cents]. */
function moved(s) {
  const out = [];
  for (const [month, d] of Object.entries(paydays(s))) {
    const p = payrolls(s)[month];
    out.push([d.at, d.account_id, Math.max(0, left(p) ?? 0)]);
    for (const x of p.parts) if (x.account_id && x.cents) out.push([d.at, x.account_id, x.cents]);
  }
  for (const t of s.transfers ?? []) if (!t.gone) out.push([t.at, t.from_account_id, -t.cents], [t.at, t.to_account_id, t.cents]);
  return out;
}
/** What the person probably has to write down by now. Days past the end of a month are its last one. */
function dues(s, m) {
  const out = [], day = +today.slice(8), last = new Date(Date.UTC(+m.slice(0, 4), +m.slice(5, 7), 0)).getUTCDate();
  const marked = Object.keys(paydays(s)).sort().at(-1);
  const from = Math.min(last, marked ? +paydays(s)[marked].at.slice(8, 10) - 1 : 20);
  if (!paydays(s)[m] && Object.keys(payrolls(s)).some(k => k < m) && day >= from) out.push({ key: `payday-${m}`, kind: "payday", month: m });
  const billed = s.cards.filter(c => c.type === "credit" && c.by_bill), whose = billed.map(c => c.last4);
  for (const c of billed) {
    const own = s.payments.filter(p => p.card_last4 === c.last4 && derive(p, s).on_bill && p.kind === "purchase");
    // A bill that names none of these cards could be any of theirs.
    const bills = s.payments.filter(p => p.kind === "purchase" && p.category === "credito" && derive(p, s).counts && (p.card_last4 === c.last4 || !whose.includes(p.card_last4))).sort(newest);
    if (bills.some(p => p.occurred_at.startsWith(m))) continue;
    if (bills.length ? day >= Math.min(last, +bills[0].occurred_at.slice(8, 10)) : own.some(p => p.occurred_at.slice(0, 7) < m))
      out.push({ key: `bill-${c.last4}-${m}`, kind: "bill", month: m, last4: c.last4, name: c.name });
  }
  return out.filter(d => !s.dismissed?.has(d.key));
}
function save(s, p, b) {
  const got = b.kind === "payback" || b.kind === "income", of = s.payments.find(x => x.id === b.purchase_id);
  if (b.kind === "payback") {
    if (!of) return "Elige qué compra te están pagando.";
    const others = s.payments.filter(x => x !== p && x.kind === "payback" && x.for_payment === of.id).reduce((t, x) => t + x.eur_cents, 0);
    if (b.eur_cents > of.eur_cents - others) return "Te devuelven más de lo que queda de esa compra. Revisa el importe o elige otra.";
  }
  if (got) b = { ...b, card_last4: null, category: null, mine_cents: null };
  const known = !b.card_last4 || s.cards.some(c => c.last4 === b.card_last4);
  const { remember, purchase_id, ...fields } = b;
  if (b.account_id != null && b.account_id !== p.account_id && !openMoney(s, b.account_id)) {
    return "Elige una cuenta abierta.";
  }
  if (b.card_last4 !== p.card_last4 || !s.payments.includes(p)) cardRoutes.set(p, cardAccount(s, b.card_last4));
  p.for_payment = b.kind === "payback" ? purchase_id : null;
  Object.assign(p, fields, { excluded: known ? null : "untracked_card", issues: b.eur_cents === null ? ["fx"] : [], duplicate_of: null });
  if (remember && b.category && b.merchant) rule(s, b.merchant, b.category);
  derive(p, s);
}
function rule(s, merchant, category) {
  const old = s.rules.find(r => r.merchant.toLowerCase() === merchant.toLowerCase());
  if (old) old.category = category; else s.rules.push({ id: Date.now(), merchant, category });
}

const nowStamp = () => new Intl.DateTimeFormat("sv-SE", { timeZone: "Europe/Madrid", dateStyle: "short", timeStyle: "medium" }).format(new Date()).replace(" ", "T");
function account(s, a) {
  if (a.investment) {
    const { id, name, group, closed, investment: v, value: worth } = a;
    return { id, name, group, closed, value_cents: worth, money: null, investment: { ...v, units: v.price === null ? null : v.units, market_cents: worth - v.start_cents - v.added_cents } };
  }
  const { reading, older } = a.money;
  const after = p => derive(p, s).counts && movementAccount(s, p) === a.id && when(p);
  const when = p => (p.occurred_at.length > 10 ? p.occurred_at > reading.at : p.occurred_at > reading.at.slice(0, 10));
  const paid = s.payments.filter(after), got = s.payments.filter(p => derive(p, s) && p.account_id === a.id && when(p) && (arrived(p)));
  const moves = moved(s).filter(([at, id, cents]) => id === a.id && cents && when({ occurred_at: at }));
  return { id: a.id, name: a.name, group: a.group, closed: a.closed, value_cents: reading.cents - paid.reduce((t, p) => t + (p.kind === "refund" ? -p.eur_cents : p.eur_cents), 0) + got.reduce((t, p) => t + p.eur_cents, 0) + moves.reduce((t, x) => t + x[2], 0),
    money: { estimated: paid.length + got.length + moves.length > 0, reading, can_undo: older.length > 0 }, investment: null };
}
function networth(s, days) {
  const accounts = s.accounts.map(a => account(s, a)).sort((a, b) => a.closed - b.closed);
  const groups = { daily: 0, savings: 0, reserve: 0, bills: 0, emergency: 0, investment: 0 };
  for (const a of accounts) if (!a.closed) groups[a.group] += a.value_cents;
  const total_cents = Object.values(groups).reduce((t, v) => t + v, 0);
  const from = new Date(Date.parse(today) - days * 864e5).toISOString().slice(0, 10);
  const past = s.history.filter(h => h.date > from && h.date < today);
  const history = s.history.length || accounts.length ? [...past, { date: today, total_cents, groups }] : [];
  const aside = s.goals.reduce((t, g) => t + g.saved_cents, 0), short_cents = Math.max(0, aside - Math.max(0, groups.savings)), free_cents = groups.savings - aside + short_cents;
  const transfers = (s.transfers ?? []).filter(t => !t.gone).sort((a, b) => b.at.localeCompare(a.at) || b.id - a.id).slice(0, 20)
    .map(({ id, from_account_id, to_account_id, cents, at }) => ({ id, from_account_id, to_account_id, cents, at }));
  return { today, total_cents, groups, accounts, history, transfers, goals: s.goals, free_cents, short_cents, available_cents: groups.daily + free_cents };
}

// The house keeps balances as plain figures here: noting takes a bill off, changing or removing gives it back.
function homeRoute(h, method, path, body) {
  const now = today.slice(0, 7),
    no = error => [400, { error }];
  let m;
  const move = (b, by) => {
    const p = h.pots.find(x => x.id === b.pot);
    if (p) p.cents -= by;
  };
  if (!path)
    return [
      200,
      {
        today,
        pots: h.pots,
        total_cents: h.pots.reduce((t, p) => t + p.cents, 0),
        items: h.items,
        fixed: h.fixed,
        bills: [...h.bills]
          .sort((a, b) => a.month.localeCompare(b.month))
          .map(({ key, month, cents }) => ({ key, month, cents })),
      },
    ];
  if ((m = path.match(/^\/bills\/(\d{4}-\d\d)\/(\w+)$/))) {
    const [, month, key] = m,
      item = h.items.find(i => i.key === key),
      old = h.bills.find(b => b.key === key && b.month === month);
    if (!item || month > now) return no("Ese recibo no se puede apuntar.");
    if (method === "DELETE") {
      if (old) {
        move(old, -old.cents);
        h.bills.splice(h.bills.indexOf(old), 1);
      }
      return [204];
    }
    if (!(body.cents > 0)) return no("Escribe un importe.");
    if (old) {
      move(old, body.cents - old.cents);
      old.cents = body.cents;
    } else {
      const b = { key, month, cents: body.cents, pot: item.pot_id };
      h.bills.push(b);
      move(b, b.cents);
    }
    return [204];
  }
  const taken = id => h.pots.some(p => p.id !== id && p.name.toLowerCase() === body.name.toLowerCase());
  if (path === "/pots") {
    if (h.pots.length >= 6) return no("Seis cuentas es el máximo.");
    if (taken()) return no("Ya hay una cuenta con ese nombre.");
    const p = { id: Date.now(), name: body.name, monthly_cents: body.monthly_cents, day: body.day, cents: body.cents };
    h.pots.push(p);
    return [201, { id: p.id }];
  }
  if ((m = path.match(/^\/pots\/(\d+)(\/reading)?$/))) {
    const p = h.pots.find(x => x.id === +m[1]);
    if (!p) return [404, { error: "Esa cuenta ya no existe." }];
    if (m[2]) {
      p.cents = body.cents;
      return [204];
    }
    if (method === "DELETE") {
      if (h.items.some(i => i.pot_id === p.id) || h.bills.some(b => b.pot === p.id))
        return [409, { error: "Hay recibos que salen de esta cuenta. Cámbialos antes." }];
      h.pots.splice(h.pots.indexOf(p), 1);
      return [204];
    }
    if (taken(p.id)) return no("Ya hay una cuenta con ese nombre.");
    Object.assign(p, { name: body.name, monthly_cents: body.monthly_cents, day: body.day });
    return [204];
  }
  if (path === "/items") {
    h.items = body;
    h.fixed = h.fixed.filter(f => body.find(i => i.key === f.key).every === 1);
    return [204];
  }
  // The clock here never reaches next month, so nothing notes itself.
  if (path === "/fixed") {
    h.fixed = body;
    return [204];
  }
  return [404, { error: "No existe." }];
}

function route(s, method, url, body) {
  const path = url.pathname.slice(4), q = url.searchParams;
  const find = id => s.payments.find(p => p.id === +id);
  const miss = [404, { error: "Ese pago ya no existe." }];
  let m;
  if (path === "/session") {
    if (method === "DELETE") { s.signed = false; return [204]; }
    if (body.password !== "clave-pruebas") return [401, { error: "Contraseña incorrecta." }];
    s.signed = true; return [204];
  }
  if (!s.signed) return [401, { error: "Entra para continuar." }];
  if ((m = path.match(/^\/month\/(\d{4}-\d{2})$/))) return [200, month(s, m[1])];
  if ((m = path.match(/^\/year\/(\d{4})$/))) return +m[1] < 2000 || +m[1] > +today.slice(0, 4) ? [400, { error: "Año no válido." }] : [200, year(s, +m[1])];
  if (path === "/history") {
    const n = +q.get("months") || 12, now = today.slice(0, 7);
    return [200, Array.from({ length: n }, (_, i) => {
      const mo = month(s, shift(now, i - n + 1));
      return { month: mo.month, allowance_cents: mo.allowance_cents, spent_cents: mo.spent_cents, by_category: Object.fromEntries(mo.pockets.filter(p => p.count).map(p => [p.category ?? "none", p.spent_cents])) };
    })];
  }
  if (path === "/payments" && method === "GET") {
    const text = (q.get("q") ?? "").toLowerCase();
    const all = s.payments.map(p => derive(p, s)).filter(p => shown(p) && (!text || (p.merchant + " " + p.note).toLowerCase().includes(text))
      && (!q.get("month") || p.occurred_at.startsWith(q.get("month"))) && (!q.get("category") || p.category === q.get("category"))
      && (!q.get("flow") || (q.get("flow") === "in" ? ["refund", "payback", "income"].includes(p.kind) : p.kind === "purchase" && p.counts))).sort(newest);
    const at = +q.get("before") || 0, next = all.length > at + 50 ? String(at + 50) : null;
    return [200, { items: all.slice(at, at + 50), next }];
  }
  if (path === "/payments" && method === "POST") {
    const p = payment({ receipts: [{ source: "manual", by: "person", received_at: `${today}T12:00:00`, text: "" }] });
    p.id = Date.now(); const bad = save(s, p, body); if (bad) return [400, { error: bad }]; s.payments.push(p); derive(p, s); return [201, { id: p.id }];
  }
  if ((m = path.match(/^\/payments\/(\d+)$/))) {
    const p = find(m[1]); if (!p) return miss;
    if (method === "GET") return [200, derive(p, s)];
    if (method === "PUT") { const bad = save(s, p, body); return bad ? [400, { error: bad }] : [204]; }
    const gone = q.has("paybacks") ? s.payments.filter(x => x.kind === "payback" && x.for_payment === p.id) : [];
    for (const x of [p, ...gone]) { s.deleted.set(x.id, x); s.payments.splice(s.payments.indexOf(x), 1); }
    return q.has("paybacks") ? [200, { paybacks: gone.map(x => x.id) }] : [204];
  }
  if ((m = path.match(/^\/payments\/(\d+)\/restore$/))) {
    const p = s.deleted.get(+m[1]); if (!p) return miss;
    const ids = (q.get("paybacks") ?? "").split(",").filter(Boolean);
    for (const x of [p, ...ids.map(i => s.deleted.get(+i)).filter(Boolean)]) { s.deleted.delete(x.id); s.payments.push(x); }
    return [204];
  }
  if ((m = path.match(/^\/payments\/(\d+)\/mine$/))) {
    const p = find(m[1]); if (!p) return miss;
    p.excluded = null; p.issues = p.set_aside ?? p.issues; derive(p, s); return [204];
  }
  if (path === "/review") return [200, s.payments.filter(p => derive(p, s).issues.length).sort(newest).map(p => derive(p, s))];
  if ((m = path.match(/^\/payments\/(\d+)\/resolve$/))) {
    const p = find(m[1]); if (!p) return miss;
    if (!p.issues.includes(body.issue)) return [409, { error: "Ya estaba resuelto." }];
    if (body.action === "not_mine") { p.excluded = "person"; p.set_aside = p.issues; p.issues = []; derive(p, s); return [204]; }
    p.issues = p.issues.filter(i => i !== body.issue);
    if (body.issue === "duplicate") { if (body.action === "same") s.payments.splice(s.payments.indexOf(p), 1); p.duplicate_of = null; }
    if (body.issue === "category") { p.category = body.category; if (body.remember && p.merchant) rule(s, p.merchant, body.category); }
    if (body.issue === "amount") Object.assign(p, { amount_cents: body.amount_cents, currency: body.currency, eur_cents: body.eur_cents, issues: body.eur_cents === null ? [...p.issues, "fx"] : p.issues });
    if (body.issue === "fx") p.eur_cents = body.eur_cents;
    if (body.issue === "card") {
      p.card_last4 = body.card_last4 ?? null;
      p.account_id = body.account_id ?? null;
      cardRoutes.set(p, cardAccount(s, p.card_last4));
    }
    if (body.issue === "share") p.mine_cents = body.mine_cents;
    if (body.issue === "purchase") { p.for_payment = body.purchase_id; if (!body.purchase_id) p.kind = "income"; }
    derive(p, s); return [204];
  }
  if ((m = path.match(/^\/plan\/(\d{4}-\d{2})$/))) { s.plans[m[1]] = body; return [204]; }
  if (path === "/networth") return [200, networth(s, +q.get("days") || 90)];
  if (path === "/accounts" && method === "POST") {
    const a = { id: Date.now(), name: body.name, group: body.group, closed: false,
      money: body.group === "investment" ? null : { reading: { cents: body.cents, at: nowStamp(), by: "person" }, older: [] },
      investment: body.group === "investment" ? { quote: body.quote, units: body.units, units_estimated: false, price: null, price_date: null, price_state: "waiting", new_price: null, start_cents: body.cents, added_cents: 0 } : null };
    if (a.investment) a.value = body.cents;
    s.accounts.push(a); return [201, { id: a.id }];
  }
  if ((m = path.match(/^\/accounts\/(\d+)\/movements$/)) && method === "GET") {
    const a = s.accounts.find(x => x.id === +m[1]);
    if (!a) return [404, { error: "Esa cuenta no existe." }];
    const month = q.get("month");
    if (!a.money || !/^\d{4}-(0[1-9]|1[0-2])$/.test(month ?? "")) return [400, { error: "Cuenta o mes no válido." }];
    return [200, s.payments.filter(p => p.occurred_at.startsWith(month + "-") && shown(p) && movementAccount(s, p) === a.id)
      .sort(newest).map(p => derive(p, s))];
  }
  if ((m = path.match(/^\/accounts\/(\d+)(?:\/(reading|units|price|close|reopen))?$/))) {
    const a = s.accounts.find(x => x.id === +m[1]); if (!a) return [404, { error: "Esa cuenta ya no existe." }];
    const does = m[2], v = a.investment;
    if (!does) { a.name = body.name; a.group = body.group; if (v) v.quote = body.quote; return [204]; }
    if (does === "close" || does === "reopen") { a.closed = does === "close"; return [204]; }
    if (does === "reading") {
      if (method === "DELETE") { if (!a.money.older.length) return [409, { error: "Es el único saldo: no se puede deshacer." }]; a.money.reading = a.money.older.pop(); return [204]; }
      a.money.older.push(a.money.reading); a.money.reading = { cents: body.cents, at: nowStamp(), by: "person" }; return [204];
    }
    if (does === "units") {
      if (v.price === null) {
        if (body.reason !== "correction") return [409, { error: "Aún no ha llegado el primer precio." }];
        v.units = body.units; v.units_estimated = false; return [204];
      }
      if (body.reason === "split") {
        // Only the units change; a doubtful price is taken with them.
        if (v.price_state === "check") { v.price = v.new_price; v.price_date = today; v.price_state = "ok"; v.new_price = null; }
        a.value = Math.round(+body.units * +v.price * 100); v.units = body.units; v.units_estimated = false; return [204];
      }
      const next = Math.round(+body.units * +v.price * 100);
      if (body.reason === "trade") v.added_cents += next - a.value; else v.start_cents += next - a.value;
      a.value = next; v.units = body.units; v.units_estimated = false; return [204];
    }
    if (v.price_state !== "check") return [409, { error: "Ese precio ya estaba respondido." }];
    if (body.accept) { v.price = v.new_price; v.price_date = today; a.value = Math.round(+v.units * +v.price * 100); }
    v.price_state = "ok"; v.new_price = null; return [204];
  }
  if (path === "/goals") { const g = { id: Date.now(), ...body }; s.goals.push(g); return [201, { id: g.id }]; }
  if ((m = path.match(/^\/goals\/(\d+)$/))) {
    const i = s.goals.findIndex(g => g.id === +m[1]); if (i < 0) return [404, { error: "Ese objetivo ya no existe." }];
    if (method === "DELETE") s.goals.splice(i, 1); else s.goals[i] = { id: +m[1], ...body };
    return [204];
  }
  if ((m = path.match(/^\/payroll\/(\d{4}-\d\d)\/payday$/))) {
    const month = m[1];
    if (method === "DELETE") { delete paydays(s)[month]; return [204]; }
    const p = payrolls(s)[month], old = paydays(s)[month];
    if (!p) return [409, { error: "Guarda antes la nómina de ese mes." }];
    if (p.received_cents === null) return [409, { error: "Apunta antes lo que has cobrado." }];
    if (left(p) < 0) return [409, { error: "Apartas más de lo que cobras." }];
    if (!openMoney(s, body.account_id)) return [400, { error: "Elige una cuenta de dinero abierta." }];
    if (body.on && body.on > today) return [400, { error: "La fecha no puede ser futura." }];
    paydays(s)[month] = { at: body.on ?? old?.at ?? nowStamp(), account_id: body.account_id };
    return [204];
  }
  if ((m = path.match(/^\/payroll\/(\d{4}-\d\d)$/))) {
    const kept = payrolls(s), month = m[1];
    if (method === "PUT") {
      kept[month] = { received_cents: body.received_cents, parts: body.parts.map(x => ({ ...x, account_id: x.account_id ?? null, until: x.until ?? null })) };
      return [204];
    }
    const months = Object.keys(kept).sort().reverse(), from = months.find(x => x <= month) ?? null, here = from === month;
    const marked = Object.keys(paydays(s)).sort().at(-1);
    return [200, {
      received_cents: here ? kept[from].received_cents : null,
      parts: !from ? [] : here ? kept[from].parts : kept[from].parts.filter(x => !x.until || x.until >= month),
      saved: here, from: here ? null : from, payday: paydays(s)[month] ?? null,
      suggested_account_id: (marked ? openMoney(s, paydays(s)[marked].account_id) : null)?.id ?? s.accounts.find(a => a.group === "daily" && a.money && !a.closed)?.id ?? null,
      months: months.map(x => ({ month: x, received_cents: kept[x].received_cents, left_cents: left(kept[x]), paid: !!paydays(s)[x] })),
    }];
  }
  if (path === "/transfers" && method === "POST") {
    const list = (s.transfers ??= []), old = list.find(t => t.key === body.key);
    if (old) {
      const same = ["from_account_id", "to_account_id", "cents"].every(k => old[k] === body[k]) && old.on === body.on;
      return same ? [201, { id: old.id }] : [409, { error: "Ese traspaso ya existe con otros datos." }];
    }
    if (body.from_account_id === body.to_account_id) return [400, { error: "Elige dos cuentas distintas." }];
    if (!openMoney(s, body.from_account_id) || !openMoney(s, body.to_account_id)) return [400, { error: "Elige cuentas de dinero abiertas." }];
    if (!(body.cents > 0)) return [400, { error: "Escribe un importe." }];
    if (body.on && body.on > today) return [400, { error: "La fecha no puede ser futura." }];
    const t = { id: list.length + 1, ...body, at: body.on ?? nowStamp() };
    list.push(t); return [201, { id: t.id }];
  }
  if ((m = path.match(/^\/transfers\/(\d+)(\/restore)?$/))) {
    const t = s.transfers?.find(x => x.id === +m[1]); if (!t) return [404, { error: "Ese traspaso ya no existe." }];
    t.gone = !m[2]; return [204];
  }
  if ((m = path.match(/^\/due\/([\w-]+)\/dismissed$/))) {
    const gone = (s.dismissed ??= new Set());
    if (method === "DELETE") gone.delete(m[1]); else gone.add(m[1]);
    return [204];
  }
  if (path === "/direct-debits" && method === "GET") return [200, s.debits ?? []];
  if ((m = path.match(/^\/direct-debits(?:\/(\d+))?$/)) && (method === "POST" || method === "PUT")) {
    const list = (s.debits ??= []);
    const old = list.find(d => d.id === +m[1]);
    if (method === "PUT" && !old) return [404, { error: "Esa domiciliación no existe." }];
    if ((body.active || old?.account_id !== body.account_id) && !openMoney(s, body.account_id)) {
      return [400, { error: "Elige una cuenta abierta." }];
    }
    if (old) Object.assign(old, body);
    else list.push({ ...body, id: Date.now() });
    return [204];
  }
  if (path === "/settings") return [200, { cards: s.cards.map((c, i) => ({ ...c, default: s.usual === undefined ? !i : c.last4 === s.usual })), rules: s.rules, password: true }];
  if (path === "/settings/cards") {
    for (const p of s.payments) {
      if (!cardRoutes.has(p)) cardRoutes.set(p, cardAccount(s, p.card_last4));
    }
    if (!body.length) delete s.usual; else if (body.some(c => "default" in c)) s.usual = body.find(c => c.default)?.last4 ?? null;
    s.cards = body.map(c => ({ account_id: s.cards.find(x => x.last4 === c.last4)?.account_id ?? null, by_bill: false, ...c })); return [204]; }
  if (path === "/rules" && method === "PUT") { rule(s, body.merchant, body.category); return [204]; }
  if ((m = path.match(/^\/rules\/(\d+)$/))) { s.rules = s.rules.filter(r => r.id !== +m[1]); return [204]; }
  if (path === "/house" || path.startsWith("/house/")) return homeRoute(s.house, method, path.slice(6), body);
  return [404, { error: "No existe." }];
}

createServer(async (req, res) => {
  const url = new URL(req.url, "http://local");
  res.setHeader("content-security-policy", CSP);
  const name = url.searchParams.get("s") ?? /(?:^|; )s=(\w+)/.exec(req.headers.cookie ?? "")?.[1] ?? byDefault;
  if (url.searchParams.has("s")) { states.delete(name); res.setHeader("set-cookie", `s=${name}; Path=/; SameSite=Strict`); }
  if (url.pathname.startsWith("/api/")) {
    const json = (status, data) => { res.writeHead(status, data ? { "content-type": "application/json" } : {}); res.end(data ? JSON.stringify(data) : undefined); };
    if (name === "error") return json(500, { error: "El servidor no ha podido leer tus datos." });
    if (name === "caducada") return json(403, { error: "Access expired" });
    if (name === "guardar" && req.method !== "GET") return json(500, { error: "No se ha podido guardar. No se ha cambiado nada." });
    let raw = ""; for await (const chunk of req) raw += chunk;
    return json(...route(state(name), req.method, url, raw ? JSON.parse(raw) : undefined));
  }
  const file = normalize(join(dist, url.pathname === "/" ? "index.html" : url.pathname));
  if (!file.startsWith(dist)) return res.writeHead(404).end();
  try {
    const data = await readFile(file);
    res.writeHead(200, { "content-type": TYPES[extname(file)] ?? "application/octet-stream" }).end(data);
  } catch { res.writeHead(404).end(); }
}).listen(port, "127.0.0.1", () => console.log(`http://127.0.0.1:${port}`));
