#!/usr/bin/env python3
"""Loads made-up data into an empty test copy, only through the public API.

The copy runs with APP_DEV=1, APP_TODAY=2026-12-22 and the three keys below (or the same variables
in this environment):  demo.py http://127.0.0.1:8080 [/path/to/app.db]

With the database of that same copy (second argument, or APP_DATA), it also writes a few months of net
worth history, older balance readings and invented prices, so that the evolution can be seen. A test copy
never uses the network, so without them the investments stay waiting for their first price.
"""
import datetime, json, os, sqlite3, sys, urllib.request

BASE = sys.argv[1].rstrip("/")
IPHONE = os.environ.get("APP_IPHONE_KEY", "demo-iphone-key-not-a-secret-000000")
FINO = os.environ.get("APP_FINO_KEY", "demo-fino-key-not-a-secret-00000000")
DOT = os.environ.get("APP_DOT_KEY", "demo-dot-key-not-a-secret-000000000")
DB = sys.argv[2] if len(sys.argv) > 2 else os.environ.get("APP_DATA") and os.path.join(os.environ["APP_DATA"], "app.db")
MONTHS = [f"2026-{m:02}" for m in range(7, 13)]
NOW = "2026-12"


def call(method, path, body=None, key=None):
    headers = {"content-type": "application/json"}
    if key:
        headers["authorization"] = "Bearer " + key
    data = None if body is None else json.dumps(body).encode()
    with urllib.request.urlopen(urllib.request.Request(BASE + path, data, headers, method=method), timeout=10) as r:
        text = r.read()
    return json.loads(text) if text else None


def euros(cents):
    return f"{cents // 100},{cents % 100:02} €"


def wallet(day, time, merchant, cents, card="1111", **more):
    call("POST", "/ingest", {"source": "wallet", "merchant": merchant, "amount": euros(cents), "card": card,
                             "occurred_at": f"{day}T{time}:00"} | more, IPHONE)


def notice(day, time, text):
    call("POST", "/ingest", {"source": "notification", "text": text, "occurred_at": f"{day}T{time}:00"}, IPHONE)


def agent(key, source, external_id, **payment):
    args = {"source": source, "external_id": external_id} | payment
    answer = call("POST", "/mcp", {"jsonrpc": "2.0", "id": 1, "method": "tools/call",
                                   "params": {"name": "registrar_pago", "arguments": args}}, key)
    result = answer["result"]
    if result.get("isError"):
        sys.exit(result["content"][0]["text"])
    return json.loads(result["content"][0]["text"])


def manual(day, merchant, cents, category, card=None, mine=None, kind="purchase", note=""):
    return call("POST", "/api/payments", {"occurred_at": day, "merchant": merchant, "kind": kind, "amount_cents": cents,
                "currency": "EUR", "eur_cents": None, "mine_cents": mine, "card_last4": card, "category": category,
                "note": note, "remember": False})["id"]


if call("GET", "/api/payments")["items"]:
    sys.exit("This copy already has payments. Start an empty one.")

# It arrives before any card is set up, so it waits; saving the cards hides it, because it is not one of them.
wallet("2026-12-21", "16:00", "Tienda Ajena", 5600, "9999")
if call("GET", "/api/review")[0]["issues"] != ["card", "category"]:
    sys.exit("Without cards a payment has to wait.")

# Accounts and investments, all invented. The fund's ISIN and the symbols do not exist.
def account(name, group, cents, quote=None, units=None):
    return call("POST", "/api/accounts", {"name": name, "group": group, "cents": cents, "quote": quote, "units": units})["id"]


daily = account("Cuenta diaria", "daily", 231450)
bills = account("Cuenta de recibos", "bills", 84000)
reserve = account("Apartado para recibos", "reserve", 60000)
savings = account("Ahorro", "savings", 612000)
cushion = account("Colchón", "emergency", 540000)
for name, saved, target in (("Viaje inventado", 90000, 150000), ("Bici imaginaria", 20000, None)):
    call("POST", "/api/goals", {"name": name, "saved_cents": saved, "target_cents": target})
fund = account("Fondo Inventado", "investment", 900000, "XX0000000010", "152.5")
share = account("Acción Inventada", "investment", 250000, "INVENTADA.DE", "40")
index = account("Índice Ficticio", "investment", 300000, "FICTICIO.MI", "25")

# Settings: cards (each one comes out of an account), plan (the salary goes up in October) and rules.
call("PUT", "/api/settings/cards", [{"last4": "1111", "name": "Diaria", "type": "debit", "account_id": daily},
                                    {"last4": "2222", "name": "Recibos", "type": "debit", "account_id": bills},
                                    {"last4": "3333", "name": "Crédito", "type": "credit", "account_id": daily}])
