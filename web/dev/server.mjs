// Local test server: serves dist/ with the production CSP and a made-up /api. Never shipped.
// Scenario per browser: open /?s=vacio | negativo | reparto | largo | error | caducada | clave | normal
import { createServer } from "node:http";
import { readFile } from "node:fs/promises";
import { extname, join, normalize } from "node:path";
import { payment, scenario, shift, today } from "./data.mjs";

const port = +(process.argv[process.argv.indexOf("--port") + 1] || 0) || 4178;
const dist = new URL("../dist/", import.meta.url).pathname;
const CSP = "default-src 'self'; style-src 'self' 'unsafe-inline'; img-src 'self' data:; frame-ancestors 'none'; base-uri 'none'; form-action 'none'";
const TYPES = { ".html": "text/html; charset=utf-8", ".js": "text/javascript", ".css": "text/css", ".svg": "image/svg+xml", ".png": "image/png", ".woff2": "font/woff2", ".webmanifest": "application/manifest+json", ".txt": "text/plain" };
const CATS = ["casa", "comida", "transporte", "ocio", "compras", "salud", "viajes", "otros"];
const states = new Map();
const state = name => states.get(name) ?? states.set(name, { ...scenario(name), deleted: new Map(), signed: name !== "clave" }).get(name);

function derive(p, s) {
  p.counts = (p.kind === "purchase" || p.kind === "refund") && p.eur_cents !== null && !p.excluded && !p.issues.some(i => i !== "category");
  return p;
}
const value = p => (p.kind === "refund" ? -1 : 1) * (p.mine_cents ?? p.eur_cents);
const newest = (a, b) => b.occurred_at.localeCompare(a.occurred_at) || b.id - a.id;
function month(s, m) {
  const from = Object.keys(s.plans).filter(k => k <= m).sort().at(-1) ?? null;
  const plan = from ? s.plans[from] : { salary_cents: null, allocations: [], caps: {} };
  const list = s.payments.filter(p => p.occurred_at.startsWith(m)).sort(newest);
  const counted = list.filter(p => derive(p).counts);
  const spent = counted.reduce((t, p) => t + value(p), 0);
  const allowance = plan.salary_cents === null ? null : plan.salary_cents - plan.allocations.reduce((t, a) => t + a.cents, 0);
  const pockets = [...CATS, null].map(c => {
    const of = counted.filter(p => p.category === c);
    return { category: c, spent_cents: of.reduce((t, p) => t + value(p), 0), cap_cents: c ? plan.caps[c] ?? null : null, count: of.length };
  });
  return {
    month: m, today, plan, plan_from: from, allowance_cents: allowance, spent_cents: spent, left_cents: allowance === null ? null : allowance - spent,
    pockets, payments: list, review_count: s.payments.filter(p => p.issues.length).length,
    uncounted_cents: list.filter(p => !p.counts && p.issues.length && p.eur_cents !== null).reduce((t, p) => t + p.eur_cents, 0), password: true,
  };
}
function save(s, p, b) {
  const known = !b.card_last4 || s.cards.some(c => c.last4 === b.card_last4);
  const { remember, ...fields } = b;
  Object.assign(p, fields, { excluded: known ? null : "untracked_card", issues: b.eur_cents === null ? ["fx"] : [], duplicate_of: null });
  if (remember && b.category && b.merchant) rule(s, b.merchant, b.category);
  return derive(p);
}
function rule(s, merchant, category) {
  const old = s.rules.find(r => r.merchant.toLowerCase() === merchant.toLowerCase());
  if (old) old.category = category; else s.rules.push({ id: Date.now(), merchant, category });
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
  if (path === "/history") {
    const n = +q.get("months") || 12, now = today.slice(0, 7);
    return [200, Array.from({ length: n }, (_, i) => {
      const mo = month(s, shift(now, i - n + 1));
      return { month: mo.month, allowance_cents: mo.allowance_cents, spent_cents: mo.spent_cents, by_category: Object.fromEntries(mo.pockets.filter(p => p.count).map(p => [p.category ?? "none", p.spent_cents])) };
    })];
  }
  if (path === "/payments" && method === "GET") {
    const text = (q.get("q") ?? "").toLowerCase();
    const all = s.payments.map(p => derive(p)).filter(p => (!text || (p.merchant + " " + p.note).toLowerCase().includes(text))
      && (!q.get("month") || p.occurred_at.startsWith(q.get("month"))) && (!q.get("category") || p.category === q.get("category"))).sort(newest);
    const at = +q.get("before") || 0, next = all.length > at + 50 ? String(at + 50) : null;
    return [200, { items: all.slice(at, at + 50), next }];
  }
  if (path === "/payments" && method === "POST") {
    const p = payment({ receipts: [{ source: "manual", by: "person", received_at: `${today}T12:00:00`, text: "" }] });
    p.id = Date.now(); s.payments.push(save(s, p, body)); return [201, { id: p.id }];
  }
  if ((m = path.match(/^\/payments\/(\d+)$/))) {
    const p = find(m[1]); if (!p) return miss;
    if (method === "PUT") { save(s, p, body); return [204]; }
    s.deleted.set(p.id, p); s.payments.splice(s.payments.indexOf(p), 1); return [204];
  }
  if ((m = path.match(/^\/payments\/(\d+)\/restore$/))) {
    const p = s.deleted.get(+m[1]); if (!p) return miss;
    s.deleted.delete(p.id); s.payments.push(p); return [204];
  }
  if (path === "/review") return [200, s.payments.filter(p => p.issues.length).sort(newest).map(p => derive(p))];
  if ((m = path.match(/^\/payments\/(\d+)\/resolve$/))) {
    const p = find(m[1]); if (!p) return miss;
    if (!p.issues.includes(body.issue)) return [409, { error: "Ya estaba resuelto." }];
    if (body.action === "not_mine") { p.excluded = "person"; p.issues = []; derive(p); return [204]; }
    p.issues = p.issues.filter(i => i !== body.issue);
    if (body.issue === "duplicate") { if (body.action === "same") s.payments.splice(s.payments.indexOf(p), 1); p.duplicate_of = null; }
    if (body.issue === "category") { p.category = body.category; if (body.remember && p.merchant) rule(s, p.merchant, body.category); }
    if (body.issue === "amount") Object.assign(p, { amount_cents: body.amount_cents, currency: body.currency, eur_cents: body.eur_cents, issues: body.eur_cents === null ? [...p.issues, "fx"] : p.issues });
    if (body.issue === "fx") p.eur_cents = body.eur_cents;
    if (body.issue === "card") p.card_last4 = body.card_last4;
    if (body.issue === "share") p.mine_cents = body.mine_cents;
    derive(p); return [204];
  }
  if ((m = path.match(/^\/plan\/(\d{4}-\d{2})$/))) { s.plans[m[1]] = body; return [204]; }
  if (path === "/settings") return [200, { cards: s.cards, rules: s.rules, password: true }];
  if (path === "/settings/cards") { s.cards = body; return [204]; }
  if (path === "/rules" && method === "PUT") { rule(s, body.merchant, body.category); return [204]; }
  if ((m = path.match(/^\/rules\/(\d+)$/))) { s.rules = s.rules.filter(r => r.id !== +m[1]); return [204]; }
  return [404, { error: "No existe." }];
}

createServer(async (req, res) => {
  const url = new URL(req.url, "http://local");
  res.setHeader("content-security-policy", CSP);
  const name = url.searchParams.get("s") ?? /(?:^|; )s=(\w+)/.exec(req.headers.cookie ?? "")?.[1] ?? "normal";
  if (url.searchParams.has("s")) { states.delete(name); res.setHeader("set-cookie", `s=${name}; Path=/; SameSite=Strict`); }
  if (url.pathname.startsWith("/api/")) {
    const json = (status, data) => { res.writeHead(status, data ? { "content-type": "application/json" } : {}); res.end(data ? JSON.stringify(data) : undefined); };
    if (name === "error") return json(500, { error: "El servidor no ha podido leer tus datos." });
    if (name === "caducada") return json(403, { error: "Access expired" });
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
