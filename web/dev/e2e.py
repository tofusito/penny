"""The whole app in a browser against the real server, loaded with tests/demo.py. Made-up data only.
The server runs with APP_DEV=1, APP_TODAY=2026-12-22 and the demo keys; give this script the same APP_TODAY:  python e2e.py http://127.0.0.1:PORT OUT_DIR [shots|shots-light|shots-dark|flows|networth]
Without a part, shots and flows run. Each part needs its own empty server, so they can run at the same time.
"networth" creates its own accounts through the API (also works against dev/server.mjs --scenario vacio).
Cases that need a price (trade, split, doubtful price) are in flows.py, where the price is made up."""
import json, os, pathlib, re, subprocess, sys, urllib.request
from playwright.sync_api import sync_playwright

base, out = sys.argv[1], pathlib.Path(sys.argv[2])
out.mkdir(parents=True, exist_ok=True)
root = pathlib.Path(__file__).resolve().parents[2]
part = sys.argv[3] if len(sys.argv) > 3 else ""
failed, problems, waiting = [], [], {}


def check(name, ok, detail=""):
    print(("ok   " if ok else "FAIL ") + name + ("" if ok else f"  [{detail}]"))
    if not ok:
        failed.append(name)


def get(path):
    return json.load(urllib.request.urlopen(base + "/api" + path, timeout=10))


def euros(c):
    return f"{abs(c) // 100:,}".replace(",", ".") + f",{abs(c) % 100:02} €"


if part != "networth":
    subprocess.run([sys.executable, "-I", str(root / "tests/demo.py"), base], check=True)
NOW = "2026-12"
# The browser lives on the server's day, at the real time. Timers are not touched.
DAY = """(() => { const Real = Date, now = Real.now(), off = Real.parse("%s") - (now - now %% 864e5);
  window.Date = class extends Real { constructor(...a) { a.length ? super(...a) : super(Real.now() + off); } static now() { return Real.now() + off; } }; })()""" % os.environ.get("APP_TODAY")