for month, salary in (("2026-07", 215000), ("2026-10", 228000)):
    call("PUT", f"/api/plan/{month}", {
        "salary_cents": salary,
        "allocations": [{"name": "Cuenta común", "cents": 75000, "kind": "joint"},
                        {"name": "Ahorro", "cents": 30000, "kind": "savings"}],
        "caps": {"super": 30000, "ocio": 12000, "transporte": 8000, "compras": 15000}})
for merchant, category in (("Mercado Inventado", "super"), ("Cafe Ejemplo", "fuera"), ("Restaurante Ficticio", "ocio"),
                           ("Cine Imaginario", "ocio"), ("Metro Ficticio", "transporte"), ("Gasolinera Inventada", "transporte"),
                           ("Gimnasio Ejemplo", "salud"), ("Farmacia Ficticia", "salud"), ("Luz Imaginaria", "casa"),
                           ("Video Ficticio", "ocio"), ("Tienda Inventada", "compras"), ("Aerolinea Ficticia", "viajes"),
                           ("Museo Inventado", "ocio")):
    call("PUT", "/api/rules", {"merchant": merchant, "category": category})

# Six ordinary months. Days after the 22nd of December are still to come.
for n, month in enumerate(MONTHS):
    def day(d):
        return f"{month}-{d:02}"

    def until(d):
        return month != NOW or d <= 22

    agent(FINO, "other", f"luz-{month}", merchant="Luz Imaginaria", amount=euros(4200 + 370 * n), occurred_at=day(3), card_last4="2222")
    agent(FINO, "subs", f"video-{month}", merchant="Video Ficticio", amount="12,99 €", occurred_at=day(8))
    # The same subscription charge seen by the wallet: one payment.
    wallet(day(8), "04:10", "VIDEO FICTICIO", 1299)
    wallet(day(5), "07:30", "Gimnasio Ejemplo", 3490, "2222")
    for i, d in enumerate((2, 9, 16, 23, 29)):
        if until(d):
            wallet(day(d), "18:45", "Mercado Inventado", 3150 + 410 * ((i + n) % 4))
    for d in (4, 11, 18, 21):
        wallet(day(d), "09:05", "Cafe Ejemplo", 240)
        wallet(day(d), "08:40", "Metro Ficticio", 600 + 50 * n, "3333")
    wallet(day(13), "21:30", "Restaurante Ficticio", 2800 + 300 * n, "3333")
    wallet(day(20), "19:15", "Cine Imaginario", 1800)
    agent(DOT, "email", f"mail-tienda-{month}", merchant="Tienda Inventada", amount=euros(2495 + 900 * n), occurred_at=day(15), card_last4="3333")
    if until(26):
        wallet(day(26), "11:00", "Gasolinera Inventada", 4500, "3333")
    # Paying the card bill and saving move money already counted or still mine.
    if until(27):
        wallet(day(27), "06:00", "Liquidación tarjeta de crédito", 21000 + 1500 * n, "2222")
    wallet(day(1), "06:00", "Traspaso entre cuentas", 30000, "2222")

manual("2026-08-14", "Aerolinea Ficticia", 18600, "viajes", "3333", mine=9300, note="A medias")
manual("2026-09-06", "Mercadillo del barrio", 1500, "compras")
manual("2026-12-12", "Restaurante Ficticio", 8400, "ocio", "1111", mine=2800, note="Cena de tres")
# Another currency with its euros, and an ordinary refund.
agent(DOT, "email", "mail-museo", merchant="Museo Inventado", amount="18,00 USD", eur_cents=1690, occurred_at="2026-12-06", card_last4="3333", category="ocio")
wallet("2026-12-10", "12:20", "Tienda Inventada", -1500, "3333")

# Waiting in «Por revisar», one of each.
wallet("2026-12-19", "14:02", "Papeleria Imaginaria", 3000)                                                      # category
agent(DOT, "email", "mail-pasarela", merchant="Pasarela de Pago Ficticia", amount="30,00 €", occurred_at="2026-12-19", card_last4="1111")  # duplicate
notice("2026-12-18", "17:40", "Compra de importe no disponible en LIBRERIA INVENTADA con tarjeta *1111")           # amount
wallet("2026-12-17", "10:15", "Hotel Imaginario", 0, amount="96,00 GBP")                                          # fx
call("POST", "/ingest", {"merchant": "Kiosco Inventado", "amount": "4,20 €", "occurred_at": "2026-12-16T13:00:00"}, IPHONE)  # card
wallet("2026-12-15", "09:30", "Restaurante Ficticio", -2000)                                                      # share
agent(FINO, "email", "mail-floristeria", merchant="Floristeria Ejemplo", amount="22,50 €", occurred_at="2026-12-20", card_last4="2222", category="compras")  # category with proposal
# Another person's card, once the cards are set up: it leaves nothing.
wallet("2026-12-21", "16:05", "Tienda Ajena", 700, "9999")

