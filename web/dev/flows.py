"""Keyboard walkthrough and user flows against dev/server.mjs, made-up data only.
Run with the server up: python -I dev/flows.py http://127.0.0.1:PORT [start|questions|review|hidden|rest|received|payroll|cobro|bill|balance|blockers|house|default|consumir|methods|personal-month|month-selection]
The parts can run at the same time, each with its own server."""
import os, re, sys
from playwright.sync_api import sync_playwright

base = sys.argv[1]
failed, problems = [], []

def check(name, ok, detail=""):
    print(("ok   " if ok else "FAIL ") + name + ("" if ok else f"  [{detail}]"))
    if not ok: failed.append(name)

def focused(page):
    return page.evaluate("""() => { const e = document.activeElement; if (!e || e === document.body) return 'BODY';
      return e.tagName + ':' + (e.getAttribute('aria-label') || e.textContent || e.getAttribute('name') || '').trim().slice(0, 40); }""")

def outline(page):
    return page.evaluate("() => { const s = getComputedStyle(document.activeElement); return s.outlineStyle + ' ' + s.outlineWidth; }")

# The browser lives on the server's day, at the real time. Timers are not touched.
DAY = """(() => { const Real = Date, now = Real.now(), off = Real.parse("%s") - (now - now %% 864e5);
  window.Date = class extends Real { constructor(...a) { a.length ? super(...a) : super(Real.now() + off); } static now() { return Real.now() + off; } }; })()""" % os.environ.get("APP_TODAY")

