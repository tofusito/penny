"""The whole app in a browser against the real server, loaded with tests/demo.py. Made-up data only.
The server runs with APP_DEV=1 and the demo keys:  python e2e.py http://127.0.0.1:PORT OUT_DIR [shots|flows]
Each part needs its own empty server, so both can run at the same time."""
import json, pathlib, re, subprocess, sys, urllib.request
from playwright.sync_api import sync_playwright

base, out = sys.argv[1], pathlib.Path(sys.argv[2])
out.mkdir(parents=True, exist_ok=True)
root = pathlib.Path(__file__).resolve().parents[2]
part = sys.argv[3] if len(sys.argv) > 3 else ""
failed, problems = [], []


def check(name, ok, detail=""):
    print(("ok   " if ok else "FAIL ") + name + ("" if ok else f"  [{detail}]"))
    if not ok:
        failed.append(name)


def get(path):
    return json.load(urllib.request.urlopen(base + "/api" + path, timeout=10))


def euros(c):
    return f"{abs(c) // 100:,}".replace(",", ".") + f",{abs(c) % 100:02} €"


subprocess.run([sys.executable, "-I", str(root / "tests/demo.py"), base], check=True)
NOW = "2026-12"

with sync_playwright() as p:
    browser = p.chromium.launch()

    def new(width=390, theme="light", **kw):
        phone = width < 600
        ctx = browser.new_context(viewport={"width": width, "height": 844 if phone else 900}, device_scale_factor=2 if phone else 1,
                                  is_mobile=phone, has_touch=phone, color_scheme=theme, locale="es-ES", timezone_id="Europe/Madrid", **kw)
        page = ctx.new_page()
        page.set_default_timeout(6000)
        page.on("console", lambda m: m.type in ("error", "warning") and problems.append(m.text))
        page.on("pageerror", lambda e: problems.append(str(e)))
        return ctx, page

    def go(page, view):
        page.goto(f"{base}/#/{view}")
        page.reload()
        page.wait_for_load_state("networkidle")
        page.wait_for_timeout(1100)

    def settle(page):
        page.wait_for_load_state("networkidle")
        page.wait_for_timeout(300)

    def shots():
        for width, theme in ((390, "light"), (390, "dark"), (1440, "light"), (1440, "dark")):
            ctx, page = new(width, theme)
            for view in ("mes", "bolsillos", "bolsillos/ocio", "historial", "revisar", "ajustes"):
                go(page, view)
                wide = page.evaluate("document.documentElement.scrollWidth - innerWidth")
                check(f"{width} {theme} {view} fits", wide <= 0, wide)
                page.screenshot(path=str(out / f"{view.replace('/', '-')}-{width}-{theme}.png"))
            ctx.close()

        # A short walk for the video, on a calm path.
        ctx, page = new(record_video_dir=str(out / "video"), record_video_size={"width": 390, "height": 844})
        page.goto(base + "/#/mes")
        page.wait_for_timeout(2600)
        page.locator(".tab-bolsillos").click()
        page.wait_for_timeout(1800)
        page.locator(".pocket.c-comida").click()
        page.wait_for_timeout(2000)
        page.locator(".tab-historial").click()
        page.wait_for_timeout(1800)
        page.mouse.wheel(0, 500)
        page.wait_for_timeout(1500)
        ctx.close()

    def flows():
        ctx, page = new()
        m = get(f"/month/{NOW}")
        go(page, "mes")
        check("main figure is what the server says", euros(m["left_cents"]) in page.locator(".hero").inner_text().replace("\xa0", " "), page.locator(".hero").inner_text())
        go(page, "bolsillos")
        text = page.locator(".pockets").inner_text().replace("\xa0", " ")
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
            elif ask.startswith("¿Qué parte"):
                page.locator("input[name=mine]").fill("7,00")
                page.get_by_role("button", name="Guardar mi parte").click()
            else:
                page.get_by_role("button", name="Compras", exact=True).or_(page.locator(".proposal")).first.click()
            settle(page)
            check(f"answered: {ask}", get("/review") != before)
        check("six kinds of question", len(set(asked)) == 6, set(asked))
        check("queue ends", "Todo al día" in page.locator("main").inner_text() and get("/review") == [], len(get("/review")))

        # By hand: add a shared payment, edit it, delete it and take it back.
        before = get(f"/month/{NOW}")["spent_cents"]
        spent = lambda: get(f"/month/{NOW}")["spent_cents"] - before
        go(page, "mes")
        page.get_by_role("button", name="Añadir pago").first.click()
        sheet = page.locator("dialog")
        sheet.get_by_label("Importe").fill("40,00")
        sheet.get_by_label("Comercio", exact=True).fill("Merienda Inventada")
        sheet.locator("input[name=date]").fill("2026-12-22")
        sheet.locator("select[name=category]").select_option("comida")
        sheet.get_by_label("Es un gasto compartido").check()
        sheet.locator("input[name=mine]").fill("10,00")
        page.evaluate("() => { const f = document.querySelector('dialog form'); f.requestSubmit(); f.requestSubmit(); }")
        settle(page)
        check("a double tap saves once and only the person's part counts", spent() == 1000, spent())
        row = page.get_by_role("button", name=re.compile("Merienda Inventada"))
        row.click()
        page.get_by_role("button", name="Editar").click()
        settle(page)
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

        # Settings: an earlier month keeps its plan, a new card includes what it had paid.
        old = get("/month/2026-11")["left_cents"]
        left = get(f"/month/{NOW}")["left_cents"]
        go(page, "ajustes")
        page.locator("input[name=salary]").fill("2.380,00")
        page.get_by_role("button", name="Guardar desde diciembre").click()
        settle(page)
        check("new salary moves this month", get(f"/month/{NOW}")["left_cents"] - left == 10000)
        check("and not the one before", get("/month/2026-11")["left_cents"] == old)
        page.get_by_role("button", name="Añadir tarjeta").click()
        sheet.get_by_label("Nombre").fill("Nueva")
        sheet.get_by_label("Últimas 4 cifras").fill("9999")
        sheet.get_by_role("button", name="Guardar tarjeta").click()
        settle(page)
        foreign = next(x for x in get(f"/payments?month={NOW}&q=ajena")["items"])
        check("adding the card includes its payment", foreign["excluded"] is None, foreign)
        ctx.close()

    if part != "flows":
        shots()
    if part != "shots":
        flows()
    browser.close()

for x in dict.fromkeys(problems):
    print("console:", x)
print(f"{len(failed)} failed")
sys.exit(1 if failed or problems else 0)