# What only time or the price reader could produce, written straight into the test database.
if DB:
    TODAY = datetime.date(2026, 12, 22)
    db = sqlite3.connect(DB, timeout=10)
    with db:
        # Balances read on the 1st: what was paid later with a linked card has come out since.
        for n in (daily, bills):
            db.execute("UPDATE readings SET at='2026-12-01T09:00:00', at_utc=CAST(strftime('%s','2026-12-01T08:00:00Z') AS INTEGER) WHERE account_id=?", (n,))
        # Units and prices are whole millionths. One price is current, one old and one jumped and waits.
        for n, price, day in ((fund, 64_110_000, "2026-12-21"), (share, 71_300_000, "2026-12-11"), (index, 118_400_000, "2026-12-21")):
            db.execute("UPDATE accounts SET price=?, price_date=? WHERE id=?", (price, day, n))
        db.execute("UPDATE accounts SET new_price=?, new_date=? WHERE id=?", (68_900_000, "2026-12-22", index))
    values = {a["id"]: (a["group"], a["value_cents"]) for a in call("GET", "/api/networth")["accounts"]}
    with db:
        for back in range(150, 0, -1):
            day = TODAY - datetime.timedelta(days=back)
            for n, (group, now) in values.items():
                # A steady climb up to today with a small saw-tooth; investments move more.
                swing = (back * 7 % 11 - 5) * (900 if group == "investment" else 250)
                db.execute("INSERT OR REPLACE INTO snapshots VALUES(?,?,?,?)",
                           (day.isoformat(), n, group, now - back * now // 1200 + swing))
    db.close()
    # Today's row follows the values above.
    call("PUT", f"/api/accounts/{daily}", {"name": "Cuenta diaria", "group": "daily", "quote": None})

# The house: two pots read today, so only December's bills come out of them, and a year of bills to compare.
home = call("POST", "/api/house/pots", {"name": "Cuenta de casa", "monthly_cents": 90000, "day": 1, "cents": 124000})["id"]
loan = call("POST", "/api/house/pots", {"name": "Cuenta de la hipoteca", "monthly_cents": 70000, "day": 28, "cents": 71500})["id"]
PAID = {"mortgage": loan, "food": home, "community": home, "power": home, "gas": home, "internet": home, "water": home}
EVERY = {"water": 3, "insurance": 12, "property_tax": 12, "waste": 12}
LAG = {"power": 1, "gas": 1, "water": 1}
call("PUT", "/api/house/items", [{"key": k, "pot_id": PAID.get(k), "every": EVERY.get(k, 1), "lag_months": LAG.get(k, 0)}
                                 for k in ("mortgage", "food", "instalments", "community", "power", "gas", "internet",
                                           "gym", "water", "insurance", "property_tax", "waste")])
for n, month in enumerate(["2025-12"] + [f"2026-{m:02}" for m in range(1, 13)]):
    cold = abs(n % 12 - 6)  # most in winter, least in summer
    bills = {"mortgage": 64000, "food": 31000 + 900 * (n % 4), "community": 5500, "power": 4100 + 420 * cold,
             "gas": 1800 + 900 * cold, "internet": 3900}
    if n % 3 == 0:
        bills["water"] = 5200 + 150 * n
    if month.endswith("-03"):
        bills["insurance"] = 21000
    if month.endswith("-10"):
        bills["property_tax"] = 38000
        bills["waste"] = 9000
    for item, cents in bills.items():
        call("PUT", f"/api/house/bills/{month}/{item}", {"cents": cents})

month = call("GET", f"/api/month/{NOW}")
waiting = sorted({issue for p in call("GET", "/api/review") for issue in p["issues"]})
if waiting != ["amount", "card", "category", "duplicate", "fx", "share"]:
    sys.exit(f"Unexpected review cases: {waiting}")
print(json.dumps({k: month[k] for k in ("month", "spent_cents", "allowance_cents", "left_cents", "uncounted_cents", "review_count")}))