with sync_playwright() as p:
    browser = p.chromium.launch()

    def open_page(path, width=390, expected=False, **kw):
        ctx = browser.new_context(viewport={"width": width, "height": 844}, locale="es-ES", timezone_id="Europe/Madrid", **kw)
        if os.environ.get("APP_TODAY"):
            ctx.add_init_script(DAY)
        page = ctx.new_page(); page.set_default_timeout(5000)
        page.on("console", lambda m: m.type in ("error", "warning") and not (expected and "Failed to load resource" in m.text) and problems.append(f"{path} console: {m.text}"))
        page.on("pageerror", lambda e: problems.append(f"{path} pageerror: {e}"))
        page.requests = []
        page.on("request", lambda r: "/api/" in r.url and page.requests.append(r.method + " " + r.url.split("/api")[1]))
        page.goto(base + path); page.wait_for_load_state("networkidle")
        return ctx, page

    def settle(page): page.wait_for_load_state("networkidle"); page.wait_for_timeout(350)
    def toast(page): return page.locator(".dock").inner_text()

    def balance():
        # The wallet says what the account behind the first debit card holds now, under what is spent or left
        holds = lambda page: page.evaluate("() => fetch('/api/networth?days=1').then(r => r.json()).then(n => n.accounts[0].value_cents)")
        shown = lambda page: page.locator(".front-balance b").inner_text()
        cents = lambda text: int(re.sub(r"[^0-9-]", "", text.replace("\u2212", "-")))
        fits = lambda page: page.evaluate("() => { const f = document.querySelector('.front').getBoundingClientRect(), b = document.querySelector('.front-balance').getBoundingClientRect(); return f.bottom - b.bottom >= 12 }")
        def unpaid(route):
            answer = route.fetch(); m = answer.json(); m.update(allowance_cents=None, left_cents=None); m["plan"].update(salary_cents=None, allocations=[]); route.fulfill(response=answer, json=m)
        for salary in (True, False):
            ctx, page = open_page("/?s=normal#/mes"); d = page.locator("dialog")
            if not salary: page.route("**/api/month/*", unpaid); page.reload(); settle(page)
            said = f"({'with' if salary else 'without'} salary)"
            check(f"the wallet says what the account holds {said}", cents(shown(page)) == holds(page) and "Saldo en Diario" in page.inner_text(".front"), page.inner_text(".front"))
            check(f"it fits in the wallet {said}", fits(page))
            check(f"last month is told once, under the wallet {said}", page.locator("main").inner_text().count("a estas alturas") == 1 and "a estas alturas" not in page.inner_text(".front"))
            was = holds(page)
            page.get_by_role("button", name="Añadir pago").first.click(); settle(page)
            d.locator("input[name=amount]").fill("10,00"); d.get_by_role("button", name="Súper").click(); d.get_by_role("button", name="Añadir pago").click(); settle(page)
            for _ in range(20):
                if cents(shown(page)) != was: break
                page.wait_for_timeout(100)
            check(f"a payment takes it down at once {said}", cents(shown(page)) == holds(page) == was - 1000, (was, shown(page)))
            page.get_by_role("button", name="Mes anterior").click(); settle(page)
            check(f"a past month has no balance {said}", page.locator(".front-balance").count() == 0)
            page.get_by_role("button", name="Mes siguiente").click(); settle(page)
            page.get_by_role("button", name="Ocultar cifras").click(); settle(page)
            check(f"nor when figures are hidden {said}", page.locator(".front-balance").count() == 0)
            ctx.close()
        # The figure counts up from nothing: no row of zeros at first sight
        ctx, page = open_page("/?s=normal#/mes")
        page.add_init_script("new MutationObserver((_, o) => { const e = document.querySelector('.front .reel>span'); if (e) { o.disconnect(); window.first = getComputedStyle(e).opacity } }).observe(document, { childList: true, subtree: true })")
        page.reload(); settle(page); page.wait_for_timeout(1000)
        check("the figure starts unseen and ends whole", page.evaluate("window.first") == "0" and page.evaluate("[...document.querySelectorAll('.front .reel>span, .front .sign')].every(e => getComputedStyle(e).opacity === '1')"), page.evaluate("window.first")); ctx.close()
        ctx, page = open_page("/?s=negativo#/mes")
        check("an overdrawn account says so", "\u2212" in shown(page) and fits(page), shown(page)); ctx.close()
        ctx, page = open_page("/?s=sintarjetas#/mes")
        check("no card, no balance", page.locator(".front-balance").count() == 0); ctx.close()

    def blockers():
        # Ad blockers hide elements by class name: these are generic rules of their public lists
        named = re.compile(r"^(share|social|sponsor|promo|advert|ads?|banner|cookie|newsletter|popup)([-_]|$)")
        ctx, page = open_page("/?s=normal#/mes")
        for view in ("mes", "bolsillos", "bolsillos/super", "historial", "ano", "inversiones", "ahorro", "revisar", "nomina", "casa", "ajustes"):
            page.goto(base + "/#/" + view); page.reload(); settle(page)
            names = page.evaluate("[...new Set([...document.querySelectorAll('[class],[id]')].flatMap(e => [...e.classList, e.id]))]")
            check(f"no name that a blocker hides on {view}", not [n for n in names if named.match(n)], [n for n in names if named.match(n)])
        ctx.close()

    def start():
        # Keyboard: skip link, tab order, sheet focus and return
        for width in (390, 1440):
            ctx, page = open_page("/?s=normal#/mes", width)
            page.keyboard.press("Tab")
            check(f"{width} first Tab is the skip link", "Saltar al contenido" in focused(page), focused(page))
            page.keyboard.press("Enter")
            check(f"{width} skip link lands on the title", focused(page) == "H1:Tu mes", focused(page))
            page.reload(); settle(page)
            seen, weak = [], []
            for _ in range(40):
                page.keyboard.press("Tab"); f = focused(page)
                if f == "BODY": break
                seen.append(f)
                if outline(page).startswith("none"): weak.append(f)
            check(f"{width} every stop has a visible outline", not weak, weak)
            for want in ("Mes anterior", "Añadir pago", "Ver todos los pagos", "Cambiar el reparto"):
                check(f"{width} reachable by Tab: {want}", any(want in s for s in seen), seen)
            add = page.get_by_role("button", name="Añadir pago").first
            add.focus(); page.keyboard.press("Enter"); settle(page)
            check(f"{width} the sheet is named and waits for the amount", focused(page) == "INPUT:amount" and page.get_by_role("dialog", name="Añadir pago").count() == 1, focused(page))
            inside = []
            for _ in range(20):
                page.keyboard.press("Tab")
                inside.append(page.evaluate("() => !!document.activeElement.closest('dialog') || document.activeElement === document.body"))
            check(f"{width} Tab stays in the sheet", all(inside))
            page.keyboard.press("Escape"); settle(page)
            check(f"{width} Escape returns focus to the opener", "Añadir pago" in focused(page) and not page.locator("dialog").count(), focused(page))
            ctx.close()

        # The month by card
        ctx, page = open_page("/?s=normal#/mes"); d = page.locator("dialog")
        faces = page.locator(".slip.steel > button, .slip.white > button, .slip.graphite > button")
        check("one card each, with its finish", [f.locator("xpath=..").get_attribute("class").split()[1] for f in faces.all()] == ["steel", "white", "graphite"])
        check("the wallet holds only the cards", page.locator(".slip").count() == faces.count() == 3, page.locator(".slip").all_inner_texts())
        check("cards fill the wallet", page.evaluate("() => { const w = document.querySelector('.front').clientWidth; return w > 280 && [...document.querySelectorAll('.slip')].every(f => f.offsetWidth > w * .85); }"))
        # A raised or focused card must never hide the ones in front of it
        seen = "() => [...document.querySelectorAll('.slip')].every(f => { const r = f.getBoundingClientRect(); return document.elementFromPoint(r.x + 70, r.y + 16)?.closest('.slip') === f; })"
        hidden = []
        check("closed, only the wallet can be reached", page.evaluate("document.querySelector('.slips').inert"))
        page.get_by_role("button", name="Abrir la cartera").click(); page.wait_for_timeout(700)
        check("the wallet opens and can be closed", page.locator(".front-btn").get_attribute("aria-label") == "Cerrar la cartera")
        if not page.evaluate(seen): hidden.append("open")
        for i in range(faces.count()):
            faces.nth(i).focus(); page.wait_for_timeout(300)
            if not page.evaluate(seen): hidden.append(f"focus {i}")
            faces.nth(i).hover(position={"x": 60, "y": 20}); page.wait_for_timeout(300)
            if not page.evaluate(seen): hidden.append(f"hover {i}")
        page.mouse.move(0, 0)
        check("no card hides the next one", not hidden, hidden)
        m = page.evaluate("async () => { const s = await (await fetch('/api/settings')).json(), t = new Date().toLocaleDateString('sv', { timeZone: 'Europe/Madrid' }).slice(0, 7); return { cards: s.cards, m: await (await fetch('/api/month/' + t)).json() }; }")
        figure = lambda t: int(re.sub(r"[^0-9-]", "", t.replace("\u2212", "-")))
        own = [p for p in m["m"]["payments"] if p["counts"] and not p["card_last4"]]
        value = lambda p: (-1 if p["kind"] == "refund" else 1) * (p["eur_cents"] if p["mine_cents"] is None else p["mine_cents"])
        shown = sum(figure(t) for t in faces.locator(".slip-money").all_inner_texts())
        check("cards plus the rest add up to the month", shown + sum(map(value, own)) == m["m"]["spent_cents"], f'{shown} {m["m"]["spent_cents"]}')
        faces.first.focus(); page.keyboard.press("Enter"); settle(page)
        check("a card opens its payments", d.locator(".row").count() > 0 and all("Tarjeta 1111" in t for t in d.locator(".row .meta:first-of-type").all_inner_texts() if "Tarjeta" in t))
        page.keyboard.press("Escape"); settle(page)
        check("Escape returns to the card", "Diario" in focused(page), focused(page))
        faces.first.click(position={"x": 60, "y": 20}); settle(page); d.locator(".row").first.click(); settle(page)
        check("a payment opens from the card", d.last.get_by_role("button", name="Editar").count() == 1)
        page.keyboard.press("Escape"); settle(page)
        check("and closing it leaves the card open", d.count() == 1 and d.locator(".row").count() > 0, d.count())
        ctx.close()

        # Add, validate, double submit, edit, delete, undo
        ctx, page = open_page("/?s=normal#/mes")
        page.get_by_role("button", name="Añadir pago").first.click(); settle(page)
        sheet = page.locator("dialog")
        sheet.get_by_role("button", name="Añadir pago").click()
        check("the first card is already chosen", sheet.locator("select[name=card]").input_value() == "1111")
        check("empty amount explains itself", "Escribe el importe" in sheet.inner_text())
        sheet.locator("input[name=amount]").fill("12,50"); sheet.get_by_label("Comercio", exact=True).fill("Kiosco Prueba")
        # two submits in the same tick: a second Enter after the answer would reach the opener again, which is a new action
        page.evaluate("() => { const f = document.querySelector('dialog form'); f.requestSubmit(); f.requestSubmit(); }"); settle(page)
        check("sheet closes after saving", page.locator("dialog").count() == 0)
        # up to 5 s: on a busy machine the animation ends later
        for _ in range(50):
            if page.locator(".slip").count() == 3: break
            page.wait_for_timeout(100)
        check("the paper does not stay in the wallet", page.locator(".slip").count() == 3, page.locator(".slip").all_inner_texts())
        check("double submit sends one POST", page.requests.count("POST /payments") == 1, page.requests)
        check("add says it happened", "Pago añadido" in toast(page), toast(page))
        check("new payment is listed", page.locator(".row", has_text="Kiosco Prueba").count() == 1)
        page.locator(".row", has_text="Kiosco Prueba").click(); page.get_by_role("button", name="Editar").click(); settle(page)
        sheet.get_by_label("Comercio", exact=True).fill("Kiosco Editado"); sheet.get_by_role("button", name="Guardar cambios").click(); settle(page)
        check("edit is saved", page.locator(".row", has_text="Kiosco Editado").count() == 1)
        page.locator(".row", has_text="Kiosco Editado").click(); page.get_by_role("button", name="Borrar").click(); settle(page)
        check("delete removes it", page.locator(".row", has_text="Kiosco Editado").count() == 0)
        check("focus after delete is not lost", focused(page) != "BODY", focused(page))
        page.get_by_role("button", name="Deshacer").focus(); page.wait_for_timeout(9500)
        check("toast stays while focused", page.get_by_role("button", name="Deshacer").count() == 1)
        page.keyboard.press("Enter"); settle(page)
        check("undo restores it", page.locator(".row", has_text="Kiosco Editado").count() == 1)
        check("focus after undo is not lost", focused(page) != "BODY", focused(page))
        # Month navigation and pockets by keyboard
        page.get_by_role("button", name="Mes anterior").click(); settle(page)
        check("previous month loads", "Noviembre" in page.locator(".months").inner_text())
        page.get_by_role("button", name="Mes siguiente").click(); settle(page)
        page.locator(".tab-mes").focus(); page.keyboard.press("Enter"); settle(page)
        page.get_by_role("link", name="Categorías").focus(); page.keyboard.press("Enter"); settle(page)
        check("new view focuses its title", focused(page) == "H1:Categorías", focused(page))
        page.locator("a.bubble.c-super").focus(); page.keyboard.press("Enter"); settle(page)
        check("pocket opens by keyboard", "bolsillos/super" in page.url and focused(page).startswith("H2:Súper"), focused(page))
        page.keyboard.press("Escape"); settle(page)
        check("Escape goes back to its bubble", page.url.endswith("#/bolsillos") and "Súper" in focused(page), focused(page))
        page.locator("a.bubble.c-super").click(); settle(page)
        check("pocket opens by click", "bolsillos/super" in page.url)
        page.go_back(); settle(page)
        check("the phone's back button closes it", page.url.endswith("#/bolsillos") and not page.locator("dialog").count(), page.url)
        page.goto(base + "/#/bolsillos/super"); page.reload(); settle(page); page.get_by_role("button", name="Cerrar").first.click(); settle(page)
        check("opened from a link, it closes onto the categories", page.url.endswith("#/bolsillos") and not page.locator("dialog").count() and page.locator("h1").inner_text() == "Categorías", (page.url, page.locator("h1").inner_text()))
        ctx.close()

    def questions():
        # Every kind of review question
        ctx, page = open_page("/?s=normal#/revisar")
        answered, kinds = 0, []
        for _ in range(12):
            if not page.locator("#ask").count(): break
            ask = page.locator("#ask").inner_text(); kinds.append(ask); case = page.locator(".case")
            if ask == "¿Es el mismo pago?": case.get_by_role("button", name="Es el mismo").click()
            elif ask == "¿Cuánto fue?":
                case.get_by_label("Importe").fill("9,90"); case.get_by_role("button", name="Guardar importe").click()
            elif ask == "¿Cuánto fue en euros?":
                case.get_by_label(re.compile("Lo que te cobraron")).fill("11,40"); case.get_by_role("button", name="Guardar euros").click()
            elif ask == "¿Con qué pagaste?": case.get_by_role("button", name=re.compile("1111")).click()
            elif ask == "¿Qué parte de la devolución es tuya?": case.get_by_role("button", name="Toda es mía").click()
            else:
                (case.locator(".proposal") if case.locator(".proposal").count() else case.locator(".pick").first).click()
            settle(page); answered += 1
            if page.locator("#ask").count(): check(f"focus moves to the next question after {ask}", focused(page).startswith("H2:¿"), focused(page))
        check("queue ends in 'Todo al día'", "Todo al día" in page.inner_text("main"), kinds)
        check("all six kinds were asked", len(set(kinds)) == 6, set(kinds))
        ctx.close()
        ctx, page = open_page("/?s=normal#/revisar")
        held = []
        page.route("**/api/review", lambda r: held.append(r))
        page.get_by_role("button", name="No es mío, no lo cuentes").click(); page.wait_for_timeout(500)
        page.get_by_role("button", name="No es mío").click(force=True); page.wait_for_timeout(200)
        check("an answered card stays shut until it changes", len(held) == 1 and sum("/resolve" in r for r in page.requests) == 1, page.requests)
        held.pop().continue_(); page.wait_for_timeout(100); page.unroute("**/api/review"); settle(page)
        before, name = page.locator(".bar-left .meta").inner_text(), page.locator(".case-top b").inner_text()
        page.get_by_role("button", name="No es mío").click(); settle(page)
        check("'No es mío' removes the case", page.locator(".bar-left .meta").inner_text() != before)
        check("and says so", name in page.inner_text(".last") and "no es tuyo" in page.inner_text(".last"), page.inner_text(".last"))
        page.get_by_role("button", name="Sí es mío").click(); settle(page)
        check("'Sí es mío' brings it back to the front", page.locator(".bar-left .meta").inner_text() == before and page.locator(".case-top b").inner_text() == name and page.locator(".last").count() == 0)
        ctx.close()

        # Bubbles: the size follows the money, the ring its cap, and the empty ones wait folded
        ctx, page = open_page("/?s=normal#/bolsillos")
        month = page.evaluate("() => { const d = new Intl.DateTimeFormat('sv-SE', { timeZone: 'Europe/Madrid' }).format(new Date()).slice(0, 7); return fetch('/api/month/' + d).then(r => r.json()) }")
        spent = sorted((p for p in month["pockets"] if p["count"]), key=lambda p: -p["spent_cents"])
        seen = page.evaluate("() => [...document.querySelectorAll('.bubble')].map(b => ({ id: b.hash.split('/').pop(), w: b.offsetWidth, ring: b.querySelectorAll('.bubble-ring circle').length, part: parseFloat(b.querySelector('.bubble-ring circle + circle')?.getAttribute('stroke-dasharray')) }))")
        check("a bubble for each category with spend, biggest first", {b["id"] for b in seen} == {p["category"] or "sin" for p in spent} and [b["w"] for b in seen] == sorted((b["w"] for b in seen), reverse=True) and seen[0]["w"] > seen[-1]["w"], seen)
        rings = {p["category"]: min(100, 100 * p["spent_cents"] / p["cap_cents"]) for p in spent if p["cap_cents"]}
        check("the ring is the part of the cap used", len(rings) > 2 and {b["id"]: round(b["part"], 3) for b in seen if b["ring"]} == {k: round(v, 3) for k, v in rings.items()}, (seen, rings))
        page.locator(".unused summary").focus(); page.keyboard.press("Enter")
        check("the rest are listed below", page.locator(".unused a:visible").count() == 21 - len([p for p in spent if p["category"]]))
        page.locator(".unused a", has_text="Mascota").focus(); page.keyboard.press("Enter"); settle(page)
        check("an empty one opens too", focused(page).startswith("H2:Mascota") and "Sin pagos en" in page.locator("dialog").inner_text(), focused(page))
        page.goto(base + "/?s=normal#/bolsillos"); settle(page); page.get_by_role("button", name="Ocultar cifras").click(); settle(page)
        leak = page.evaluate("() => ({ sizes: new Set([...document.querySelectorAll('.bubbles li')].map(e => e.style.width)).size, rings: document.querySelectorAll('.bubble-ring').length, ids: [...document.querySelectorAll('.bubble')].map(b => b.hash.split('/').pop()), text: document.querySelector('main').innerText })")
        order = [p["category"] or "sin" for p in month["pockets"] if p["count"]]
        check("hidden amounts do not show in sizes, rings or order", leak["sizes"] == 1 and leak["rings"] == 0 and leak["ids"] == order and not re.search(r"\d+,\d\d", leak["text"]), leak)
        ctx.close()
        # Past its cap: said in words, marked, and never more than a full ring
        ctx, page = open_page("/?s=largo#/bolsillos")
        check("what passes its cap is said in words", "Súper pasa del tope de" in " ".join(page.inner_text(".over-note").split()) and page.locator(".bubble.c-super .flag").count() == 1 and page.locator(".over-note a").count() == page.locator(".flag").count(), page.inner_text("main")[:300])
        check("and its ring is full, not more", page.locator(".bubble.c-super .bubble-ring circle + circle").get_attribute("stroke-dasharray") == "100 100")
        check("every category fits as a bubble", page.locator(".bubble").count() >= 19, page.locator(".bubble").count())
        ctx.close()
        # More refunds than spend: a ring with nothing in it, not a full one
        ctx, page = open_page("/?s=devuelto#/bolsillos")
        check("a refund fills no ring", page.locator(".bubble.c-compras .bubble-ring circle").count() == 1 and page.locator(".flag").count() == 0, page.inner_html(".bubbles"))
        ctx.close()
        # All twenty can be chosen, the most used first
        ctx, page = open_page("/?s=juntos#/revisar")
        use = page.evaluate("() => fetch('/api/year/' + new Date().getFullYear()).then(r => r.json())")["categories"]
        count = {c["category"]: c["count"] for c in use if c["category"]}
        ids = lambda sel: page.evaluate("s => [...document.querySelectorAll(s + ' .coin')].map(e => e.className.split('c-').pop())", sel)
        front = ids(".coins:not(.small)")
        page.get_by_role("button", name=re.compile("^Ver las otras")).focus(); page.keyboard.press("Enter"); page.wait_for_timeout(200)
        back = ids(".coins.small")
        check("all 21 categories appear once, including meals and drinks", {"tomar", "fuera"} <= set(front + back) and len(set(front + back)) == 21 == len(front + back), front + back)
        check("the most used come first", min(count.get(c, 0) for c in front[:6]) >= max(count.get(c, 0) for c in back), (front, back, count))
        small = page.evaluate("[...document.querySelectorAll('.coin')].filter(e => e.offsetWidth < 44 || e.offsetHeight < 44).length")
        check("all easy to hit", small == 0, small)
        ctx.close()

    def review_and_setup():
        # Card and pocket on one screen, with what that shop had last time
        def review(name="juntos"):
            ctx, page = open_page(f"/?s={name}#/revisar", expected=True); page.posts = []
            page.on("request", lambda r: r.method in ("POST", "PUT", "DELETE") and page.posts.append((r.method, r.url.split("/api")[1], r.post_data_json if r.post_data else None)))
            return ctx, page, page.locator(".case")
        def bodies(page): return [b for _, u, b in page.posts if u.endswith("/resolve")]
        def pocket(c, n):  # the less used ones wait one tap away
            coin = c.locator(".coin", has_text=n)
            if not coin.count(): c.get_by_role("button", name=re.compile("^Ver las otras")).click()
            return coin
        ctx, page, case = review()
        check("card and pocket are asked together", page.locator("#ask").inner_text() == "¿Cómo lo apunto?")
        check("the default card is chosen, the last one and the usual pocket marked", "1111" in case.locator(".pay[aria-pressed=true]").inner_text() and "Última vez" in case.locator(".pay", has_text="Virtual").inner_text() and "Última vez" in pocket(case, "Súper").inner_text(), case.inner_text())
        check("the rest is listed, folded", page.locator(".waiting .row").count() == 5 and page.get_by_role("button", name="Ver los 7").count() == 1, page.inner_text(".waiting"))
        case.locator(".pay", has_text="Virtual").click(); check("another card can be chosen", page.posts == [] and "2222" in case.locator(".pay[aria-pressed=true]").inner_text())
        pocket(case, "Súper").click(); settle(page)
        check("one tap saves card, then pocket", bodies(page) == [{"issue": "card", "card_last4": "2222"}, {"issue": "category", "category": "super", "remember": False}], page.posts)
        check("what was stored stays in sight", "21,35 € en Súper, con Virtual" in page.inner_text(".last").replace("\xa0", " "), page.inner_text(".last"))
        always = page.get_by_role("button", name="Siempre Mercado del Puente en Súper")
        always.click(); settle(page)
        check("'Siempre así' makes the rule", page.posts[-1] == ("PUT", "/rules", {"merchant": "Mercado del Puente", "category": "super"}) and always.get_attribute("aria-pressed") == "true", page.posts[-1])
        always.click(); settle(page)
        check("and a second tap takes it back", page.posts[-1][0] == "DELETE" and always.get_attribute("aria-pressed") == "false", page.posts[-1])
        page.get_by_role("button", name="Cambiar", exact=True).click(); settle(page)
        page.locator("dialog select[name=category]").select_option("casa"); page.get_by_role("button", name="Guardar cambios").click(); settle(page)
        check("'Cambiar' corrects it and the strip follows", "en Casa" in page.inner_text(".last"), page.inner_text(".last"))
        # A shop without history: the first card is chosen and one tap is enough
        chosen = case.locator(".pay[aria-pressed=true]")
        check("no history: the first card, without a hint", case.locator(".usual").count() == 0 and case.locator(".pay").count() == 4 and chosen.count() == 1 and "1111" in chosen.inner_text(), case.inner_text())
        pocket(case, "Ocio").click(); settle(page)
        check("one tap saves both", bodies(page)[-2:] == [{"issue": "card", "card_last4": "1111"}, {"issue": "category", "category": "ocio", "remember": False}], page.posts)
        page.locator(".waiting .row").nth(2).click(); settle(page)
        check("another one can go first", "Tienda Tres" in case.inner_text() and focused(page).startswith("H2:¿"), case.inner_text())
        ctx.close()
        # The pocket fails after the card was stored: the retry sends only the pocket
        ctx, page, case = review(); lost = []
        def drop(r):
            if r.request.post_data_json.get("issue") == "category" and not lost: lost.append(1); return r.abort()
            r.continue_()
        page.route("**/resolve", drop)
        pocket(case, "Súper").click(); settle(page)
        check("a half save is told and the card is locked", "No hay conexión" in case.inner_text() and case.locator(".pay[aria-disabled=true]").count() == 4, case.inner_text())
        pocket(case, "Otros").click(); settle(page)
        check("the retry sends only the pocket", [b["issue"] for b in bodies(page)] == ["card", "category", "category"] and "en Otros, con Diario" in page.inner_text(".last"), page.posts)
        ctx.close()
        # The same half save, but then it turns out not to be ours
        ctx, page, case = review(); lost.clear(); page.route("**/resolve", drop)
        pocket(case, "Súper").click(); settle(page)
        page.get_by_role("button", name="No es mío, no lo cuentes").click(); settle(page)
        check("'No es mío' still works after a half save", bodies(page)[-1] == {"issue": "category", "action": "not_mine"} and "Ya estaba" not in toast(page) and page.locator(".last").get_by_role("button", name="Sí es mío").count() == 1, page.posts)
        ctx.close()
        # Renamed or moved to another month from the strip, it is still there
        ctx, page, case = review()
        pocket(case, "Súper").click(); settle(page)
        for field, value in (("merchant", "Nombre Nuevo"), ("date", "2026-10-05")):
            page.locator(".last").get_by_role("button", name="Cambiar", exact=True).click(); settle(page)
            page.locator(f"dialog input[name={field}]").fill(value); page.get_by_role("button", name="Guardar cambios").click(); settle(page)
            check(f"the strip survives a new {field}", "Nombre Nuevo" in page.locator(".deck").inner_text() and page.locator(".last").get_by_role("button", name="Cambiar", exact=True).count() == 1, page.inner_text("main"))
        ctx.close()
        # Bank names without spaces, one question after another, on small phones
        for width in (320, 360, 390):
            ctx, page = open_page("/?s=apretado#/revisar", width)
            wide = lambda: page.evaluate("document.documentElement.scrollWidth") > width
            bad = ["start"] if wide() else []
            for i in range(page.locator(".waiting .row").count()):
                page.locator(".waiting .row").nth(i).click(); settle(page)
                if wide(): bad.append(page.inner_text("#ask"))
            check(f"a name without spaces fits at {width}", not bad, bad)
            ctx.close()
        # Answered from another device meanwhile: nothing is overwritten
        ctx, page, case = review()
        page.evaluate("fetch('/api/review').then(r => r.json()).then(l => fetch(`/api/payments/${l[0].id}/resolve`, { method: 'POST', headers: { 'content-type': 'application/json' }, body: JSON.stringify({ issue: 'card', card_last4: '3333' }) }))"); settle(page)
        page.posts.clear(); pocket(case, "Súper").click(); settle(page)
        check("another device's answer wins", [b["issue"] for b in bodies(page)] == ["card"] and page.locator("#ask").inner_text() == "¿En qué categoría va?" and "Ya estaba" in toast(page), page.posts)
        ctx.close()

        # Without cards, what arrives waits and the way out is to add them
        ctx, page = open_page("/?s=sintarjetas#/revisar"); case = page.locator(".case")
        check("the ending it came with is shown", "acabada en 1111" in case.inner_text(), case.inner_text())
        check("no way out without card when there was one", case.get_by_role("button", name="Fue en efectivo").count() == 0)
        case.get_by_role("link", name="Añadir mis tarjetas").click(); settle(page)
        check("adding cards leads to savings", "#/ahorro/tarjetas" in page.url and page.get_by_role("button", name="Añadir tarjeta").is_visible(), page.url)
        page.goto(base + "/#/revisar"); settle(page)
        page.locator(".waiting .row").first.click(); settle(page)
        case.get_by_role("button", name="Fue en efectivo").click(); settle(page)
        check("a payment can still have no card", page.locator(".bar-left .meta").inner_text() == "Queda uno", page.inner_text("main"))
        ctx.close()

        # Another person's card shows nowhere, and more refunds than purchases read as money back
        ctx, page = open_page("/?s=normal#/historial")
        check("another person's card is not in the list", "El Recodo" not in page.inner_text("main") and "no seguida" not in page.inner_text("main"))
        page.goto(base + "/?s=devuelto#/ano"); settle(page)
        card = page.locator(".front").inner_text().replace("\xa0", " ")
        check("a year of refunds says money back", "Te han devuelto" in card and "-" not in card.split("€")[0] and "−" not in card.split("€")[0], card)
        ctx.close()

        # Setup from nothing, then settings
        ctx, page = open_page("/?s=vacio#/mes")
        text = page.inner_text("main")
        check("without a salary the month still shows what is spent", "Llevas gastado" in text and "de tu paga" not in text, text[:200])
        check("and nothing asks for one", "nómina" not in text.lower().replace("tu nómina\nreparte lo que cobras cada mes", ""))
        page.goto(base + "/#/ajustes"); settle(page)
        check("settings offer caps, not a salary budget", page.locator("input[name=salary]").count() == 0)
        page.get_by_text("Elegir los topes").click(); page.get_by_label("Súper", exact=True).fill("250"); page.get_by_role("button", name=re.compile("Guardar desde")).click(); settle(page)
        page.reload(); settle(page); page.get_by_text("Elegir los topes").click()
        check("caps are saved without a salary", page.get_by_label("Súper", exact=True).input_value() == "250,00")
        page.goto(base + "/#/ajustes"); settle(page)
        page.get_by_role("link", name="Gestionar tarjetas en Ahorro").click()
        page.get_by_role("button", name="Añadir tarjeta").click(); d = page.locator("dialog")
        d.get_by_label("Nombre").fill("Pruebas"); d.get_by_label("Últimas cuatro cifras").fill("12"); d.get_by_role("button", name="Guardar tarjeta").click()
        check("short card ending is refused", d.locator("input[name=last4]:invalid").count() == 1 or "cuatro últimas cifras" in d.inner_text())
        d.get_by_label("Últimas cuatro cifras").fill("2222"); d.get_by_role("button", name="Guardar tarjeta").click(); settle(page)
        row = page.locator("button.item", has_text="Pruebas")
        check("card is added", row.is_visible())
        check("the first card added is the default", "Por defecto" in row.inner_text())
        row.click(); d.get_by_label("Tarjeta caducada").check()
        d.get_by_role("button", name="Guardar tarjeta").click(); settle(page)
        check("focus stays after archiving a card", focused(page) != "BODY", focused(page))
        check("card leaves the active list", not row.is_visible())
        page.locator("summary", has_text="Tarjetas caducadas").click()
        row.click(); d.get_by_label("Tarjeta caducada").uncheck()
        d.get_by_role("button", name="Guardar tarjeta").click(); settle(page)
        check("card can be restored", row.is_visible() and "Tarjetas caducadas" not in page.inner_text("main"))
        page.goto(base + "/#/ajustes"); settle(page)
        page.get_by_role("button", name="Añadir regla").click(); d.get_by_label("Comercio", exact=True).fill("Kiosco Prueba"); d.get_by_role("button", name="Guardar regla").click(); settle(page)
        check("rule is added", page.get_by_role("button", name="Quitar la regla de Kiosco Prueba").count() == 1)
        page.get_by_role("button", name="Quitar la regla de Kiosco Prueba").click(); settle(page)
        page.get_by_role("button", name="Deshacer").click(); settle(page)
        check("rule removal can be undone", page.get_by_role("button", name="Quitar la regla de Kiosco Prueba").count() == 1)
        ctx.close()

    def payroll():
        # One payroll per month: it saves itself, the next one starts from the last, and nothing else moves
        dates = "(n => { const d = new Date(); return new Date(Date.UTC(d.getFullYear(), d.getMonth() + n, 1)).toISOString().slice(0, 7) })"
        names = "enero febrero marzo abril mayo junio julio agosto septiembre octubre noviembre diciembre".split()
        put = "([m, b]) => fetch('/api/payroll/' + m, { method: 'PUT', headers: { 'content-type': 'application/json' }, body: JSON.stringify(b) }).then(r => r.status)"
        for width in (390, 1280):
            ctx, page = open_page("/?s=normal#/nomina", width=width, expected=True); page.wait_for_timeout(700)
            now, later, past = [page.evaluate(f"{dates}({n})") for n in (0, 1, -1)]; month, coming, gone = [names[int(m[5:]) - 1] for m in (now, later, past)]
            front = lambda: " ".join(page.locator(".front").inner_text().split()).replace("\xa0", " ")
            others = lambda: page.evaluate(f"async () => JSON.stringify(await Promise.all(['/month/' + {dates}(0), '/networth?days=1', '/payments', '/review'].map(p => fetch('/api' + p).then(r => r.json()))), (k, v) => k === 'due' ? undefined : v)")  # a saved month may bring the payday notice
            saved = lambda m=now: page.evaluate("m => fetch('/api/payroll/' + m).then(r => r.json())", m)
            held = lambda m=now: [saved(m)["received_cents"]] + [(x["name"], x["cents"]) for x in saved(m)["parts"]]
            left = lambda: " ".join(page.locator("output.sr").inner_text().split())
            status = lambda: page.locator(".payslip [role=status]").inner_text()
            row = lambda n: page.locator(".pay-parts li").nth(n); name = lambda n: row(n).locator("input").nth(0); amount = lambda n: row(n).locator("input").nth(1)
            pay = page.get_by_label("Cobrado, en euros"); before = others()
            check(f"it starts empty at {width}", page.locator(".pay-parts li").count() == 1 and pay.input_value() == "" and "Escribe lo que has cobrado" in front() and status() == "Aún sin guardar", front())
            page.wait_for_timeout(700); check("looking saves nothing", saved()["months"] == [], saved())
            pay.fill("2.000,00"); check("nothing set aside: all of it", left() == "Para tus gastos: 2.000,00 €", left())
            name(0).fill("Piso inventado"); amount(0).fill("700,50"); pay.fill("20"); check("half an amount is not a shortfall", "Te faltan" not in front() and left() == "", front())
            pay.fill("20"); amount(0).focus(); check("once written it is", "Te faltan: 680,50 €" in left(), left()); pay.fill("2.000,00"); check("it is worked out at once", "1.299,50 €" in left() and "Apartas 700,50 €" in front(), (left(), front()))
            amount(0).fill("700,"); check("a comma on its way is not an error", "1.300,00 €" in left(), left())
            page.wait_for_timeout(800); amount(0).fill("7x"); check("what cannot be read says so and is not saved", "no se entiende" in front() and status() == "Sin guardar" and left() == "", front())
            page.wait_for_timeout(800); check("and what was saved stays", held()[1] == ("Piso inventado", 70000), held())
            amount(0).fill("700,50"); page.get_by_role("button", name="Añadir apartado").click(); page.wait_for_timeout(100)
            page.keyboard.type("Viaje inventado"); page.keyboard.press("Tab"); page.keyboard.type("1500")
            check("below zero it says it plainly", "Te faltan: 200,50 €" in left() and "Apartas más de lo que cobras" in front(), (left(), front()))
            page.wait_for_timeout(900); settle(page)
            check("it saves itself and says so", held() == [200000, ("Piso inventado", 70050), ("Viaje inventado", 150000)] and status() == "Guardado", (held(), status()))
            amount(1).fill("300"); page.goto(base + "/#/mes"); settle(page)
            check("leaving at once keeps the last figure", held()[2][1] == 30000, held())
            check("the month still shows what it showed", others() == before)
            page.goto(base + "/#/nomina"); page.reload(); settle(page); page.wait_for_timeout(1500)
            check("and it is there on coming back", "999,50 €" in left() and amount(1).input_value() == "300,00", left())
            # The next month
            kept = saved(); page.get_by_role("button", name="Mes siguiente").click(); settle(page)
            check("the next month brings the parts, not the pay", pay.input_value() == "" and [name(0).input_value(), amount(1).input_value()] == ["Piso inventado", "300,00"] and f"Los mismos que en {month}" in page.inner_text("main") and f"Nómina de {coming}" in page.inner_text("main"), page.inner_text("main"))
            check("a proposal is not saved", not saved(later)["saved"] and status() == "Aún sin guardar", status())
            page.get_by_role("button", name=re.compile(f"^Igual que en {month}")).click(); amount(0).fill("800"); page.wait_for_timeout(900); settle(page)
            check("it is saved on its own", held(later) == [200000, ("Piso inventado", 80000), ("Viaje inventado", 30000)], held(later))
            check("the one before does not change", saved()["parts"] == kept["parts"] and saved()["received_cents"] == kept["received_cents"], held())
            check("both are listed", page.locator(".pay-months .row").count() == 2, page.locator(".pay-months").count())
            page.locator(".pay-months .row").nth(1).click(); settle(page)
            check("going back shows it as it was left", amount(0).input_value() == "700,50" and pay.input_value() == "2.000,00" and page.evaluate("location.hash") == "#/nomina/" + now, amount(0).input_value())
            # What another device saved
            page.evaluate(put, [now, {"received_cents": 100000, "parts": [{"name": "Piso inventado", "cents": 70050}, {"name": "Viaje inventado", "cents": 30000}]}])
            page.evaluate("() => document.dispatchEvent(new Event('visibilitychange'))"); settle(page)
            check("what another device saved shows on return", "Te faltan: 0,50 €" in left(), left())
            page.get_by_role("button", name="Quitar Viaje inventado").click(); check("without it, more is left", "299,50 €" in left() and focused(page).startswith("BUTTON:Añadir apartado"), (left(), focused(page)))
            page.get_by_role("button", name="Deshacer").click(); settle(page)
            check("removing can be undone", page.locator(".pay-parts li").count() == 2 and held()[2][1] == 30000, held())
            # A save that fails
            fail = lambda r: r.fulfill(status=500, body="{}") if r.request.method == "PUT" else r.continue_()
            page.route("**/api/payroll/*", fail); amount(1).fill("100"); page.wait_for_timeout(900)
            check("a failed save says so and keeps what was written", page.locator("main").get_by_role("alert").count() == 1 and amount(1).input_value() == "100" and status() == "Sin guardar", status())
            page.goto(base + "/#/mes"); settle(page); page.goto(base + "/#/nomina"); settle(page)
            check("also after leaving and coming back", amount(1).input_value() in ("100", "100,00") and status() == "Sin guardar", (amount(1).input_value(), status()))
            page.unroute("**/api/payroll/*"); page.locator("main").get_by_role("button", name="Reintentar").click(); settle(page)
            check("trying again saves it", held()[2][1] == 10000 and status() == "Guardado", (held(), status()))
            page.route("**/api/payroll/*", fail); amount(1).fill("120"); page.goto(base + "/#/mes"); settle(page)
            check("a save that fails after leaving is told", f"No se ha guardado la nómina de {month}" in toast(page), toast(page))
            page.unroute("**/api/payroll/*"); page.locator(".dock").get_by_role("button", name="Reintentar").click(); settle(page)
            check("and can be tried from there", held()[2][1] == 12000, held())
            # A past month is only corrected on purpose
            page.evaluate(put, [past, {"received_cents": 90000, "parts": [{"name": "Piso inventado", "cents": 50000}]}])
            page.goto(base + "/#/nomina/" + past); page.reload(); settle(page)
            check("a past month is read only", pay.get_attribute("readonly") is not None and page.get_by_role("button", name="Añadir apartado").count() == 0)
            page.get_by_role("button", name=f"Corregir {gone}").click(); amount(0).fill("400"); page.wait_for_timeout(900); settle(page)
            check("correcting it changes that one only", held(past)[1][1] == 40000 and held()[1][1] == 70050, (held(past), held()))
            check("payments and balances are as they were", others() == before)
            check(f"it fits at {width}", page.evaluate("document.documentElement.scrollWidth <= innerWidth"))
            page.get_by_role("button", name="Ocultar cifras").click(); settle(page)
            check("hidden figures hide it", page.locator(".payslip, .pay-parts, output.sr").count() == 0 or left() == "", page.inner_text("main"))
            check("in every place", not re.search(r"\d+,\d\d", page.inner_text("body")), page.inner_text("main"))
            ctx.close()
        # The deal: one flight that leaves nothing behind, cut short by a scroll, and none with reduced motion
        for motion in ("no-preference", "reduce"):
            ctx, page = open_page("/?s=normal#/mes", reduced_motion=motion)
            now = page.evaluate(f"{dates}(0)"); page.evaluate(put, [now, {"received_cents": 100000, "parts": [{"name": "Piso inventado", "cents": 40000}]}])
            page.evaluate("window.flew = 0; new MutationObserver(l => l.forEach(m => m.addedNodes.forEach(n => { if (n.className === 'dealing') window.flew++ }))).observe(document.body, { childList: true, subtree: true })")
            page.evaluate("location.hash = '#/nomina'"); settle(page); page.wait_for_timeout(1700)
            whole = lambda: page.locator(".dealing").count() == 0 and "600,00" in page.locator(".front .sr, .front").first.inner_text().replace("\xa0", " ") and not page.evaluate("document.documentElement.classList.contains('paying')")
            check(f"the pay is dealt on opening ({motion})", (page.evaluate("window.flew") == 1) == (motion == "no-preference") and whole(), page.evaluate("window.flew"))
            page.get_by_label("Cobrado, en euros").fill("1100"); page.keyboard.press("Enter"); page.wait_for_timeout(200); page.evaluate("scrollTo(0, 200)"); page.wait_for_timeout(150)
            check(f"a scroll ends it at once ({motion})", page.locator(".dealing").count() == 0 and "700,00" in page.locator("output.sr").inner_text() and not page.evaluate("document.documentElement.classList.contains('paying')"))
            ctx.close()

    def hidden():
        # Nor what the figures would say: past a cap, overspent, refunded, overdrawn or which is bigger
        for name in ("largo", "negativo", "reparto", "devuelto", "corto", "normal"):
            ctx, page = open_page(f"/?s={name}#/mes")
            page.get_by_role("button", name="Ocultar cifras").click(); settle(page)
            for view in ("mes", "bolsillos", "bolsillos/super", "bolsillos/compras", "ano", "ano/compras", "inversiones", "ahorro", "nomina"):
                page.goto(base + "/#/" + view); page.reload(); settle(page)
                marks = page.evaluate("[...document.querySelectorAll('main .spend-bar, .over, .is-over, .flag, .over-note, .below, .seam span')].map(e => e.className)")
                said = re.findall(r"(?i)pasa del tope|te has pasado|supera tu nómina|te han devuelto|en descubierto|al mes\b|conseguido|faltan|no cubre", page.evaluate("document.querySelector('main').textContent"))
                check(f"hidden, nothing told on {view} ({name})", not marks and not said, (marks, said))
                slips = page.locator(".slip").all_inner_texts()
                check(f"hidden, nothing on what the wallet holds on {view} ({name})", not re.search(r"\d+,\d\d|-|\u2212", " ".join(slips)), slips)
                if view in ("mes", "bolsillos", "ano"):
                    ids = page.evaluate("[...document.querySelectorAll('.spend, .bubble')].map(e => e.hash.split('/').pop())")
                    fixed = "casa super fuera tomar transporte moto suscripciones ocio compras ropa tecnologia salud deporte cuidado regalos formacion mascota seguros viajes credito otros sin".split()
                    check(f"hidden, fixed order on {view} ({name})", ids == sorted(ids, key=fixed.index), ids)
            ctx.close()

    def default():
        # The default card is chosen in Settings, and it is there when writing a payment down and in review
        ctx, page = open_page("/?s=normal#/ajustes"); d = page.locator("dialog"); usual = page.locator("#s-cards ~ label select")
        def new():
            page.goto(base + "/#/mes"); settle(page); page.get_by_role("button", name="Añadir pago").first.click(); settle(page)
            v = d.locator("select[name=card]"); seen = v.is_visible(), v.input_value(); page.keyboard.press("Escape"); settle(page); return seen
        def asked():
            page.goto(base + "/#/revisar"); settle(page); page.locator(".waiting .row", has_text="Farmacia Olmo").or_(page.locator(".case", has_text="Farmacia Olmo")).first.click(); settle(page)
            return page.locator(".case .proposal").inner_text()
        check("until chosen, the first card", usual.input_value() == "1111")
        usual.select_option("2222"); settle(page)
        check("the choice is told and marked", "Virtual, por defecto" in toast(page) and usual.input_value() == "2222", toast(page))
        check("a new payment has it in sight", new() == (True, "2222"))
        check("review has it ready", "Virtual" in asked() and page.locator(".case .pay").count() == 3, page.inner_text(".case"))
        page.goto(base + "/#/ahorro/tarjetas"); settle(page)
        page.get_by_role("button", name="Añadir tarjeta").click()
        d.get_by_label("Nombre").fill("Nueva")
        d.get_by_label("Usarla por defecto").check(); d.get_by_label("Últimas cuatro cifras").fill("4444"); d.get_by_role("button", name="Guardar tarjeta").click(); settle(page)
        page.goto(base + "/#/ajustes"); settle(page)
        check("the card form sets the default", usual.input_value() == "4444", usual.input_value())
        usual.select_option(""); settle(page)
        check("none is cash", "Efectivo por defecto" in toast(page) and usual.input_value() == "")
        page.get_by_role("button", name="Deshacer").click(); settle(page); check("the choice can be undone", usual.input_value() == "4444")
        usual.select_option(""); settle(page); page.reload(); settle(page); check("cash is kept", usual.input_value() == "")
        check("a new payment is cash", new() == (True, ""))
        check("review offers cash first", "Efectivo" in asked(), page.inner_text(".case"))
        page.locator(".case .proposal").click(); settle(page)
        check("one tap saves it as cash", "en efectivo" in page.inner_text(".last"), page.inner_text(".last"))
        ctx.close()

    def bill():
        # A credit card may count by its monthly bill: its purchases are seen under it and add nothing
        spent = lambda page: page.evaluate("() => { const d = new Intl.DateTimeFormat('sv-SE', { timeZone: 'Europe/Madrid' }).format(new Date()).slice(0, 7); return fetch('/api/month/' + d).then(r => r.json()).then(m => m.spent_cents) }")
        ctx, page = open_page("/?s=normal#/ajustes"); d = page.locator("dialog"); was = spent(page)
        page.get_by_role("link", name="Gestionar tarjetas en Ahorro").click()
        page.locator("button.account", has_text="Banco del día a día").click()
        d.locator("summary", has_text="Tarjetas").click()
        d.locator("button.item", has_text="Viajes").click()
        form = page.locator("dialog").last
        form.get_by_label("Tipo").select_option("bill"); form.get_by_role("button", name="Guardar tarjeta").click(); settle(page)
        check("account shows billing mode", "Crédito por recibo" in d.inner_text())
        page.keyboard.press("Escape"); settle(page)
        now = spent(page); check("its purchases stop adding", now < was, (was, now))
        page.goto(base + "/#/mes"); settle(page)
        page.get_by_role("button", name="Añadir pago").first.click(); settle(page)
        d.get_by_role("button", name="Pago de crédito").click(); d.locator("input[name=amount]").fill("312,50"); d.get_by_role("button", name="Añadir pago").click(); settle(page)
        check("the bill adds, once", spent(page) == now + 31250, spent(page))
        page.goto(base + "/#/historial"); settle(page)
        check("the bill needs no shop name", page.locator(".row", has_text="Pago de crédito").count() >= 1)
        row = page.locator(".row", has_text="Trenes del Valle").first
        check("a purchase says why it does not add", "va en el pago de crédito" in row.inner_text(), row.inner_text())
        ctx.close()
        ctx, page = open_page("/?s=recibo#/mes"); slip = page.locator(".slip", has_text="3333").first.inner_text()
        check("the card still adds up what it paid", "72,05" in slip, slip)
        ctx.close()

    def received():
        # A part paid back, from the + button: the purchase counts less, in its month and its category
        month = lambda page: page.evaluate("() => { const d = new Intl.DateTimeFormat('sv-SE', { timeZone: 'Europe/Madrid' }).format(new Date()).slice(0, 7); return fetch('/api/month/' + d).then(r => r.json()) }")
        num = lambda c: f"{c // 100:,}".replace(",", ".") + f",{c % 100:02}"
        ctx, page = open_page("/?s=normal#/mes", expected=True); sheet = page.locator("dialog")
        check("nothing came in, nothing is said", "Han entrado" not in page.inner_text("main"))
        def start(kind):
            page.get_by_role("button", name="Añadir pago").first.click(); settle(page)
            sheet.get_by_role("button", name="Ha entrado").click(); sheet.get_by_role("radio", name=kind).check(); settle(page)
        was = month(page)
        page.get_by_role("button", name="Añadir pago").first.click(); settle(page)
        sheet.get_by_role("button", name="Ha entrado").click(); sheet.get_by_role("button", name="Añadir cobro").click()
        check("it asks what came in", "Elige qué es lo que ha entrado" in sheet.inner_text(), sheet.inner_text())
        sheet.get_by_role("radio", name="Me pagan su parte").check(); sheet.locator("input[name=amount]").fill("20"); sheet.get_by_role("button", name="Añadir cobro").click()
        check("a part needs its purchase", "Elige qué compra" in sheet.locator(".form-error").inner_text())
        check("only purchases with room are offered", sheet.locator(".finder .row").count() > 0 and "Café Lorenzo" not in sheet.locator(".finder").inner_text(), sheet.locator(".finder").inner_text())
        sheet.get_by_label("Buscar la compra").fill("Trenes"); page.wait_for_timeout(400); settle(page)
        sheet.locator(".finder .row", has_text="Trenes del Valle").first.click()
        sheet.get_by_label("Quién te paga").fill("Persona Inventada"); sheet.get_by_label("¿En qué cuenta ha entrado?").select_option("1")
        sheet.get_by_role("button", name="Añadir cobro").click(); settle(page)
        m = month(page)
        check("the purchase counts 20 € less", was["spent_cents"] - m["spent_cents"] == 2000 and m["income_cents"] == 0, (was["spent_cents"], m["spent_cents"]))
        check("and says so", "Cobro añadido" in toast(page) and page.locator(".row", has_text="Persona Inventada").locator(".plus").count() == 1, toast(page))
        page.goto(base + "/#/ahorro"); settle(page)
        check("the account grows", page.evaluate("fetch('/api/networth?days=1').then(r => r.json()).then(n => n.accounts.find(a => a.id === 1).money.estimated)"))
        page.goto(base + "/#/historial"); settle(page)
        row = page.locator(".row", has_text=re.compile("^Trenes del Valle")).first
        check("the purchase shows what it counts", "Te cuenta 42,80" in row.inner_text().replace("\xa0", " "), row.inner_text()); row.click(); settle(page)
        sheet.get_by_role("button", name="Me pagan su parte").click(); settle(page)
        check("from the purchase it comes chosen", sheet.locator(".chosen").count() == 1 and sheet.locator(".chosen").inner_text().startswith("Trenes del Valle") and sheet.locator("h2").inner_text() == "Añadir cobro")
        sheet.locator("input[name=amount]").fill("50"); sheet.get_by_role("button", name="Añadir cobro").click(); settle(page)
        check("never more than what is left", "más de lo que queda" in sheet.inner_text()); page.keyboard.press("Escape"); settle(page)

        # Editing the purchase, their part is added to it: the purchase stays
        row.click(); sheet.get_by_role("button", name="Editar").click(); settle(page)
        sheet.get_by_role("button", name="Ha entrado").click(); sheet.get_by_role("radio", name="Me pagan su parte").click(); settle(page)
        check("their part never replaces the purchase", sheet.locator("h2").inner_text() == "Añadir cobro" and sheet.locator(".chosen").inner_text().startswith("Trenes del Valle"), sheet.inner_text())
        page.keyboard.press("Escape"); settle(page)

        # Deleting a purchase that was paid back asks about that money, and undoing brings back both
        was = month(page); paid = page.locator(".row", has_text="Persona Inventada")
        def delete(how):
            row.click(); sheet.get_by_role("button", name="Borrar").click(); settle(page)
            sheet.get_by_role("button", name=how).click(); settle(page)
        row.click(); sheet.get_by_role("button", name="Borrar").click(); settle(page)
        check("it says what was paid back", "Te han pagado 20,00" in sheet.inner_text().replace("\xa0", " "), sheet.inner_text())
        sheet.get_by_role("button", name="Cancelar").click(); page.keyboard.press("Escape"); settle(page)
        check("nothing goes until it is answered", month(page) == was)
        delete("Borrar compra y cobro")
        check("both go", paid.count() == 0 and was["spent_cents"] - month(page)["spent_cents"] == 4280 and month(page)["review_count"] == was["review_count"], toast(page))
        page.get_by_role("button", name="Deshacer").click(); settle(page)
        check("and both come back", paid.count() == 1 and month(page)["spent_cents"] == was["spent_cents"])
        delete("Solo la compra")
        check("or the money waits for another purchase", "queda por revisar" in toast(page) and month(page)["review_count"] == was["review_count"] + 1, toast(page))
        page.get_by_role("button", name="Deshacer").click(); settle(page)
        check("until the purchase returns", month(page)["review_count"] == was["review_count"])

        # A sale: apart from the spending, and it adds to what is left
        page.goto(base + "/#/mes"); settle(page); was = month(page); start("Un ingreso")
        check("no card nor category for income", sheet.locator("select[name=card], select[name=category]").count() == 0)
        sheet.locator("input[name=amount]").fill("80"); sheet.get_by_label("De qué es").fill("Venta de prueba"); sheet.get_by_role("button", name="Añadir cobro").click(); settle(page)
        m = month(page)
        check("a sale leaves the spending alone", m["spent_cents"] == was["spent_cents"] and m["left_cents"] == was["left_cents"] + 8000 and "Han entrado 80,00" in page.inner_text("main").replace("\xa0", " "), page.inner_text("main"))
        page.goto(base + "/#/historial"); settle(page); page.get_by_role("button", name="Lo que ha entrado").click(); settle(page)
        check("the filter shows only money in", page.locator(".row").count() == page.locator(".row .plus").count() == 3, page.inner_text("main"))
        page.locator(".row", has_text="Venta de prueba").click(); sheet.get_by_role("button", name="Editar").click(); settle(page)
        check("it is edited as money in", sheet.get_by_role("radio", name="Un ingreso").is_checked() and sheet.locator("h2").inner_text() == "Editar cobro")
        sheet.get_by_role("button", name="Ha salido").click(); sheet.get_by_role("button", name="Guardar cambios").click(); settle(page)
        check("and can turn out to be a purchase", page.locator(".row", has_text="Venta de prueba").count() == 0 and month(page)["income_cents"] == 0)

        # A refund, as before
        page.goto(base + "/#/mes"); settle(page); was = month(page); start("Me devuelven una compra")
        sheet.locator("input[name=amount]").fill("5"); sheet.get_by_label("Comercio", exact=True).fill("Zapatería Lis"); sheet.locator("select[name=category]").select_option("ropa")
        sheet.get_by_role("button", name="Añadir cobro").click(); settle(page)
        check("a refund lowers its category", was["spent_cents"] - month(page)["spent_cents"] == 500)
        ctx.close()

        # What arrives without saying of which purchase waits in the review
        ctx, page = open_page("/?s=cobros#/revisar"); case = page.locator(".case")
        check("it asks which purchase", page.locator("#ask").inner_text() == "¿De qué compra es este dinero?", page.locator("#ask").inner_text())
        n = page.locator(".bar-left .meta").inner_text(); was = month(page)
        case.locator(".row", has_text="Cena en La Terraza").click(); settle(page)
        check("one tap answers it", page.locator(".bar-left .meta").inner_text() != n and was["spent_cents"] - month(page)["spent_cents"] == 1200 and "Te pagan 12,00" in page.locator(".last").inner_text().replace("\xa0", " "), page.inner_text("main"))
        ctx.close()
        ctx, page = open_page("/?s=cobros#/revisar"); was = month(page)
        page.get_by_role("button", name="No es de ninguna").click(); settle(page)
        check("or it becomes income", month(page)["income_cents"] == was["income_cents"] + 1200 and "Han entrado 12,00" in page.locator(".last").inner_text().replace("\xa0", " "), page.locator(".last").inner_text())
        page.get_by_role("button", name="Ocultar cifras").click(); settle(page)
        for view in ("mes", "historial", "revisar"):
            page.goto(base + "/#/" + view); page.reload(); settle(page)
            check(f"hidden money in on {view}", not re.search(r"\d+,\d\d", page.inner_text("main")), re.findall(r".*\d+,\d\d.*", page.inner_text("main")))
        ctx.close()

    def rest():
        # Payments: search, month filter, older pages
        ctx, page = open_page("/?s=largo#/historial")
        n = page.locator(".row").count()
        page.get_by_role("button", name="Ver pagos anteriores").click(); settle(page)
        check("older payments are appended", page.locator(".row").count() > n, (n, page.locator(".row").count()))
        page.get_by_placeholder("Buscar comercio o nota").fill("zzzz"); page.wait_for_timeout(400); settle(page)
        check("search with no match says so", "Nada coincide" in page.inner_text("main"))
        page.get_by_role("button", name="Quitar filtros").click(); settle(page)
        check("filters can be cleared", page.locator(".row").count() > 0)
        page.get_by_role("combobox", name="Mes", exact=True).select_option(index=2); settle(page)
        check("a month can be picked", page.locator(".row").count() > 0 and any("month=" in r for r in page.requests), page.requests[-1:])
        ctx.close()

        # Year: from the whole to a category, a month and a shop, and back
        ctx, page = open_page("/?s=normal#/ano")
        data = page.evaluate("() => fetch('/api/year/' + new Date().getFullYear()).then(r => r.json())")
        num = lambda c: f"{c // 100:,}".replace(",", ".") + f",{c % 100:02}"
        text = page.inner_text("main")
        check("year shows the total and every category", num(data["spent_cents"]) in page.locator(".front .amount .sr").first.inner_text() and all(num(c["spent_cents"]) in text for c in data["categories"]))
        check("twelve places, only months with data open", page.locator(".strip").count() == 12 and page.locator("button.strip").count() == len(data["months"]))
        page.locator("a.spend.c-super").focus(); page.keyboard.press("Enter"); settle(page)
        food = next(c for c in data["categories"] if c["category"] == "super")
        check("a category opens on its own", focused(page).startswith("H2:Súper") and num(food["spent_cents"]) in page.locator("dialog").inner_text(), focused(page))
        page.locator("dialog button.slot").first.click(); settle(page)
        check("its month opens that pocket", "bolsillos/super" in page.url and "Enero" in page.locator(".months").inner_text(), page.url)
        page.go_back(); settle(page)
        check("back returns to the category", "ano/super" in page.url and page.get_by_role("dialog", name="Súper").count() == 1)
        page.keyboard.press("Escape"); settle(page)
        check("closing it returns to the year", page.url.endswith("#/ano") and not page.locator("dialog").count() and focused(page) != "BODY", (page.url, focused(page)))
        page.get_by_role("link", name=re.compile("Mercado del Puente")).click(); settle(page)
        check("a shop opens its payments", page.get_by_role("searchbox").input_value() == "Mercado del Puente" and all("Mercado del Puente" in t for t in page.locator(".row").all_inner_texts()))
        page.locator(".tab-mes").click(); settle(page); page.locator(".seg").get_by_role("link", name="Año").click(); settle(page)
        page.get_by_role("button", name="Año anterior").click(); settle(page)
        check("the year before loads", str(data["year"] - 1) in page.locator(".years").inner_text() and page.locator("button.strip").count() == 12)
        check("and stops at the first with payments", page.get_by_role("button", name="Año anterior").get_attribute("aria-disabled") == "true")
        page.goto(base + "/#/historial/%E0%A4%A"); settle(page)
        check("a broken address opens the plain view", page.locator("h1").inner_text() == "Pagos")
        ctx.close()

        # Password, logout
        ctx, page = open_page("/?s=clave#/mes", expected=True)
        check("locked shows the door", "Entra en" in page.inner_text("main"))
        check("password field is focused", focused(page) == "INPUT:password", focused(page))
        page.keyboard.type("mal"); page.keyboard.press("Enter"); settle(page)
        check("wrong password is explained", "Contraseña incorrecta" in page.inner_text("main"))
        page.get_by_label("Contraseña").fill("clave-pruebas"); page.keyboard.press("Enter"); settle(page)
        check("right password gets in", page.locator(".hero").count() == 1)
        page.goto(base + "/#/ajustes"); settle(page); page.get_by_role("button", name="Cerrar sesión").click(); settle(page)
        check("logout returns to the door", "Entra en" in page.inner_text("main"))
        ctx.close()

        # Server error then retry; offline and back
        ctx, page = open_page("/?s=normal#/ajustes", expected=True)
        hits = []
        def flaky(route):
            hits.append(1)
            if len(hits) <= 2: route.fulfill(status=500, content_type="application/json", body='{"error":"Fallo de prueba."}')
            else: route.continue_()
        page.route("**/api/month/**", flaky)
        page.goto(base + "/?x=1#/mes"); settle(page)
        check("500 is shown", "Fallo de prueba" in page.inner_text("main"), page.inner_text("main")[:200])
        page.get_by_role("button", name="Reintentar").click(); settle(page)
        check("retry recovers", page.locator(".hero").count() == 1)
        ctx.set_offline(True); page.wait_for_timeout(300)
        check("offline is announced", "Sin conexión" in page.inner_text("main"))
        page.get_by_role("button", name="Añadir pago").first.click(); page.wait_for_timeout(500)
        ctx.set_offline(False); settle(page)
        check("back online clears the notice", "Sin conexión" not in page.inner_text("main"))
        ctx.close()

        # Net worth: doubtful price with its three answers, split, trade, correction
        def fund(page, name="Acciones de chips"):
            data = page.evaluate("() => fetch('/api/networth').then(r => r.json())")
            return next(a for a in data["accounts"] if a["name"] == name)
        def open_account(page, name): page.locator("button.account", has_text=name).click(); settle(page)

        ctx, page = open_page("/?s=normal#/inversiones"); d = page.locator("dialog")
        kinds = page.locator(".account-group.kind")
        check("holdings are split into funds, stocks and gold", kinds.locator("h3").all_inner_texts() == ["Fondos", "Acciones", "Oro"], str(kinds.locator("h3").all_inner_texts()))
        check("each holding is in its group, largest first", [g.locator(".account-top > b:first-child").all_inner_texts() for g in kinds.all()] == [["Fondo mundial", "Plan indexado", "Mercados emergentes", "Fondo nuevo"], ["Acciones de chips", "Apple", "Cervezas del Norte"], ["Lingote de oro"]])
        cents = lambda t: int(re.sub(r"[^0-9]", "", t))
        groups = [cents(t) for t in page.locator(".kind-top b").all_inner_texts()]
        check("group totals add up to their rows", groups == [sum(cents(t) for t in g.locator(".account-value").all_inner_texts()) for g in kinds.all()], str(groups))
        check("weights are shown", [t.split(" %")[0] for t in page.locator(".kind-weight .meta").all_inner_texts()] == ["62", "28", "10"], str(page.locator(".kind-weight .meta").all_inner_texts()))
        check("known companies carry a logo and the rest initials", page.locator(".logo:not(.drawn) svg").count() == 2 and page.locator(".logo.letters").inner_text() == "CN")
        open_account(page, "Acciones de chips")
        for label in ("Es correcto", "No lo uses", "La acción se ha dividido"):
            check(f"doubtful price offers: {label}", d.get_by_role("button", name=label, exact=True).count() == 1)
        d.get_by_role("button", name="La acción se ha dividido").click()
        check("split is preselected and the units are empty", d.locator("input[value=split]").is_checked() and d.locator("input[name=units]").input_value() == "")
        d.locator("input[name=units]").fill("45"); d.get_by_role("button", name="Guardar participaciones").click()
        check("a split with the same units is refused", "después de la división" in d.inner_text())
        before = fund(page)["investment"]
        d.locator("input[name=units]").fill("90"); d.get_by_role("button", name="Guardar participaciones").click(); settle(page)
        after = fund(page)
        check("split: new units and new price, no false loss", after["investment"]["units"] == "90" and after["investment"]["price"] == "82.60" and after["value_cents"] == 743400, after)
        check("split: start and added unchanged", all(after["investment"][k] == before[k] for k in ("start_cents", "added_cents")), after)
        check("split is sent as split", page.requests.count(f"PUT /accounts/{after['id']}/units") == 1)
        ctx.close()
        for label, price in (("Es correcto", "82.60"), ("No lo uses", "165.00")):
            ctx, page = open_page("/?s=normal#/inversiones"); d = page.locator("dialog")
            open_account(page, "Acciones de chips")
            d.get_by_role("button", name=label, exact=True).click(); settle(page)
            v = fund(page)["investment"]
            check(f"price answered with {label}", v["price"] == price and v["price_state"] == "ok", v)
            ctx.close()

        ctx, page = open_page("/?s=normal#/inversiones"); d = page.locator("dialog")
        for reason, held, field in (("trade", "130", "added_cents"), ("correction", "140", "start_cents")):
            open_account(page, "Fondo mundial")
            before = fund(page, "Fondo mundial")["investment"]
            d.get_by_role("button", name="Cambiar participaciones").click()
            d.locator("input[name=units]").fill(held); d.get_by_role("button", name="Guardar participaciones").click()
            check(f"units need a reason ({reason})", "Di por qué" in d.inner_text())
            d.locator(f"input[value={reason}]").check(); d.get_by_role("button", name="Guardar participaciones").click(); settle(page)
            after = fund(page, "Fondo mundial")["investment"]
            check(f"{reason} moves only {field}", after[field] != before[field] and after["market_cents"] == before["market_cents"], (before, after))
        open_account(page, "Fondo nuevo")
        d.get_by_role("button", name="Cambiar participaciones").click()
        check("waiting fund: only correction", d.locator("input[name=reason]").count() == 1 and d.locator("input[value=correction]").is_checked())
        d.get_by_role("button", name="Volver").click()
        check("Volver returns to the account and keeps focus", focused(page) == "H2:Fondo nuevo", focused(page))
        check("waiting fund says up to an hour", "hasta una hora" in d.inner_text())
        page.keyboard.press("Escape"); settle(page)
        check("Escape closes and focus returns to the row", "Fondo nuevo" in focused(page), focused(page))
        # Keyboard only: open, save a balance, undo
        page.goto(base + "/#/ahorro"); settle(page)
        page.locator("button.account", has_text="Banco del día a día").focus(); page.keyboard.press("Enter"); settle(page)
        page.get_by_role("button", name="Poner saldo real").focus(); page.keyboard.press("Enter"); settle(page)
        check("balance field has the focus", focused(page) == "INPUT:cents", focused(page))
        page.keyboard.type("999,00"); page.keyboard.press("Enter"); settle(page)
        check("balance saved by keyboard", fund(page, "Banco del día a día")["money"]["reading"]["cents"] == 99900)
        check("focus after saving is not lost", focused(page) != "BODY", focused(page))
        ctx.close()

        # Savings by purpose: what is free, the goals, the bills and the emergency fund
        ctx, page = open_page("/?s=normal#/ahorro"); d = page.locator("dialog")
        net = lambda: page.evaluate("() => fetch('/api/networth').then(r => r.json())")
        euro = lambda c: f"{c // 100:,}".replace(",", ".") + f",{c % 100:02}"
        hero = lambda: page.locator(".hero").inner_text().replace("\xa0", " ")
        goals = lambda: page.locator(".goals").inner_text().replace("\xa0", " ")
        n = net(); g = n["groups"]
        check("available = day to day + savings without a goal", n["available_cents"] == g["daily"] + g["savings"] - 85000 and euro(n["available_cents"]) in hero(), hero())
        check("each purpose has its place", page.locator("main h2").all_inner_texts()[:4] == ["Objetivos", "Para ti", "Facturas", "Emergencia"], page.locator("main h2").all_inner_texts())
        check("bills are added up together", euro(g["reserve"] + g["bills"]) in page.locator(".purpose", has_text="Facturas").inner_text())
        check("goals say what is left", "Faltan 300,00" in goals() and page.locator(".goal .spend-bar").count() == 1, goals())
        total = n["total_cents"]
        page.get_by_role("button", name="Añadir objetivo").click()
        d.get_by_role("button", name="Añadir objetivo").click()
        check("a goal needs a name", "Pon un nombre" in d.inner_text())
        d.get_by_label("Para qué").fill("Curso de vela"); d.locator("input[name=saved]").fill("abc"); d.get_by_role("button", name="Añadir objetivo").click()
        check("a wrong amount is explained", "Revisa lo apartado" in d.inner_text())
        d.locator("input[name=saved]").fill("100,00"); d.locator("input[name=target]").fill("0"); d.get_by_role("button", name="Añadir objetivo").click()
        check("a target of zero is refused", "Revisa la meta" in d.inner_text())
        d.locator("input[name=target]").fill("100,00"); d.get_by_role("button", name="Añadir objetivo").click(); settle(page)
        m = net()
        check("a goal takes from what is available, not from the total", m["available_cents"] == n["available_cents"] - 10000 and m["total_cents"] == total and euro(m["available_cents"]) in hero(), hero())
        check("a reached goal says so", "Conseguido" in goals())
        page.locator("button.goal", has_text="Curso de vela").click(); settle(page)
        check("the sheet opens with its figures", d.locator("input[name=saved]").input_value() == "100,00" and d.locator("input[name=target]").input_value() == "100,00")
        d.locator("input[name=saved]").fill(""); d.locator("input[name=target]").fill(""); d.get_by_role("button", name="Guardar objetivo").click(); settle(page)
        check("a goal can be emptied and lose its target", net()["goals"][-1] | {"id": 0} == {"id": 0, "name": "Curso de vela", "saved_cents": 0, "target_cents": None}, net()["goals"])
        page.locator("button.goal", has_text="Bici nueva").click(); d.get_by_role("button", name="Borrar objetivo").click(); settle(page)
        check("deleting a goal frees its money", net()["free_cents"] == g["savings"] - 60000 and "Bici nueva" not in goals())
        page.get_by_role("button", name="Deshacer").click(); settle(page)
        check("deleting a goal can be undone", net()["free_cents"] == n["free_cents"] and "Bici nueva" in goals())
        page.locator("button.goal", has_text="Viaje").click(); d.locator("input[name=saved]").fill("5000"); d.get_by_role("button", name="Guardar objetivo").click(); settle(page)
        m = net()
        check("goals beyond the savings are warned", m["short_cents"] == 525000 - g["savings"] and "no cubre los objetivos: faltan " + euro(m["short_cents"]) in goals() and m["available_cents"] == g["daily"], goals())
        ctx.close()
        ctx, page = open_page("/?s=singoles#/ahorro")
        check("without goals there is a hint", "por ejemplo un viaje" in page.inner_text("main"))
        ctx.close()
        ctx, page = open_page("/?s=uno#/ahorro")
        check("purposes without accounts are not drawn", page.locator("main h2").all_inner_texts()[:1] == ["Para ti"] and "Facturas" not in page.locator("main h2").all_inner_texts() and page.locator(".goals").count() == 0, page.locator("main h2").all_inner_texts())
        ctx.close()

        # The emergency fund is a plain account: no months of cover
        ctx, page = open_page("/?s=normal#/ahorro")
        text = page.inner_text("main")
        check("the emergency account is listed", "Colchón" in text and "Emergencia" in text)
        check("no months of cover", "Fondo de emergencia" not in text and "Cubre" not in text and "calcular" not in text)
        ctx.close()

        # Save errors leave everything as it was
        ctx, page = open_page("/?s=guardar#/inversiones", expected=True); d = page.locator("dialog")
        open_account(page, "Acciones de chips")
        d.get_by_role("button", name="Es correcto").click(); settle(page)
        check("failed answer is explained in the sheet", "No se ha podido guardar" in d.inner_text())
        ctx.close()

        # Hidden figures: remembered, and nothing readable in text, labels or charts
        ctx, page = open_page("/?s=normal#/ahorro")
        page.get_by_role("button", name="Ocultar cifras").focus(); page.keyboard.press("Enter"); settle(page)
        for view in ("mes", "bolsillos", "historial", "ano", "ano/super", "inversiones", "ahorro", "revisar", "nomina", "casa", "ajustes"):
            page.goto(base + "/#/" + view); page.reload(); settle(page)
            spoken = page.evaluate("""() => [document.body.innerText, ...[...document.querySelectorAll('.sr')].map(e => e.textContent),
              ...[...document.querySelectorAll('[aria-label],[aria-valuetext],[title],input,select option')].flatMap(e => [e.getAttribute('aria-label'), e.getAttribute('aria-valuetext'), e.title, e.value, e.tagName === 'OPTION' ? e.textContent : ''])].join(' ')""")
            found = re.findall(r"\d[\d.]*,\d\d|\d+,?\d* ?€", spoken)
            check(f"hidden figures on {view}", not found, found)
        page.goto(base + "/#/ano"); settle(page)
        check("hidden: months all as tall, no bars", page.locator(".fill, .spend-bar").count() == 0 and page.locator("button.strip").count() > 1 and page.evaluate("new Set([...document.querySelectorAll('button.strip')].map(e => e.style.getPropertyValue('--h'))).size") == 1)
        page.goto(base + "/#/ano/super"); settle(page)
        check("hidden: no columns in a category", page.locator(".fill").count() == 0 and "Gráfico oculto" in page.locator("dialog").inner_text())
        page.goto(base + "/#/ahorro"); settle(page)
        page.locator("button.goal").first.click(); settle(page)
        check("hidden: the goal sheet asks first", page.locator("dialog input").count() == 0 and not re.findall(r"\d[\d.]*,\d\d", page.locator("dialog").inner_text()), page.locator("dialog").inner_text())
        page.keyboard.press("Escape"); settle(page)
        page.get_by_text("Ver todo junto").click(); settle(page)
        check("hidden: no value chart", page.locator(".plot polyline").count() == 0 and "Gráfico oculto" in page.inner_text("main"))
        ctx.close()

        # Offline on the savings view
        ctx, page = open_page("/?s=normal#/ahorro", expected=True)
        ctx.set_offline(True); page.wait_for_timeout(300)
        check("offline is announced on savings", "Sin conexión" in page.inner_text("main"))
        open_account(page, "Banco del día a día"); page.get_by_role("button", name="Poner saldo real").click()
        page.locator("input[name=cents]").fill("10,00"); page.get_by_role("button", name="Guardar saldo").click(); page.wait_for_timeout(600)
        check("saving offline is explained", "No hay conexión" in page.locator("dialog").inner_text())
        ctx.set_offline(False); ctx.close()

        # Reduced motion
        ctx, page = open_page("/?s=normal#/mes", reduced_motion="reduce")
        check("reduced motion: only fades", page.evaluate("() => [...document.querySelectorAll('.front,.bar')].every(e => getComputedStyle(e).animationName === 'fade')"))
        check("reduced motion: reels do not roll", page.evaluate("() => getComputedStyle(document.querySelector('.reel>span')).transitionDuration === '0s'"))
        ctx.close()

    def cobro():
        # Penny 1.4.0: the pay reaches the accounts when the person says so, money moves between them, and the month says what is missing
        dates = "(n => { const d = new Date(); return new Date(Date.UTC(d.getFullYear(), d.getMonth() + n, 1)).toISOString().slice(0, 7) })"
        names = "enero febrero marzo abril mayo junio julio agosto septiembre octubre noviembre diciembre".split()
        flat = lambda t: " ".join(t.split()).replace("\xa0", " ")
        holds = lambda page: page.evaluate("() => fetch('/api/networth?days=1').then(r => r.json()).then(n => Object.fromEntries(n.accounts.map(a => [a.id, a.value_cents])))")
        moved = lambda page, was: {int(k): v - was[k] for k, v in holds(page).items() if v != was[k]}
        saved = lambda page, m: page.evaluate("m => fetch('/api/payroll/' + m).then(r => r.json())", m)
        fits = lambda page: page.evaluate("document.documentElement.scrollWidth <= innerWidth")
        def bodies(page, path):
            seen = []
            page.on("request", lambda r: r.url.split("/api")[-1].startswith(path) and r.method in ("POST", "PUT") and seen.append(r.post_data_json))
            return seen
        for width in (390, 1280):
            ctx, page = open_page("/?s=normal#/nomina", width=width, expected=True)
            now, later, third = [page.evaluate(f"{dates}({n})") for n in (0, 1, 2)]
            sent = bodies(page, "/payroll/"); was = holds(page)
            pay = page.get_by_label("Cobrado, en euros"); ready = page.get_by_role("button", name="Ya he cobrado")
            check(f"{width} nothing came in, nothing to mark", ready.count() == 0)
            pay.fill("2000"); page.locator(".pay-parts li input").nth(0).fill("Ahorro inventado"); page.locator(".pay-parts li input").nth(1).fill("300")
            chip = page.get_by_role("button", name="Destino y final de Ahorro inventado")
            check(f"{width} the details come folded", chip.get_attribute("aria-expanded") == "false" and page.locator(".part-more").count() == 0)
            chip.focus(); page.keyboard.press("Enter")
            page.locator(".part-more select").nth(0).select_option(label="Ahorro para el verano"); page.locator(".part-more select").nth(1).select_option(later)
            chip.click()
            line = flat(page.locator(".part-set").inner_text())
            check(f"{width} what is set is told in one line", line == f"A Ahorro para el verano · hasta {names[int(later[5:]) - 1]} {later[:4]}", line)
            preview = flat(page.locator(".payday-to").inner_text())
            check(f"{width} where it goes and how much, before marking", "A Banco del día a día 1.700,00 €" in preview and "A Ahorro para el verano 300,00 €" in preview, preview)
            # Marked at once: what is written is saved first
            del page.requests[:]; del sent[:]
            pay.fill("2100"); ready.dblclick(); settle(page)
            writes = [r for r in page.requests if r.startswith("PUT")]
            check(f"{width} pending figures are saved, then marked, once", writes == [f"PUT /payroll/{now}", f"PUT /payroll/{now}/payday"], writes)
            check(f"{width} with the account offered and no date", sent[-1] == {"account_id": 1, "on": None}, sent)
            check(f"{width} the part keeps its account and end", [(x["account_id"], x["until"]) for x in saved(page, now)["parts"]] == [(2, later)], saved(page, now))
            check(f"{width} the accounts hold it", moved(page, was) == {1: 180000, 2: 30000}, moved(page, was))
            paid = lambda: flat(page.locator(".paid-line").inner_text())
            check(f"{width} it says when and where", "Cobrado El " in paid() and "en Banco del día a día" in paid(), paid())
            check(f"{width} the keyboard lands on it", "Cobrado" in focused(page), focused(page))
            check(f"{width} a correction is said to reach the balances", "los saldos se ajustan solos" in page.inner_text(".pay-parts"))
            pay.fill("2200"); page.wait_for_timeout(900); settle(page)
            check(f"{width} and it does", moved(page, was) == {1: 190000, 2: 30000}, moved(page, was))
            # Undone from the toast, then marked again and undone later
            page.get_by_role("button", name="Deshacer cobro").click(); settle(page)
            check(f"{width} undone", moved(page, was) == {} and ready.count() == 1 and focused(page) == "BUTTON:Ya he cobrado", (moved(page, was), focused(page)))
            ready.click(); settle(page); page.locator(".dock").get_by_role("button", name="Deshacer").click(); settle(page)
            check(f"{width} undone from the toast", moved(page, was) == {} and saved(page, now)["payday"] is None)
            ready.click(); settle(page); page.goto(base + "/#/mes"); settle(page); page.goto(base + "/#/nomina"); page.reload(); settle(page)
            # Another account and an earlier day
            page.get_by_role("button", name="Cambiar cuenta o día").click()
            page.locator(".payday select").select_option(label="Colchón"); del sent[:]
            page.get_by_role("button", name="Guardar cambio").click(); settle(page)
            check(f"{width} another account, same time", sent[-1] == {"account_id": 3, "on": None} and moved(page, was) == {3: 190000, 2: 30000}, (sent, moved(page, was)))
            yesterday = page.evaluate("() => new Intl.DateTimeFormat('sv-SE', { timeZone: 'Europe/Madrid' }).format(new Date(Date.now() - 864e5))")
            page.get_by_role("button", name="Cambiar cuenta o día").click(); page.locator(".payday input[type=date]").fill(yesterday); del sent[:]
            page.get_by_role("button", name="Guardar cambio").click(); settle(page)
            check(f"{width} an earlier day", sent[-1] == {"account_id": 3, "on": yesterday} and saved(page, now)["payday"]["at"] == yesterday, sent)
            check(f"{width} saved months say which are in the balances", width < 900 or page.locator(".pay-months .row", has_text="en tus saldos").count() == 1)
            page.get_by_role("button", name="Deshacer cobro").click(); settle(page)
            check(f"{width} undone days later", moved(page, was) == {} and saved(page, now)["payday"] is None)
            # More set aside than came in
            pay.fill("100"); page.wait_for_timeout(900); settle(page)
            check(f"{width} short of money, nothing to mark", page.locator(".payday").count() == 0)
            # Until: proposed up to that month, not after
            pay.fill("2000"); page.wait_for_timeout(900); settle(page)
            check(f"{width} the last month still has it", [x["name"] for x in saved(page, later)["parts"]] == ["Ahorro inventado"] and saved(page, third)["parts"] == [], (saved(page, later)["parts"], saved(page, third)["parts"]))
            # A failed mark is told and tried again
            fail = lambda r: r.fulfill(status=500, content_type="application/json", body='{"error":"No se ha podido guardar."}')
            page.route("**/api/payroll/*/payday", fail); ready.click(); settle(page)
            check(f"{width} a failed mark is told", "No se ha podido guardar." in page.inner_text(".payday") and ready.count() == 1)
            page.unroute("**/api/payroll/*/payday"); ready.click(); settle(page)
            check(f"{width} and marking again works", moved(page, was) == {1: 170000, 2: 30000}, moved(page, was))
            check(f"{width} it fits", fits(page))
            page.get_by_role("button", name="Ocultar cifras").click(); settle(page)
            check(f"{width} hidden figures hide it", page.locator(".payday").count() == 0)
            ctx.close()
        # A past month is there to mark, without asking for it
        ctx, page = open_page("/?s=normal#/mes")
        past = page.evaluate(f"{dates}(-1)")
        page.evaluate("m => fetch('/api/payroll/' + m, { method: 'PUT', headers: { 'content-type': 'application/json' }, body: JSON.stringify({ received_cents: 90000, parts: [] }) })", past)
        page.goto(base + "/#/nomina/" + past); settle(page)
        quiet = page.get_by_role("button", name="Marcar como cobrado")
        check("a past month offers it quietly", quiet.count() == 1 and "pri" not in quiet.get_attribute("class"))
        ctx.close()
        # Without any money account
        ctx, page = open_page("/?s=vacio#/nomina")
        page.get_by_label("Cobrado, en euros").fill("1500"); page.wait_for_timeout(900); settle(page)
        check("without an account it says what is missing", "Falta una cuenta de dinero" in page.inner_text("main") and page.get_by_role("button", name="Ya he cobrado").count() == 0)
        page.get_by_role("button", name="Crear cuenta").click(); d = page.locator("dialog")
        d.get_by_label("Nombre").fill("Banco inventado"); d.locator("input[name=cents]").fill("10"); d.get_by_role("button", name="Añadir cuenta").click(); settle(page)
        page.get_by_role("button", name="Ya he cobrado").click(); settle(page)
        check("with it, marked", "en Banco inventado" in page.inner_text(".paid-line"))
        ctx.close()
        # A transfer that reaches the server but whose answer is lost
        for width in (390, 1280):
            ctx, page = open_page("/?s=normal#/ahorro", width=width, expected=True); d = page.locator("dialog")
            sent = bodies(page, "/transfers"); was = holds(page)
            def lost(route):
                route.fetch(); route.fulfill(status=500, content_type="application/json", body='{"error":"Se ha cortado la conexión."}')
            page.get_by_role("button", name="Pasar dinero").click(); settle(page)
            check(f"{width} from day to day to savings, today", [d.locator("select").nth(0).input_value(), d.locator("select").nth(1).input_value()] == ["1", "2"] and d.get_by_label("Fecha").input_value() == page.evaluate("() => new Intl.DateTimeFormat('sv-SE', { timeZone: 'Europe/Madrid' }).format(new Date())"))
            d.locator("select").nth(0).select_option("2")
            check(f"{width} never twice the same account", d.locator("select").nth(1).input_value() == "1")
            d.locator("select").nth(0).select_option("1")
            d.get_by_role("button", name="Pasar dinero").click(); settle(page)
            check(f"{width} an amount is asked for", "Escribe cuánto pasas" in d.inner_text() and sent == [])
            d.get_by_label("Cuánto, en euros").fill("200")
            page.route("**/api/transfers", lost); d.get_by_role("button", name="Pasar dinero").click(); settle(page)
            check(f"{width} the failure is told in the form", "Se ha cortado la conexión." in d.inner_text())
            page.unroute("**/api/transfers"); d.get_by_role("button", name="Pasar dinero").click(); settle(page)
            check(f"{width} the retry is the same transfer", len(sent) == 2 and sent[0] == sent[1] and len(sent[0]["key"]) == 32 and sent[0]["on"] is None, sent)
            check(f"{width} moved once", moved(page, was) == {1: -20000, 2: 20000} and page.locator(".transfer").count() == 1, moved(page, was))
            page.get_by_role("button", name=re.compile("^Borrar el traspaso")).click(); settle(page)
            check(f"{width} deleted", moved(page, was) == {} and page.locator(".transfer").count() == 0)
            page.locator(".dock").get_by_role("button", name="Deshacer").click(); settle(page)
            check(f"{width} and back", moved(page, was) == {1: -20000, 2: 20000} and page.locator(".transfer").count() == 1)
            # Same key with other data
            del sent[:]; page.get_by_role("button", name="Pasar dinero").click(); d.get_by_label("Cuánto, en euros").fill("10")
            page.route("**/api/transfers", lost); d.get_by_role("button", name="Pasar dinero").click(); settle(page); page.unroute("**/api/transfers")
            d.get_by_label("Cuánto, en euros").fill("11"); d.get_by_role("button", name="Pasar dinero").click(); settle(page)
            check(f"{width} changed after a lost answer, it says so and adds nothing", "ya se había apuntado" in d.inner_text() and sent[0]["key"] == sent[1]["key"] and page.locator(".transfer").count() == 2, d.inner_text())
            page.keyboard.press("Escape"); settle(page)
            check(f"{width} it fits with transfers", fits(page))
            ctx.close()
        # What the month is waiting for
        for width in (390, 1280):
            ctx, page = open_page("/?s=avisos#/mes", width=width); d = page.locator("dialog")
            now = page.evaluate(f"{dates}(0)"); notices = page.locator(".due")
            texts = flat(page.locator(".dues").inner_text())
            check(f"{width} both notices", notices.count() == 2 and f"¿Ha llegado la nómina de {names[int(now[5:]) - 1]}?" in texts and "Falta el recibo de Viajes" in texts, texts)
            page.locator(".due-go", has_text="recibo").click(); settle(page)
            check(f"{width} the bill comes filled", d.get_by_role("button", name="Pago de crédito").get_attribute("aria-pressed") == "true" and d.locator("select[name=card]").input_value() == "3333")
            d.locator("input[name=amount]").fill("55,00"); d.get_by_role("button", name="Añadir pago").click(); settle(page)
            check(f"{width} written, its notice goes", notices.count() == 1 and "nómina" in notices.inner_text(), page.inner_text("main"))
            page.get_by_role("button", name=re.compile("^Quitar aviso")).click(); settle(page)
            check(f"{width} dismissed", notices.count() == 0)
            page.locator(".dock").get_by_role("button", name="Deshacer").click(); settle(page)
            check(f"{width} and back", notices.count() == 1)
            page.get_by_role("button", name=re.compile("^Quitar aviso")).click(); settle(page); page.goto(base + "/#/mes"); page.reload(); settle(page)
            check(f"{width} stays dismissed", notices.count() == 0)
            ctx.close()
            # A card without an account: the bill is paid with the debit one, and its account goes down
            ctx, page = open_page("/?s=avisosin#/mes", width=width); d = page.locator("dialog"); was = holds(page)
            page.locator(".due-go", has_text="recibo").click(); settle(page)
            check(f"{width} a bill without its own account goes to the debit card", d.locator("select[name=card]").input_value() == "1111" and "Recibo de Viajes" in d.inner_text())
            d.locator("input[name=amount]").fill("55,00"); d.get_by_role("button", name="Añadir pago").click(); settle(page)
            check(f"{width} its account goes down and the notice goes", moved(page, was) == {1: -5500} and page.locator(".due", has_text="recibo").count() == 0, moved(page, was))
            ctx.close()
            ctx, page = open_page("/?s=avisos#/mes", width=width)
            page.locator(".due-go", has_text="nómina").click(); settle(page)
            check(f"{width} the payday notice leads to that month", page.evaluate("location.hash") == "#/nomina/" + now)
            page.goto(base + "/#/mes"); settle(page); page.get_by_role("button", name="Mes anterior").click(); settle(page)
            check(f"{width} a past month has none", page.locator(".due").count() == 0)
            ctx.close()
        # The narrowest phone, with names nobody shortens
        ctx, page = open_page("/?s=largo#/nomina", width=320)
        page.get_by_label("Cobrado, en euros").fill("9999999"); page.locator(".pay-parts li input").nth(0).fill("Apartado_sin_espacios_larguísimo_del_todo"); page.locator(".pay-parts li input").nth(1).fill("1234567")
        page.locator(".part-chip").first.click(); page.locator(".part-more select").nth(0).select_option("2")
        check("320 fits with the detail open", fits(page))
        page.locator(".part-chip").first.click(); page.get_by_role("button", name="Ya he cobrado").click(); settle(page); page.get_by_role("button", name="Cambiar cuenta o día").click()
        wide = page.evaluate("[...document.querySelectorAll('.payday, .part-more, .part-set')].filter(e => e.scrollWidth > e.clientWidth + 1).map(e => [e.className, e.scrollWidth, e.clientWidth, [...e.querySelectorAll('*')].filter(c => c.getBoundingClientRect().right > e.getBoundingClientRect().right + 1).map(c => c.tagName + '.' + c.className).slice(0, 5)])")
        check("320 fits paid", fits(page) and not wide, (fits(page), wide))
        page.goto(base + "/#/ahorro"); settle(page); page.get_by_role("button", name="Pasar dinero").click(); page.locator("dialog").get_by_label("Cuánto, en euros").fill("9999999"); page.locator("dialog").get_by_role("button", name="Pasar dinero").click(); settle(page)
        check("320 fits with transfers", fits(page) and page.evaluate("[...document.querySelectorAll('.transfer')].every(e => e.scrollWidth <= e.clientWidth + 1)"))
        ctx.close()


    def house():
        # "Casa": noting, changing and removing bills, past months, trends, balances and setup from nothing
        flat = lambda text: text.replace("\xa0", " ")
        room = lambda page, key: page.locator(f".h-room[data-item={key}]")
        fits = lambda page: page.evaluate("""() => [document.documentElement.scrollWidth <= innerWidth,
          [...document.querySelectorAll('.h-room')].filter(r => r.scrollWidth > r.clientWidth + 1).map(r => r.dataset.item)]""")
        api = lambda page: page.evaluate("() => fetch('/api/house').then(r => r.json())")

        for width in (320, 390, 1440):
            for name in ("normal", "vacio", "largo", "negativo"):
                ctx, page = open_page(f"/?s={name}#/casa", width)
                settle(page)
                check(f"{width} {name}: nothing runs over", fits(page) == [True, []], fits(page))
                page.get_by_role("button", name="Tendencias").click(); settle(page)
                check(f"{width} {name}: nor in trends", fits(page)[0])
                page.locator(".h-tabs button").first.click(); page.get_by_role("button", name="Mes siguiente").click(); settle(page)
                check(f"{width} {name}: nor next month", fits(page) == [True, []], fits(page))
                ctx.close()
        # Every destination of the phone bar stays, with room for a finger
        for width in (320, 390):
            ctx, page = open_page("/?s=normal#/casa", width)
            tabs = page.evaluate("""() => [...document.querySelectorAll('.nav a, .nav button')].filter(e => e.offsetParent && e.offsetWidth)
              .map(e => { const r = e.getBoundingClientRect(); return [e.getAttribute('aria-label') || e.textContent.trim(), r.left, r.right, r.width, r.height] })""")
            names = " ".join(t[0] for t in tabs)
            check(f"{width} the bar keeps every destination", all(n in names for n in ("Mes", "Casa", "Añadir pago", "Inversiones", "Ahorro")) and len(tabs) == 5, names)
            add = next(t for t in tabs if t[0] == "Añadir pago")
            check(f"{width} the round button stays in the middle", abs((add[1] + add[2]) / 2 - width / 2) <= 2, add)
            by_x = sorted(tabs, key=lambda t: t[1])
            check(f"{width} targets of 44px that do not overlap", all(t[3] >= 44 and t[4] >= 44 for t in tabs) and all(a[2] <= b[1] + .5 for a, b in zip(by_x, by_x[1:])) and by_x[0][1] >= 0 and by_x[-1][2] <= width, by_x)
            ctx.close()

        # Noting, the live comparison, the same as last time, changing and removing
        ctx, page = open_page("/?s=normal#/casa"); settle(page); d = page.locator("dialog")
        total = api(page)["total_cents"]
        check("a room with no bill says so", "sin apuntar" in room(page, "power").get_attribute("aria-label"))
        room(page, "power").focus(); page.keyboard.press("Enter"); settle(page)
        check("opening a room zooms to it", page.locator(".h-stage.zoomed").count() == 1 and page.get_by_role("dialog", name="Luz").count() == 1)
        d.locator("input").fill("48,20")
        check("the comparison follows the typing", "menos que en noviembre" in d.get_by_role("status").inner_text(), d.inner_text())
        d.locator("input").fill("")
        d.get_by_role("button", name="Apuntar").click()
        check("an empty amount is refused", "Escribe un importe" in d.inner_text())
        d.locator("input").fill("48,20"); d.locator("input").press("Enter"); settle(page); page.wait_for_timeout(600)
        check("the bill is noted and said", "Luz: 48,20 €" in flat(toast(page)) and room(page, "power").evaluate("e => e.classList.contains('on')"), toast(page))
        check("it comes out of its account", api(page)["total_cents"] == total - 4820, (total, api(page)["total_cents"]))
        check("the camera steps back and focus returns", page.locator(".h-stage.zoomed").count() == 0 and "Luz" in focused(page), focused(page))
        room(page, "power").click(); settle(page)
        check("a noted bill can be changed", "Apuntado: 48,20 €" in flat(d.inner_text()) and d.get_by_role("button", name="Quitar lo apuntado").count() == 1)
        d.locator("input").fill("50,00"); d.get_by_role("button", name="Apuntar").click(); settle(page)
        check("changing replaces the amount", api(page)["total_cents"] == total - 5000)
        page.wait_for_timeout(500); room(page, "power").click(); settle(page)
        d.get_by_role("button", name="Quitar lo apuntado").click(); settle(page); page.wait_for_timeout(500)
        check("removing gives the money back", api(page)["total_cents"] == total and not room(page, "power").evaluate("e => e.classList.contains('on')"))
        page.get_by_role("button", name="Deshacer").click(); settle(page)
        check("and can be undone", api(page)["total_cents"] == total - 5000)
        room(page, "water").click(); settle(page)
        d.get_by_role("button", name=re.compile("Como en ")).click(); settle(page)
        check("one tap notes the same as last time", any(b["key"] == "water" and b["month"] == api(page)["today"][:7] for b in api(page)["bills"]))
        page.wait_for_timeout(500); room(page, "gas").click(); settle(page)
        check("a late bill says which month was used", "Consumo de " in d.inner_text(), d.inner_text())
        inside = []
        for _ in range(12):
            page.keyboard.press("Tab")
            inside.append(page.evaluate("() => !!document.activeElement.closest('dialog') || document.activeElement === document.body"))
        check("Tab stays in the bill sheet", all(inside))
        page.keyboard.press("Escape"); settle(page); page.wait_for_timeout(500)
        check("Escape returns to the room", "Gas" in focused(page) and not page.locator("dialog").count(), focused(page))

        # Past months, and only one ahead
        # Next month, before it begins: the fixed bills and what they leave, with nothing noted
        after = page.get_by_role("button", name="Mes siguiente"); before = api(page); writes = len([r for r in page.requests if not r.startswith("GET")])
        after.click(); settle(page)
        fixed = sum(f["cents"] for f in before["fixed"]); stage = flat(page.inner_text(".h-stage")); main = flat(page.inner_text("main"))
        euros = lambda c: f"{c // 100:,}".replace(",", ".")
        check("next month says what is fixed", f"{euros(fixed)} € fijos en enero" in main and "Es una previsión" in main, main[:400])
        check("and what it leaves in all and in each account", "Queda tras los fijos" in stage and euros(sum(p["monthly_cents"] for p in before["pots"]) - fixed) in stage and "215 €" in stage and "120 €" in stage, stage)
        check("only the fixed rooms are lit", page.locator(".h-room.on").evaluate_all("e => e.map(x => x.dataset.item).sort()") == ["community", "internet", "mortgage"])
        check("a room says it is a forecast", "previsto" in room(page, "mortgage").get_attribute("aria-label") and "sin importe fijo" in room(page, "power").get_attribute("aria-label"))
        check("there is only one month ahead", after.get_attribute("aria-disabled") == "true")
        check("balances cannot be corrected there", page.get_by_role("button", name=re.compile("Corregir saldo")).count() == 0)
        page.get_by_role("button", name="Tendencias").click(); settle(page)
        check("trends stay in the present", "Diciembre" in page.inner_text("main .h-lead") or "diciembre" in page.inner_text("main .h-lead"), page.inner_text("main .h-lead"))
        page.locator(".h-tabs button").first.click(); settle(page)
        room(page, "gym").focus(); page.keyboard.press("Enter"); settle(page)
        check("a room opens the fixed ones", page.get_by_role("dialog", name="Recibos fijos").count() == 1 and page.locator(".h-stage.zoomed").count() == 0)
        check("looking writes nothing", len([r for r in page.requests if not r.startswith("GET")]) == writes and api(page) == before)
        d.get_by_label("Gimnasio").fill("30"); d.get_by_role("button", name="Guardar recibos fijos").click(); settle(page)
        fresh = api(page)
        check("a new fixed one shows at once and changes no balance", room(page, "gym").evaluate("e => e.classList.contains('on')") and "90 €" in flat(page.inner_text(".h-stage")) and fresh["pots"] == before["pots"] and fresh["bills"] == before["bills"], flat(page.inner_text(".h-stage")))
        page.goto(base + "/?s=normal#/mes"); settle(page)
        check("the other sections stay in this month", "Diciembre" in page.inner_text(".months") and after.get_attribute("aria-disabled") == "true", page.inner_text(".months"))
        page.goto(base + "/?s=normal#/casa"); settle(page)
        page.get_by_role("button", name="Mes anterior").click(); settle(page)
        month = page.evaluate("() => [...document.querySelectorAll('.h-tabs button')][0].textContent")
        check("the past month is the one shown", month == "Noviembre", month)
        room(page, "waste").click(); settle(page)
        d.locator("input").fill("80,00"); d.get_by_role("button", name="Apuntar").click(); settle(page)
        sent = [r for r in page.requests if r.startswith("PUT /house/bills/")]
        check("a past bill is saved in its month", sent[-1].endswith(f"-11/waste"), sent)
        page.get_by_role("button", name="Mes siguiente").click(); settle(page)

        # Trends: sentence, bars with a filter, changes and calendar
        page.get_by_role("button", name="Tendencias").click(); settle(page)
        main = flat(page.inner_text("main"))
        check("trends say the month, what changed and when each arrives", "Diciembre" in main and "Qué ha cambiado" in main and "Cuándo llega cada recibo" in main, main[:300])
        check("twelve months of bars", page.locator(".h-col").count() == 12, page.locator(".h-col").count())
        all_bills = page.locator(".h-cols").evaluate("e => e.parentElement.innerText")
        chip = page.locator(".h-filters button", has_text="Luz"); chip.click(); settle(page)
        check("the bars can show one bill", chip.get_attribute("aria-pressed") == "true" and "Luz" in flat(page.inner_text("main")) and page.locator(".h-cols").evaluate("e => e.parentElement.innerText") != all_bills)
        ctx.close()

        # Correcting a balance, also to nothing and below
        ctx, page = open_page("/?s=normal#/casa"); settle(page); d = page.locator("dialog")
        for typed, want in (("0", 0), ("-12,30", -1230)):
            page.get_by_role("button", name=re.compile("^Recibos, .*Corregir saldo")).click(); settle(page)
            d.locator("input[name=cents]").fill(typed); d.get_by_role("button", name="Corregir saldo").click(); settle(page)
            got = next(p for p in api(page)["pots"] if p["name"] == "Recibos")["cents"]
            check(f"the balance is set to {typed}", got == want and not page.locator("dialog").count(), got)
        check("focus returns to the account", "Recibos" in focused(page), focused(page))
        ctx.close()

        # Setup from nothing
        ctx, page = open_page("/?s=vacio#/casa", expected=True); settle(page); d = page.locator("dialog")
        text = page.inner_text("main") + page.inner_text(".h-stage")
        check("first time: the house is off and asks for an account", "La casa está apagada" in text and page.locator(".h-room.on").count() == 0 and page.locator(".h-pots button").count() == 0)
        page.get_by_role("button", name="Tendencias").click(); settle(page)
        check("first time: no empty charts", "Aún no hay tendencias" in page.inner_text("main") and page.locator(".h-cols").count() == 0)
        page.locator(".h-tabs button").first.click()
        room(page, "power").click(); settle(page)
        check("a bill can be noted with no account", "Sin cuenta" in d.inner_text() and d.get_by_role("button", name=re.compile("Como en")).count() == 0)
        d.locator("input").fill("40"); d.get_by_role("button", name="Apuntar").click(); settle(page); page.wait_for_timeout(500)
        check("first bill has no comparison to break", flat(toast(page)).count("Luz: 40 €.") == 1 and "que en" not in toast(page), toast(page))
        page.get_by_role("button", name="Poner la primera cuenta").click(); settle(page)
        d.get_by_role("button", name="Poner la cuenta").click()
        check("an account needs a name", "Pon un nombre" in d.inner_text())
        d.get_by_label("Nombre").fill("Cuenta común"); d.get_by_label("Entra al mes").fill("600"); d.get_by_label("El día").select_option("5"); d.get_by_label("Saldo que tiene hoy").fill("250,00")
        d.get_by_role("button", name="Poner la cuenta").click(); settle(page)
        h = api(page)
        check("the first account is saved", [(p["name"], p["monthly_cents"], p["day"], p["cents"]) for p in h["pots"]] == [("Cuenta común", 60000, 5, 25000)], h["pots"])
        check("then the rest of the setup is offered", page.get_by_role("dialog", name="Cuentas y recibos").count() == 1)
        d.get_by_role("button", name=re.compile("^Agua")).click(); settle(page)
        top = page.locator("dialog").last
        top.get_by_label("Se paga desde").select_option(label="Cuenta común"); top.get_by_label("Cada cuánto llega").select_option("2"); top.get_by_label("Meses de retraso").select_option("1")
        top.get_by_role("button", name="Guardar").click(); settle(page)
        water = next(i for i in api(page)["items"] if i["key"] == "water")
        check("each bill keeps its account, rhythm and delay", (water["pot_id"], water["every"], water["lag_months"]) == (h["pots"][0]["id"], 2, 1), water)
        d.get_by_role("button", name=re.compile("^Cuenta común")).click(); settle(page)
        top = page.locator("dialog").last
        top.get_by_label("Nombre").fill("Gastos de casa"); top.get_by_role("button", name="Guardar").click(); settle(page)
        check("an account can be edited", api(page)["pots"][0]["name"] == "Gastos de casa")
        d.get_by_role("button", name=re.compile("^Gastos de casa")).click(); settle(page)
        top = page.locator("dialog").last
        top.get_by_role("button", name="Quitar cuenta").click()
        check("removing asks twice", len(api(page)["pots"]) == 1 and top.get_by_role("button", name="Sí, quitarla").count() == 1)
        top.get_by_role("button", name="Sí, quitarla").click(); settle(page)
        check("an account with bills stays, and the sheet says why", len(api(page)["pots"]) == 1 and "Cámbialos antes" in top.inner_text(), top.inner_text())
        page.keyboard.press("Escape"); settle(page)
        check("Escape closes only the sheet on top", page.locator("dialog").count() == 1 and "Gastos de casa" in focused(page), focused(page))
        d.get_by_role("button", name="Añadir cuenta").click(); settle(page)
        top = page.locator("dialog").last
        top.get_by_label("Nombre").fill("Sobra"); top.get_by_role("button", name="Poner la cuenta").click(); settle(page)
        d.get_by_role("button", name=re.compile("^Sobra")).click(); settle(page)
        top = page.locator("dialog").last
        top.get_by_role("button", name="Quitar cuenta").click(); top.get_by_role("button", name="Sí, quitarla").click(); settle(page)
        check("an account with no bills is removed", [p["name"] for p in api(page)["pots"]] == ["Gastos de casa"], api(page)["pots"])
        ctx.close()

        # A failed save keeps what was written
        ctx, page = open_page("/?s=guardar#/casa", expected=True); settle(page); d = page.locator("dialog")
        room(page, "power").click(); settle(page)
        d.locator("input").fill("48,20"); d.get_by_role("button", name="Apuntar").click(); settle(page)
        check("a failed bill is explained and kept", "No se ha podido guardar" in d.inner_text() and d.locator("input").input_value() == "48,20", d.inner_text())
        sent = len([r for r in page.requests if r.startswith("PUT")])
        d.get_by_role("button", name="Apuntar").dblclick(); settle(page)
        check("a double press sends once", len([r for r in page.requests if r.startswith("PUT")]) == sent + 1, page.requests)
        ctx.close()

        # A failed load can be tried again
        ctx, page = open_page("/?s=error#/casa", expected=True); settle(page)
        check("a failed load says so and offers to retry", page.get_by_role("button", name="Reintentar").count() >= 1, page.inner_text("main"))
        ctx.close()

        # Hidden figures: nothing readable on the house, its trends or its sheets
        ctx, page = open_page("/?s=normal#/casa"); settle(page)
        page.get_by_role("button", name="Ocultar cifras").click(); settle(page)
        read = """() => [document.body.innerText, ...[...document.querySelectorAll('.sr')].map(e => e.textContent),
          ...[...document.querySelectorAll('[aria-label],input,select option')].flatMap(e => [e.getAttribute('aria-label'), e.value, e.tagName === 'OPTION' ? e.textContent : ''])].join(' ')"""
        money = lambda: re.findall(r"\d[\d.]*,\d\d|\d+,?\d*\s?€", page.evaluate(read))
        check("hidden on the house", not money(), money())
        page.get_by_role("button", name="Tendencias").click(); settle(page)
        check("hidden in trends", not money(), money())
        room(page, "community").click(); settle(page)
        check("hidden in a bill", not money(), money())
        page.keyboard.press("Escape"); settle(page)
        page.get_by_role("button", name="Cuentas y recibos").click(); settle(page)
        check("hidden in the setup", not money(), money())
        page.keyboard.press("Escape"); settle(page)
        page.get_by_role("button", name="Mes siguiente").click(); settle(page)
        check("hidden next month", not money(), money())
        ctx.close()

        # Fixed bills: set in settings, only for what comes every month
        for width in (320, 1440):
            ctx, page = open_page("/?s=largo#/ajustes", width); settle(page)
            check(f"{width} settings with fixed bills: nothing runs over", page.evaluate("document.documentElement.scrollWidth <= innerWidth"))
            ctx.close()
        ctx, page = open_page("/?s=normal#/ajustes"); settle(page)
        form = page.locator("section", has=page.locator("#s-fixed")); field = lambda name: form.get_by_label(name)
        check("the fixed ones are filled in", field("Hipoteca").input_value() == "620,00" and field("Luz").input_value() == "", form.inner_text())
        check("only what comes every month", form.locator("input").count() == 8 and form.get_by_label("Agua").count() == 0, form.inner_text())
        was = api(page); field("Gimnasio").fill("treinta"); form.get_by_role("button", name="Guardar recibos fijos").click(); settle(page)
        check("a wrong amount is explained", "Revisa Gimnasio" in form.inner_text() and api(page)["fixed"] == was["fixed"], form.inner_text())
        field("Gimnasio").fill("30"); field("Internet").fill(""); form.get_by_role("button", name="Guardar recibos fijos").click(); settle(page)
        fresh = api(page)
        check("one is added and one goes", {f["key"]: f["cents"] for f in fresh["fixed"]} == {"mortgage": 62000, "community": 6500, "gym": 3000}, fresh["fixed"])
        check("what was noted stays", fresh["bills"] == was["bills"] and "Recibos fijos guardados" in toast(page), toast(page))
        page.goto(base + "/#/casa"); settle(page)
        page.get_by_role("button", name=re.compile("^Cuenta común.*Corregir saldo")).click(); settle(page)
        check("correcting a balance says what is already off", "Ya está restado lo fijo" in page.locator("dialog").inner_text() and "hipoteca y comunidad" in page.locator("dialog").inner_text(), page.locator("dialog").inner_text())
        ctx.close()

        # Reduced motion: rooms light up without the camera or the flame moving
        ctx, page = open_page("/?s=normal#/casa", reduced_motion="reduce"); settle(page)
        moving = page.evaluate("() => document.getAnimations().filter(a => a.playState === 'running' && a.effect.getTiming().duration > 1).map(a => a.animationName || a.transitionProperty)")
        check("reduced motion: nothing keeps moving", not [m for m in moving if m != "fade"], moving)
        room(page, "power").click(); page.wait_for_timeout(100)
        check("reduced motion: the camera does not travel", page.evaluate("() => parseFloat(getComputedStyle(document.querySelector('.h-house')).transitionDuration) <= .01"))
        ctx.close()

    def consumir():
        ctx, page = open_page("/?s=consumir#/mes")
        month = page.evaluate("new Intl.DateTimeFormat('sv-SE', {timeZone: 'Europe/Madrid'}).format(new Date()).slice(0, 7)")
        def get(path): return page.request.get(base + "/api" + path).json()
        def totals(): return get(f"/month/{month}")
        def payment(data, name): return next(p for p in data["payments"] if p["merchant"] == name)
        def amount(data, group, category): return next(p["spent_cents"] for p in data[group] if p["category"] == category)
        before = totals()
        before_rules = get("/settings")["rules"]
        check("both categories start separate, with no cap for the new one",
            amount(before, "pockets", "fuera") == 3200 and amount(before, "pockets", "tomar") == 450
            and next(p for p in before["pockets"] if p["category"] == "tomar")["cap_cents"] is None)
        for view in ("mes", "ano", "bolsillos"):
            page.goto(base + "/#/" + view); settle(page)
            subtotal = page.locator(".dining-subtotal")
            check(f"one subtotal on {view}", subtotal.count() == 1 and "36,50" in subtotal.inner_text())
        page.get_by_role("button", name="Ocultar cifras").click(); settle(page)
        check("subtotal respects hidden amounts", "36,50" not in page.locator(".dining-subtotal").inner_text())
        page.get_by_role("button", name="Ocultar cifras").click(); settle(page)

        page.goto(base + "/#/bolsillos/fuera"); settle(page)
        page.locator("dialog .row", has_text="Mesón Olivar").click()
        page.get_by_role("button", name="Editar", exact=True).click(); settle(page)
        page.locator("dialog select[name=category]").select_option("tomar")
        page.get_by_role("button", name="Guardar cambios").click(); settle(page)
        after = totals()
        restaurant = payment(before, "Mesón Olivar")
        edited = payment(after, "Mesón Olivar")
        keep = ("id", "amount_cents", "eur_cents", "merchant", "occurred_at", "card_last4", "note", "receipts")
        check("editing one category leaves the rest of the payment, total and rules alone",
            edited["category"] == "tomar" and all(restaurant[k] == edited[k] for k in keep)
            and after["spent_cents"] == before["spent_cents"] and get("/settings")["rules"] == before_rules
            and payment(before, "Mercado del Puente") == payment(after, "Mercado del Puente"))

        page.goto(base + "/#/revisar"); settle(page)
        case = page.locator(".case")
        coin = case.get_by_role("button", name="Tomar algo", exact=True)
        if not coin.count():
            case.get_by_role("button", name=re.compile("^Ver las otras")).click()
        coin.click(); settle(page)
        check("review classifies as Tomar algo", payment(totals(), "Bar Limonero")["category"] == "tomar")

        page.goto(base + "/#/mes"); settle(page)
        page.get_by_role("button", name="Añadir pago").first.click(); settle(page)
        sheet = page.locator("dialog")
        sheet.locator("input[name=amount]").fill("2,50")
        sheet.get_by_label("Comercio", exact=True).fill("Café del Faro")
        sheet.get_by_role("button", name="Tomar algo", exact=True).click()
        sheet.get_by_role("button", name="Añadir pago", exact=True).click(); settle(page)
        current = totals()
        annual = get(f"/year/{month[:4]}")
        check("new payment and statistics use the new key exactly once",
            payment(current, "Café del Faro")["category"] == "tomar"
            and amount(current, "pockets", "tomar") == 4500
            and amount(annual, "categories", "tomar") == 4500
            and all(x["category"] != "consumir" for x in current["pockets"] + annual["categories"])
            and current["spent_cents"] == before["spent_cents"] + 250 == annual["spent_cents"])
        page.goto(base + "/#/ajustes"); settle(page)
        caps = page.locator("details", has=page.locator('input[name="cap_tomar"]'))
        caps.locator("summary").click()
        caps.locator('input[name="cap_tomar"]').fill("40")
        caps.locator('input[name="cap_fuera"]').fill("120")
        page.locator("form", has=caps).get_by_role("button", name=re.compile("^Guardar desde")).click(); settle(page)
        check("both caps save separately", all(totals()["plan"]["caps"][k] == v for k, v in (("tomar", 4000), ("fuera", 12000))))
        ctx.close()

    def methods():
        # One method in the form, one actual route, including after a card moves.
        ctx, page = open_page("/?s=normal#/mes", 390)
        get = lambda path: page.request.get(base + "/api" + path).json()
        accounts = get("/networth?days=1")["accounts"]
        bank = next(a for a in accounts if a["name"] == "Banco del día a día")
        other = next(a for a in accounts if a["name"] == "Ahorro para el verano")
        month = page.evaluate("new Intl.DateTimeFormat('sv-SE', { timeZone: 'Europe/Madrid' }).format(new Date()).slice(0, 7)")
        shop = "Café de prueba bancaria"
        d = page.locator("dialog").last
        page.get_by_role("button", name="Añadir pago").first.click(); settle(page)
        method = d.locator("select[name=card]")
        check("the default card remains selected and bank accounts are grouped",
              method.input_value() == "1111" and method.locator('optgroup[label="Cuentas bancarias"]').count() == 1
              and not any("Cuenta antigua" in label for label in method.locator("option").all_text_contents()))
        method.select_option(label=bank["name"])
        d.locator("input[name=amount]").fill("3,25")
        d.get_by_label("Comercio", exact=True).fill(shop)
        d.get_by_role("button", name="Súper", exact=True).click()
        with page.expect_request(lambda r: r.method == "POST" and r.url.endswith("/api/payments")) as sent:
            d.get_by_role("button", name="Añadir pago", exact=True).click()
        body = sent.value.post_data_json
        check("a charge sends only the selected account", body["account_id"] == bank["id"] and body["card_last4"] is None)
        settle(page)

        page.goto(base + "/#/historial"); settle(page)
        pick = page.get_by_label("Método de pago", exact=True)
        pick.select_option(label=bank["name"]); settle(page)
        check("history reads monthly movements for the account",
              "GET /accounts/" + str(bank["id"]) + "/movements?month=" + month in page.requests
              and page.locator(".row", has_text=shop).count() == 1)
        page.get_by_label("Categoría", exact=True).select_option("super")
        page.get_by_role("searchbox").fill(shop); settle(page)
        check("category and search narrow the account filter", page.locator(".row").count() == 1)
        row = page.locator(".row", has_text=shop)
        row.click()
        d.get_by_role("button", name="Editar", exact=True).click(); settle(page)
        check("editing reselects the original account", method.input_value() == f"account:{bank['id']}")
        method.select_option(label="Virtual, 2222")
        with page.expect_request(lambda r: r.method == "PUT" and "/api/payments/" in r.url) as sent:
            d.get_by_role("button", name="Guardar cambios").click()
        body = sent.value.post_data_json
        check("a switch to card explicitly clears the account", body["account_id"] is None and body["card_last4"] == "2222")
        settle(page)
        check("the edited charge leaves the account results", row.count() == 0)
        pick.select_option(label="Virtual, 2222"); settle(page)
        row.click(); d.get_by_role("button", name="Editar", exact=True).click(); settle(page)
        method.select_option(label="Efectivo")
        with page.expect_request(lambda r: r.method == "PUT" and "/api/payments/" in r.url) as sent:
            d.get_by_role("button", name="Guardar cambios").click()
        body = sent.value.post_data_json
        check("cash explicitly clears both fields", body["account_id"] is None and body["card_last4"] is None)
        settle(page)
        page.get_by_role("button", name="Quitar filtros").click(); settle(page)

        cards = get("/settings")["cards"]
        original = get(f"/accounts/{bank['id']}/movements?month={month}")
        charged = next(p for p in original if p["card_last4"] == "1111")
        cards = [{**c, "account_id": other["id"]} if c["last4"] == "1111" else c for c in cards]
        check("test card moves", page.request.put(base + "/api/settings/cards", data=cards).ok)
        pick.select_option(label=bank["name"]); settle(page)
        check("historical card payment is still in the original account", page.locator(".row", has_text=charged["merchant"]).count() == 1)
        pick.select_option(label=other["name"]); settle(page)
        check("historical card payment is absent from the new account", page.locator(".row", has_text=charged["merchant"]).count() == 0)

        page.goto(base + "/#/ahorro"); settle(page)
        page.locator("button.account", has_text=bank["name"]).click()
        d.locator("summary", has_text="Domiciliaciones").click()
        d.get_by_role("button", name="Añadir domiciliación").click()
        d.get_by_label("Comercio").fill("Recibo ficticio")
        d.get_by_label("Categoría").select_option("casa")
        d.get_by_label("Día del mes").fill("10")
        d.get_by_label("Cuenta bancaria").select_option(label=other["name"])
        d.get_by_role("button", name="Guardar domiciliación").click(); settle(page)
        page.reload(); settle(page)
        page.locator("button.account", has_text=other["name"]).click()
        d.locator("summary", has_text="Domiciliaciones").click()
        d.get_by_role("button", name=re.compile("^Recibo ficticio")).click()
        check("the recurrent charge opens with its saved account", d.get_by_label("Cuenta bancaria").input_value() == str(other["id"]))
        d.get_by_label("Cuenta bancaria").select_option(label=bank["name"])
        d.get_by_role("button", name="Guardar domiciliación").click(); settle(page)
        debit = next(d for d in get("/direct-debits") if d["merchant"] == "Recibo ficticio")
        check("a recurrent charge can be moved to another cash account", debit["account_id"] == bank["id"])
        ctx.close()

    def personal_month():
        for width, scheme in ((320, "dark"), (390, "light"), (1440, "dark")):
            ctx, page = open_page("/?s=normal#/mes", width, color_scheme=scheme, reduced_motion="reduce")
            state = "personal"
            totals = {"account_id": 2, "income_cents": 4600, "income_payment_ids": [55001, 55002],
                      "budget_cents": 42000, "spent_cents": 7350, "left_cents": 34650, "previous_cents": 5100,
                      "bills_spent_cents": 17725, "bills_budget_cents": 16000}

            def inject(route):
                original = route.fetch()
                month = original.json()
                month.update(spent_cents=88888, previous_cents=12300, allowance_cents=92000, left_cents=3112, income_cents=9999)
                month.pop("personal", None)
                if state in ("personal", "over", "unknown-budget"):
                    month["personal"] = totals if state == "personal" else {
                        **totals, **({"spent_cents": 42850, "left_cents": -850, "income_cents": 0, "income_payment_ids": []}
                                     if state == "over" else {"budget_cents": None, "left_cents": None, "bills_spent_cents": None})
                    }
                    if month["payments"]:
                        sample = month["payments"][0]
                        for id_, merchant, cents_, account_id in (
                            (55001, "Venta de prueba", 3000, 2), (55002, "Regalo de prueba", 1600, 2),
                            (55003, "Ingreso de otra cuenta", 5399, 1),
                        ):
                            month["payments"].append(dict(sample, id=id_, kind="income", merchant=merchant,
                                account_id=account_id, card_last4=None, amount_cents=cents_, eur_cents=cents_, currency="EUR",
                                mine_cents=None, back_cents=0, purchase=None, own_cents=None, issues=[], excluded=None))
                elif state == "unidentified":
                    month["personal"] = None
                route.fulfill(response=original, json=month)

            def main():
                return page.locator("main").inner_text().replace("\xa0", " ")

            def hero():
                return page.locator(".front").inner_text().replace("\xa0", " ")

            page.route("**/api/month/*", inject)
            page.reload(); settle(page)
            facts = page.get_by_role("region", name="Comparativa y facturas")
            copy = facts.inner_text().replace("\xa0", " ")
            check(f"{width} spending leads, using the supplied budget including extra income",
                  all(w in hero() for w in ("Gastado este mes", "Revolut Personal", "73,50", "18 %", "420,00"))
                  and "346,50" not in hero() and "888,88" not in main() and "Han entrado 99,99" not in main(), hero())
            check(f"{width} comparison and bills stay separate",
                  all(w in copy for w in ("22,50", "Facturas · Cuenta Nómina", "177,25", "160,00")) and "420,00" not in copy, copy)
            accounts = page.request.get(base + "/api/networth?days=1").json()["accounts"]
            expected = next(a["value_cents"] for a in accounts if a["id"] == totals["account_id"])
            balance = page.locator(".front-balance")
            shown = int(re.sub(r"[^0-9-]", "", balance.locator("b").inner_text().replace("−", "-")))
            check(f"{width} the balance is for the API account, not the first card or the budget",
                  "Te queda en Revolut" in balance.inner_text() and shown == expected and shown != totals["left_cents"])
            income = page.get_by_role("button", name=re.compile("^Ingresos extra"))
            check(f"{width} extra income is visible in the card",
                  "+46,00" in income.inner_text() and income.evaluate("e => e.getBoundingClientRect().bottom <= e.closest('.front').getBoundingClientRect().bottom"))
            income.focus(); page.keyboard.press("Enter"); settle(page)
            sheet = page.get_by_role("dialog", name="Ingresos extra")
            check(f"{width} income detail uses the explicit payment ids",
                  "Venta de prueba" in sheet.inner_text() and "Regalo de prueba" in sheet.inner_text()
                  and "Ingreso de otra cuenta" not in sheet.inner_text() and sheet.locator(".row").count() == 2)
            page.keyboard.press("Escape"); settle(page)
            check(f"{width} closing restores focus to extra income", income.evaluate("e => e === document.activeElement"))
            check(f"{width} no horizontal overflow", page.evaluate("document.documentElement.scrollWidth <= innerWidth"))
            page.get_by_role("button", name="Ocultar cifras").click(); settle(page)
            check(f"{width} hidden mode masks income, spending, percentage and balance",
                  not any(n in main() for n in ("73,50", "420,00", "177,25", "160,00", "22,50", "46,00"))
                  and "consumido" not in hero() and balance.count() == 0 and page.locator(".seam > span").count() == 0)
            income.click(); settle(page)
            hidden_amounts = sheet.locator(".row-money").all_inner_texts()
            check(f"{width} hidden mode also masks detail amounts",
                  len(hidden_amounts) == 2 and all("••••" in t for t in hidden_amounts))
            page.keyboard.press("Escape"); settle(page)
            page.evaluate("localStorage.removeItem('hide-figures')")
            state = "over"
            page.reload(); settle(page)
            check(f"{width} overspending keeps the wallet blue and removes the empty income action",
                  "102 %" in hero() and income.count() == 0 and page.locator(".wallet-box.over").count() == 0)
            state = "unknown-budget"
            page.get_by_role("button", name="Mes anterior").click(); settle(page)
            check(f"{width} the past shows no current balance or invented budget",
                  "Gastado en el mes" in hero() and "Sin presupuesto personal" in hero()
                  and "Sin datos de gasto en facturas" in main() and balance.count() == 0)
            for fallback in ("unidentified", "legacy"):
                state = fallback
                page.reload(); settle(page)
                check(f"{width} {fallback} shows a labelled global fallback",
                      "total" in hero() and "31,12" in hero() and facts.count() == 0 and income.count() == 0, hero())
            ctx.close()

    def month_selection():
        for scheme, motion in (("light", "no-preference"), ("dark", "reduce")):
            ctx, page = open_page("/?s=normal#/mes", 1440, color_scheme=scheme, reduced_motion=motion)
            rows = page.locator(".side button.row")
            panel = page.get_by_role("region").filter(has=page.get_by_role("button", name="Cerrar detalle"))
            stats = page.get_by_role("heading", name="Gasto total por categoría")
            side = page.locator(".side")
            first, second = rows.nth(0), rows.nth(1)
            side.evaluate("e => Promise.all(e.getAnimations().map(a => a.finished))")
            first.focus()
            before = first.bounding_box()
            scroll = side.evaluate("e => e.scrollTop")
            count = rows.count()
            page.keyboard.press("Enter")
            panel.wait_for()
            after = first.bounding_box()
            check(f"{scheme} the left list stays in place and the detail replaces statistics",
                  rows.count() == count and after == before and side.evaluate("e => e.scrollTop") == scroll
                  and stats.count() == 0 and page.locator("dialog").count() == 0, (before, after))
            check(f"{scheme} selection styles and focus match preferences",
                  first.get_attribute("aria-expanded") == "true"
                  and first.evaluate("e => getComputedStyle(e, '::before').content") == '""'
                  and (first.evaluate("e => parseFloat(getComputedStyle(e).transitionDuration)") == 0) == (motion == "reduce")
                  and panel.evaluate("e => getComputedStyle(e).animationName") == ("none" if motion == "reduce" else "fade")
                  and focused(page) == "H2:" + first.locator("b").first.inner_text()[:40])
            second.click()
            check(f"{scheme} another row directly replaces the detail",
                  panel.locator("h2").inner_text() == second.locator("b").first.inner_text()
                  and first.get_attribute("aria-expanded") == "false" and second.get_attribute("aria-expanded") == "true")
            if scheme == "light":
                edit = panel.get_by_role("button", name="Editar", exact=True)
                edit.click()
                editor = page.get_by_role("dialog")
                editor.get_by_label("Comercio", exact=True).fill("Almacén Editorial Internacional del Barrio")
                editor.get_by_role("button", name="Guardar cambios").click()
                panel.get_by_role("heading", name="Almacén Editorial Internacional del Barrio").wait_for()
                check("the detail refreshes after editing and restores focus to Editar",
                      second.get_attribute("aria-expanded") == "true" and edit.evaluate("e => e === document.activeElement"))
                panel.get_by_role("button", name="Borrar", exact=True).click()
                stats.wait_for()
                check("deleting returns to statistics and offers undo", focused(page) == "H1:Tu mes")
                page.get_by_role("button", name="Deshacer", exact=True).click()
                rows.get_by_text("Almacén Editorial Internacional del Barrio", exact=True).wait_for()
                second.click()
                panel.get_by_role("button", name="Cerrar detalle").click()
            else:
                page.keyboard.press("Escape")
            check(f"{scheme} closing clears selection and returns focus",
                  stats.is_visible() and panel.count() == 0 and second.get_attribute("aria-expanded") == "false"
                  and second.evaluate("e => e === document.activeElement"))
            lower = rows.last
            lower.scroll_into_view_if_needed()
            scroll = side.evaluate("e => e.scrollTop")
            lower.click()
            panel.get_by_role("button", name="Cerrar detalle").click()
            check(f"{scheme} opening and closing preserves a scrolled list",
                  scroll > 0 and side.evaluate("e => e.scrollTop") == scroll)
            first.click()
            page.get_by_role("button", name="Mes anterior").click()
            check(f"{scheme} changing month clears the detail", panel.count() == 0)
            ctx.close()

        for width, scheme in ((320, "dark"), (390, "light")):
            ctx, page = open_page("/?s=normal#/mes", width, color_scheme=scheme, reduced_motion="reduce")
            row = page.locator(".board section").filter(has=page.locator("#latest")).locator("button.row").first
            row.click()
            dialog = page.get_by_role("dialog")
            dialog.wait_for()
            check(f"{width} opens the existing mobile detail with no overflow",
                  dialog.get_by_role("button", name="Editar", exact=True).is_visible()
                  and row.get_attribute("aria-expanded") is None
                  and page.evaluate("document.documentElement.scrollWidth <= innerWidth"))
            page.keyboard.press("Escape")
            dialog.wait_for(state="detached")
            check(f"{width} closing restores focus", row.evaluate("e => e === document.activeElement"))
            ctx.close()

        ctx, page = open_page("/?s=vacio#/mes", 1440)
        check("empty month has no selectable payments", page.locator(".side button.row").count() == 0
              and page.get_by_text("Aquí irán saliendo los pagos del mes.").is_visible())
        ctx.close()

        ctx, page = open_page("/?s=guardar#/mes", 1440, expected=True)
        row = page.locator(".side button.row").first
        row.click()
        page.get_by_role("button", name="Borrar", exact=True).click()
        page.get_by_text("No se ha podido guardar.", exact=False).wait_for()
        check("failed deletion keeps the selected payment and allows retry",
              row.get_attribute("aria-expanded") == "true"
              and page.get_by_role("button", name="Borrar", exact=True).is_enabled())
        ctx.close()

    parts = {"start": start, "questions": questions, "review": review_and_setup, "hidden": hidden, "rest": rest, "received": received, "bill": bill, "balance": balance, "blockers": blockers, "payroll": payroll, "default": default, "cobro": cobro, "house": house, "consumir": consumir, "methods": methods, "personal-month": personal_month, "month-selection": month_selection}
    for name in sys.argv[2:] or parts: parts[name]()
    browser.close()

for x in dict.fromkeys(problems): print(x)
print(f"{len(failed)} failed, {len(problems)} console problems")
sys.exit(1 if failed or problems else 0)