with sync_playwright() as p:
    browser = p.chromium.launch()

    def new(width=390, theme="light", **kw):
        phone = width < 600
        ctx = browser.new_context(viewport={"width": width, "height": 844 if phone else 900}, device_scale_factor=2 if phone else 1,
                                  is_mobile=phone, has_touch=phone, color_scheme=theme, locale="es-ES", timezone_id="Europe/Madrid", **kw)
        if os.environ.get("APP_TODAY"):
            ctx.add_init_script(DAY)
        page = ctx.new_page()
        page.set_default_timeout(6000)
        waiting[page] = set()
        page.on("request", lambda r: waiting[page].add(r))
        page.on("requestfinished", lambda r: waiting[page].discard(r))
        page.on("requestfailed", lambda r: waiting[page].discard(r))
        page.on("console", lambda m: m.type in ("error", "warning") and problems.append(m.text))
        page.on("pageerror", lambda e: problems.append(str(e)))
        return ctx, page

    def go(page, view):
        page.goto(f"{base}/#/{view}")
        page.reload()
        page.wait_for_load_state("networkidle")
        page.wait_for_timeout(1100)

    def settle(page):
        """Waits until every request is answered and the screen has had time to show it."""
        page.wait_for_timeout(150)
        for _ in range(100):
            if not waiting[page]:
                break
            page.wait_for_timeout(50)
        page.wait_for_timeout(300)

    def shots():
        for width, theme in ((390, "light"), (390, "dark"), (1440, "light"), (1440, "dark")):
            if part.startswith("shots-") and not part.endswith(theme):
                continue
            ctx, page = new(width, theme)
            for view in ("mes", "bolsillos", "bolsillos/ocio", "historial", "ano", "ano/super", "inversiones", "ahorro", "revisar", "nomina", "casa", "ajustes"):
                go(page, view)
                wide = page.evaluate("document.documentElement.scrollWidth - innerWidth")
                check(f"{width} {theme} {view} fits", wide <= 0, wide)
                page.screenshot(path=str(out / f"{view.replace('/', '-')}-{width}-{theme}.png"))
            ctx.close()

        # A short walk for the video, on a calm path.
        ctx, page = new(record_video_dir=str(out / "video"), record_video_size={"width": 390, "height": 844})
        page.goto(base + "/#/mes")
        page.wait_for_timeout(1800)
        page.get_by_role("button", name="Abrir la cartera").click()
        page.wait_for_timeout(1400)
        page.locator(".slip.steel button").first.click(position={"x": 60, "y": 20})
        page.wait_for_timeout(1800)
        page.keyboard.press("Escape")
        page.wait_for_timeout(1200)
        page.get_by_role("link", name="Categorías").click()
        page.wait_for_timeout(1500)
        page.locator(".bubble.c-super").click()
        page.wait_for_timeout(1500)
        page.keyboard.press("Escape")
        page.wait_for_timeout(1000)
        page.get_by_role("button", name="Añadir pago").first.click()
        page.wait_for_timeout(1200)
        for key in "12,5":
            page.locator(".keys button", has_text=key).click()
            page.wait_for_timeout(180)
        page.locator(".strip-cats button", has_text="Casa").click()
        page.locator("dialog input[name=merchant]").fill("Kiosco Prueba")
        page.wait_for_timeout(500)
        page.locator("dialog").get_by_role("button", name="Añadir pago").click()
        page.wait_for_timeout(2600)
        page.locator(".seg").get_by_role("link", name="Año").click()
        page.wait_for_timeout(1800)
        page.locator("a.spend.c-super").click()
        page.wait_for_timeout(1800)
        ctx.close()

    def flows():
        ctx, page = new()
        m = get(f"/month/{NOW}")
        go(page, "mes")
        check("main figure is what the server says", euros(m["spent_cents"]) in page.locator(".hero").inner_text().replace("\xa0", " "), page.locator(".hero").inner_text())
        check("the demo labels the global remainder", m["personal"] is None and f"Te quedan · total {euros(m['left_cents'])}" in " ".join(page.locator(".front-label, .front .amount .sr").all_inner_texts()).replace("\xa0", " "))
        y = get("/year/2026")
        for view, whole in (("ano", y), ("ano/super", next(c for c in y["categories"] if c["category"] == "super"))):
            go(page, view)
            text = page.locator("body").inner_text().replace("\xa0", " ")
            check(f"{view} total and shops", all(euros(x) in text for x in [whole["spent_cents"], *(s["spent_cents"] for s in whole["merchants"][:8])]), text[:300])
        go(page, "bolsillos")
        text = page.locator("main").inner_text().replace("\xa0", " ")
        for pocket in m["pockets"]:
            check(f"pocket {pocket['category']}", euros(pocket["spent_cents"]) in text, pocket)
        go(page, "historial")
        page.get_by_role("button", name="Ver pagos anteriores").click()
        settle(page)
        rows = page.locator(".day .row").count()
        check("history pages forward", rows > 50, rows)
        page.get_by_role("searchbox").fill("museo")
        page.wait_for_timeout(500)
        settle(page)
        shown = page.locator(".day").inner_text()
        check("search shows both currencies", "16,90" in shown and "18,00 USD" in shown, shown)

        # Every question of the queue, answered as a person would.
        go(page, "revisar")
        asked = []
        for _ in range(30):
            if not page.locator("#ask").count():
                break
            ask, before = page.locator("#ask").inner_text(), get("/review")
            asked.append(ask)
            if ask == "¿Es el mismo pago?":
                page.get_by_role("button", name="Es el mismo").click()
            elif ask == "¿Cuánto fue?":
                page.get_by_label("Importe").fill("11,40")
                page.get_by_role("button", name="Guardar importe").click()
            elif ask == "¿Cuánto fue en euros?":
                page.locator("input[name=eur]").fill("112,35")
                page.get_by_role("button", name="Guardar euros").click()
            elif ask == "¿Con qué pagaste?":
                page.get_by_role("button", name=re.compile("Diaria")).click()
            elif ask == "¿Cómo lo apunto?":
                page.locator(".coin", has_text="Compras").click()  # the first card is already chosen
            elif ask.startswith("¿Qué parte"):
                page.locator("input[name=mine]").fill("7,00")
                page.get_by_role("button", name="Guardar mi parte").click()
            else:
                page.get_by_role("button", name="Compras", exact=True).or_(page.locator(".proposal")).first.click()
            settle(page)
            check(f"answered: {ask}", get("/review") != before)
        check("every kind of question", len(set(asked)) >= 6, set(asked))
        check("queue ends", "Todo al día" in page.locator("main").inner_text() and get("/review") == [], len(get("/review")))

        # By hand: add a shared payment, edit it, delete it and take it back.
        before = get(f"/month/{NOW}")["spent_cents"]
        spent = lambda: get(f"/month/{NOW}")["spent_cents"] - before
        go(page, "mes")
        page.get_by_role("button", name="Añadir pago").first.click()
        sheet = page.locator("dialog")
        sheet.locator("input[name=amount]").fill("40,00")
        sheet.get_by_label("Comercio", exact=True).fill("Merienda Inventada")
        sheet.locator(".strip-cats button", has_text="Súper").click()
        sheet.get_by_text("Más detalles").click()
        sheet.locator("input[name=date]").fill("2026-12-22")
        sheet.get_by_label("Es un gasto compartido").check()
        says = lambda: sheet.locator("p[role=status]", has_text="Pagas").inner_text().replace("\xa0", " ")
        check("a shared payment starts at half", says() == "Pagas 20,00 € de 40,00 €", says())
        sheet.locator("input[name=amount]").fill("12,51")
        check("the odd half cent is the person's", says() == "Pagas 6,26 € de 12,51 €", says())
        sheet.get_by_role("button", name="Porcentaje").click()
        sheet.locator("input[name=rate]").fill("101")
        sheet.get_by_role("button", name="Añadir pago").click()
        settle(page)
        check("a percentage over 100 is not saved", "entre 0 y 100" in sheet.inner_text() and spent() == 0, sheet.inner_text())
        sheet.locator("input[name=rate]").fill("25")
        sheet.locator("input[name=amount]").fill("40,00")
        check("the part follows the total", says() == "Pagas 10,00 € de 40,00 €", says())
        sheet.locator("select", has_text="USD").select_option("USD")
        sheet.get_by_role("button", name="Añadir pago").click()
        settle(page)
        check("another currency asks for the euros", "Escribe el importe en euros" in sheet.inner_text() and spent() == 0, sheet.inner_text())
        sheet.locator("input[name=eur]").fill("36,00")
        check("the percentage is of the euros", says() == "Pagas 9,00 € de 36,00 €", says())
        sheet.locator("select", has_text="USD").select_option("EUR")
        sheet.get_by_role("button", name="Porcentaje").scroll_into_view_if_needed()
        page.screenshot(path=str(out / "part.png"))
        check("the part fits", page.evaluate("document.documentElement.scrollWidth - innerWidth") <= 0)
        page.evaluate("() => { const f = document.querySelector('dialog form'); f.requestSubmit(); f.requestSubmit(); }")
        settle(page)
        check("a double tap saves once and only the person's part counts", spent() == 1000, spent())
        row = page.locator(".row", has_text="Merienda Inventada")
        row.click()
        page.get_by_role("button", name="Editar").click()
        settle(page)
        check("a saved part opens in euros", sheet.locator("input[name=mine]").input_value() == "10,00")
        sheet.locator("input[name=mine]").fill("12,00")
        sheet.get_by_role("button", name="Guardar cambios").click()
        settle(page)
        check("edit changes the total", spent() == 1200, spent())
        row.click()
        page.get_by_role("button", name="Borrar").click()
        settle(page)
        check("delete takes it out", spent() == 0, spent())
        page.get_by_role("button", name="Deshacer").click()
        settle(page)
        check("undo brings it back", spent() == 1200, spent())

        # Money that comes in, against the real rules.
        row.click()
        page.get_by_role("button", name="Me pagan su parte").click()
        settle(page)
        sheet.locator("input[name=amount]").fill("35")
        sheet.get_by_label("Quién te paga").fill("Persona Inventada")
        sheet.get_by_role("button", name="Añadir cobro").click()
        settle(page)
        check("a part paid back leaves only the rest", spent() == 500, spent())
        page.get_by_role("button", name="Añadir pago").first.click()
        sheet.get_by_role("button", name="Ha entrado").click()
        sheet.get_by_role("radio", name="Un ingreso").check()
        sheet.locator("input[name=amount]").fill("80")
        sheet.get_by_label("De qué es").fill("Venta Inventada")
        sheet.get_by_role("button", name="Añadir cobro").click()
        settle(page)
        check("a sale is told apart", spent() == 500 and "Han entrado 80,00" in page.inner_text("main").replace("\xa0", " "), page.inner_text("main"))
        go(page, "historial")
        page.get_by_role("button", name="Lo que ha entrado").click()
        settle(page)
        check("the filter reads the same", page.locator(".row", has_text="Venta Inventada").count() == 1 and page.locator(".row", has_text="Persona Inventada").count() == 1 and page.locator(".row", has_text="Merienda").count() == 1, page.locator("main").inner_text())

        # Settings: an earlier month keeps its plan, a new card includes what it had paid.
        old = get("/month/2026-11")["left_cents"]
        left = get(f"/month/{NOW}")["left_cents"]
        go(page, "ajustes")
        page.locator("input[name=salary]").fill("2.380,00")
        page.get_by_role("button", name="Guardar desde diciembre").click()
        settle(page)
        check("new salary moves this month", get(f"/month/{NOW}")["left_cents"] - left == 10000)
        check("and not the one before", get("/month/2026-11")["left_cents"] == old)
        ajena = lambda: get(f"/payments?month={NOW}&q=ajena")["items"]
        check("another person's card is nowhere to be seen", not ajena() and not any("Ajena" in x["merchant"] for x in get("/review") + get(f"/month/{NOW}")["payments"]), ajena())
        page.get_by_role("link", name="Gestionar tarjetas en Ahorro").click()
        page.get_by_role("button", name="Añadir tarjeta").click()
        sheet.get_by_label("Nombre").fill("Nueva")
        sheet.get_by_label("Últimas cuatro cifras").fill("9999")
        sheet.get_by_role("button", name="Guardar tarjeta").click()
        settle(page)
        check("adding the card brings back what was kept, and only that", [(x["excluded"], x["eur_cents"]) for x in ajena()] == [(None, 5600)], ajena())
        ctx.close()

    def networth():
        ctx, page = new()
        sheet = page.locator("dialog")
        worth = lambda: get("/networth?days=90")
        money = lambda c: euros(c) if c >= 0 else "-" + euros(c)
        main = lambda: page.locator("main").inner_text().replace("\xa0", " ")
        button = lambda name: page.get_by_role("button", name=name, exact=True)

        def add(name, group, value, quote=None, held=""):
            what = "Añadir inversión" if quote else "Añadir cuenta"
            button(what).click()
            sheet.get_by_label("Nombre").fill(name)
            if not quote:
                sheet.get_by_label("Para qué es").select_option(group)
            sheet.locator("input[name=cents]").fill(value)
            if quote:
                sheet.locator("input[name=quote]").fill(quote)
                sheet.locator("input[name=units]").fill(held)
            sheet.get_by_role("button", name=what).click()
            settle(page)

        def open_account(name):
            page.locator("button.account", has_text=name).click()

        def account(name):
            return next(a for a in worth()["accounts"] if a["name"] == name)

        go(page, "ahorro")
        check("no accounts says so", "Aún no hay cuentas" in main(), main()[:200])
        add("Banco de prueba", "daily", "1.000,00")
        check("one account and its total", worth()["total_cents"] == 100000 and "1.000,00" in main(), main()[:300])
        check("no months of cover anywhere", "Fondo de emergencia" not in main() and "Cubre" not in main())
        check("one day of history is explained", worth()["history"] and len(worth()["history"]) == 1)

        go(page, "inversiones")
        check("no investments says so", "Aún no hay inversiones" in main())
        add("Fondo de prueba", "investment", "500,00", quote="IE00B4L5Y983", held="4")
        v = account("Fondo de prueba")["investment"]
        check("before the first price, no units and no price", v["units"] is None and v["price"] is None, v)
        check("the wait can take an hour", "hasta una hora" in main())
        open_account("Fondo de prueba")
        button("Cambiar participaciones").click()
        check("only a correction is offered before the first price",
              sheet.locator("input[name=reason]").evaluate_all("e => e.map(x => x.value)") == ["correction"])
        sheet.locator("input[name=units]").fill("5")
        sheet.get_by_role("button", name="Guardar participaciones").click()
        settle(page)
        check("a correction before the first price keeps the value", account("Fondo de prueba")["value_cents"] == 50000 and not sheet.count())

        check("investments keep money accounts out", "Banco de prueba" not in main())
        go(page, "ahorro")
        check("savings keep investments out", "Fondo de prueba" not in main() and "1.000,00" in page.locator(".hero").inner_text(), main()[:300])
        page.get_by_text("Ver todo junto").click()
        check("everything together adds both", euros(worth()["total_cents"]) in main())
        open_account("Banco de prueba")
        button("Poner saldo real").click()
        sheet.locator("input[name=cents]").fill("-25,50")
        sheet.get_by_role("button", name="Guardar saldo").click()
        settle(page)
        check("a negative balance is kept and named", account("Banco de prueba")["value_cents"] == -2550 and "En descubierto" in main())
        button("Deshacer").click()
        settle(page)
        check("the reading can be undone", account("Banco de prueba")["value_cents"] == 100000)

        open_account("Banco de prueba")
        button("Editar").click()
        sheet.get_by_label("Nombre").fill("Banco renombrado")
        sheet.get_by_label("Para qué es").select_option("savings")
        sheet.get_by_role("button", name="Guardar cuenta").click()
        settle(page)
        check("name and group are edited", account("Banco renombrado")["group"] == "savings")

        # Goals and bills against the real server
        check("savings without goals are available", worth()["available_cents"] == 100000 and "1.000,00" in page.locator(".hero").inner_text())
        button("Añadir objetivo").click()
        sheet.get_by_label("Para qué").fill("Viaje de prueba")
        sheet.locator("input[name=saved]").fill("250,00")
        sheet.locator("input[name=target]").fill("600,00")
        sheet.get_by_role("button", name="Añadir objetivo").click()
        settle(page)
        check("a goal leaves the total alone", worth()["available_cents"] == 75000 and worth()["total_cents"] == 150000 and "750,00" in page.locator(".hero").inner_text(), worth())
        page.locator("button.goal").click()
        sheet.get_by_role("button", name="Borrar objetivo").click()
        settle(page)
        check("the goal is gone", worth()["goals"] == [] and worth()["available_cents"] == 100000)
        button("Deshacer").click()
        settle(page)
        check("and comes back", [g["name"] for g in worth()["goals"]] == ["Viaje de prueba"] and "Faltan 350,00" in main())
        for group, title in (("bills", "Donde se cobran las facturas"), ("reserve", "Apartado para facturas")):
            open_account("Banco renombrado")
            button("Editar").click()
            sheet.get_by_label("Para qué es").select_option(group)
            sheet.get_by_role("button", name="Guardar cuenta").click()
            settle(page)
            check(f"an account moved to {group} is no longer available", worth()["groups"][group] == 100000 and worth()["available_cents"] == 0 and title in main() and "no cubre los objetivos" in main(), main()[:400])
        open_account("Banco renombrado")
        button("Editar").click()
        sheet.get_by_label("Para qué es").select_option("savings")
        sheet.get_by_role("button", name="Guardar cuenta").click()
        settle(page)

        total = worth()["total_cents"]
        open_account("Banco renombrado")
        button("Cerrar cuenta").click()
        settle(page)
        check("closing takes it out of the total", worth()["total_cents"] == total - 100000 and "Cuentas cerradas (1)" in main())
        page.get_by_text("Cuentas cerradas (1)").press("Enter")  # the toast may still cover it
        open_account("Banco renombrado")
        button("Reabrir cuenta").click()
        settle(page)
        check("reopening brings it back", worth()["total_cents"] == total)

        go(page, "ajustes")
        page.get_by_role("link", name="Gestionar tarjetas en Ahorro").click()
        button("Añadir tarjeta").click()
        sheet.get_by_label("Nombre").fill("Enlazada")
        sheet.get_by_label("Últimas cuatro cifras").fill("1111")
        sheet.locator("select[name=account]").select_option(label="Banco renombrado")
        sheet.get_by_role("button", name="Guardar tarjeta").click()
        settle(page)
        card = next(c for c in get("/settings")["cards"] if c["last4"] == "1111")
        open_account("Banco renombrado")
        sheet.locator("summary", has_text="Tarjetas").click()
        check("the card is tied to its account", card["account_id"] == account("Banco renombrado")["id"] and "Enlazada" in sheet.inner_text(), card)
        page.keyboard.press("Escape"); settle(page)

        go(page, "ahorro")
        button("Ocultar cifras").click()
        figure = re.compile(r"\d[\d.]*,\d\d")
        for view in ("mes", "ano", "inversiones", "ahorro", "nomina", "casa", "ajustes"):
            go(page, view)
            spoken = page.evaluate("() => document.body.innerText + ' ' + [...document.querySelectorAll('[aria-label],[aria-valuetext]')].map(e => (e.getAttribute('aria-label') || '') + (e.getAttribute('aria-valuetext') || '')).join(' ') + ' ' + [...document.querySelectorAll('.sr')].map(e => e.textContent).join(' ')")
            check(f"hidden on {view}, after a reload", not figure.search(spoken), figure.findall(spoken))
        button("Ocultar cifras").click()
        go(page, "ahorro")
        check("figures come back", figure.search(main()))

        for old_address, title in (("mes", "Tu mes"), ("bolsillos", "Categorías"), ("historial", "Pagos"), ("gastos", "Tu mes"), ("inicio", "Tu mes"), ("patrimonio", "Ahorro")):
            go(page, old_address)
            check(f"address #/{old_address} works", page.locator("h1").inner_text() == title, page.locator("h1").inner_text())

        go(page, "ahorro")
        page.route("**/api/accounts/**", lambda r: r.fulfill(status=500, content_type="application/json", body='{"error":"No se ha podido guardar."}'))
        expected = len(problems)
        open_account("Banco renombrado")
        button("Poner saldo real").click()
        sheet.locator("input[name=cents]").fill("10,00")
        sheet.get_by_role("button", name="Guardar saldo").click()
        settle(page)
        check("a failed save is explained and keeps the form", "No se ha podido guardar" in sheet.inner_text() and sheet.locator("input[name=cents]").input_value() == "10,00")
        del problems[expected:]  # the browser logs the 500 we asked for
        ctx.close()

    if part == "networth":
        networth()
    if part not in ("flows", "networth"):
        shots()
    if part in ("", "flows"):
        flows()
    browser.close()

for x in dict.fromkeys(problems):
    print("console:", x)
print(f"{len(failed)} failed")
sys.exit(1 if failed or problems else 0)
