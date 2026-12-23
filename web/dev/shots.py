"""Screenshots of every view and state, failing on console errors, overflow or clipped figures.
Run with dev/server.mjs up: python -I dev/shots.py http://127.0.0.1:PORT OUT_DIR"""
import sys, pathlib
from playwright.sync_api import sync_playwright

base, out = sys.argv[1], pathlib.Path(sys.argv[2]); out.mkdir(parents=True, exist_ok=True)
problems, count = [], 0
VIEWS = {"inicio": "#/inicio", "patrimonio": "#/patrimonio", "mes": "#/mes", "bolsillos": "#/bolsillos", "bolsillo-comida": "#/bolsillos/comida", "historial": "#/historial", "revisar": "#/revisar", "ajustes": "#/ajustes"}
STATES = [("normal", v) for v in VIEWS] + [("vacio", v) for v in VIEWS if v != "bolsillo-comida"] + [("negativo", "mes"), ("negativo", "bolsillos"), ("reparto", "mes"), ("error", "mes"), ("error", "historial"), ("error", "revisar"), ("caducada", "mes"), ("clave", "mes"), ("largo", "mes"), ("largo", "bolsillos"), ("largo", "historial"), ("largo", "ajustes"), ("largo", "inicio"), ("largo", "patrimonio"), ("negativo", "inicio"), ("negativo", "patrimonio"), ("undia", "patrimonio"), ("uno", "patrimonio"), ("uno", "inicio"), ("error", "inicio"), ("error", "patrimonio")]

OVERFLOW = """() => { const w = document.documentElement.clientWidth, bad = [];
  if (document.documentElement.scrollWidth > w) bad.push('page ' + document.documentElement.scrollWidth + '>' + w);
  for (const e of document.querySelectorAll('body *')) { const r = e.getBoundingClientRect();
    if (r.width > 1 && !e.closest('.sr, .table-scroll') && (r.right > w + 1 || r.left < -1)) { bad.push(e.tagName + '.' + e.className + ' ' + Math.round(r.right)); break; } }
  for (const e of document.querySelectorAll('.amount > span[aria-hidden], .pocket b, .row-money, .split b, dd, td, .twin strong, .case strong'))
    if (e.scrollWidth > e.clientWidth + 1 && getComputedStyle(e).display !== 'inline') bad.push('clipped ' + e.tagName + '.' + e.className + ' ' + e.textContent.slice(0, 30));
  return bad.slice(0, 4); }"""

def shot(page, tag, name):
    global count
    page.wait_for_load_state("networkidle"); page.wait_for_timeout(1100)
    for b in page.evaluate(OVERFLOW): problems.append(f"{tag} {name}: {b}")
    if not name: return
    size = page.viewport_size
    if not name.startswith("hoja"):  # grow the window instead of stitching, so fixed bars stay at the bottom
        page.set_viewport_size({"width": size["width"], "height": max(size["height"], page.evaluate("document.documentElement.scrollHeight"))})
        page.wait_for_timeout(150)
    page.screenshot(path=str(out / f"{name}-{tag}.png")); count += 1
    page.set_viewport_size(size)

with sync_playwright() as p:
    browser = p.chromium.launch()
    for width in (390, 1440, 320):
        for theme in ("light", "dark") if width != 320 else ("light",):
            for scen, view in STATES:
                ctx = browser.new_context(viewport={"width": width, "height": 844 if width < 600 else 900}, color_scheme=theme, locale="es-ES", timezone_id="Europe/Madrid")
                page = ctx.new_page(); tag = f"{width}-{'claro' if theme == 'light' else 'oscuro'}"
                expected = scen in ("error", "caducada", "clave")
                page.on("console", lambda m: m.type in ("error", "warning") and not (expected and "Failed to load resource" in m.text) and problems.append(f"{tag} {scen} console: {m.text}"))
                page.on("pageerror", lambda e: problems.append(f"{tag} {scen} pageerror: {e}"))
                page.goto(f"{base}/?s={scen}{VIEWS[view]}")
                shot(page, tag, f"{view}" if scen == "normal" else f"{scen}-{view}")
                if scen == "normal" and view == "patrimonio":
                    for name, tag2 in (("Banco del día a día", "hoja-cuenta"), ("Acciones de chips", "hoja-precio"), ("Plan indexado", "hoja-inversion")):
                        page.locator("button.account", has_text=name).click(); shot(page, tag, tag2); page.keyboard.press("Escape")
                    page.locator("button.account", has_text="Acciones de chips").click(); page.get_by_role("button", name="La acción se ha dividido").click(); shot(page, tag, "hoja-division"); page.keyboard.press("Escape")
                    page.locator("button.account", has_text="Fondo nuevo").click(); shot(page, tag, "hoja-esperando")
                    page.get_by_role("button", name="Cambiar participaciones").click(); shot(page, tag, "hoja-esperando-participaciones"); page.keyboard.press("Escape")
                    page.locator("button.account", has_text="Fondo mundial").click(); page.get_by_role("button", name="Cambiar participaciones").click(); shot(page, tag, "hoja-participaciones"); page.keyboard.press("Escape")
                    page.locator("button.account", has_text="Banco").click(); page.get_by_role("button", name="Poner saldo real").click(); shot(page, tag, "hoja-saldo"); page.keyboard.press("Escape")
                    page.locator("button.account", has_text="Banco").click(); page.get_by_role("button", name="Editar", exact=True).click(); shot(page, tag, "hoja-editar"); page.keyboard.press("Escape")
                    page.get_by_role("button", name="Añadir cuenta").click(); shot(page, tag, "hoja-cuenta-nueva")
                    page.locator("dialog select").select_option("investment"); shot(page, tag, "hoja-inversion-nueva"); page.keyboard.press("Escape")
                    page.get_by_role("button", name="Ocultar cifras").click()
                    for v2 in ("inicio", "patrimonio", "mes", "bolsillos", "historial", "revisar", "ajustes"):
                        page.goto(f"{base}/#/{v2}"); shot(page, tag, f"oculto-{v2}")
                if scen == "normal" and view == "mes":
                    page.get_by_role("button", name="Añadir pago").first.click(); shot(page, tag, "hoja-alta")
                    page.keyboard.press("Escape"); page.locator(".row").first.click(); shot(page, tag, "hoja-detalle")
                if scen == "normal" and view == "revisar":
                    # walk the queue so every kind of question gets a picture
                    for _ in range(7):
                        later = page.get_by_role("button", name="Dejar para luego")
                        ask = page.locator("#ask").inner_text()
                        key = {"¿Es el mismo pago?": "duplicado", "¿Cuánto fue?": "importe", "¿Cuánto fue en euros?": "cambio", "¿Con qué pagaste?": "tarjeta", "¿Qué parte de la devolución es tuya?": "devolucion", "¿A qué bolsillo va?": "categoria"}[ask]
                        shot(page, tag, f"revisar-{key}")
                        if not later.count(): break
                        later.click(); page.wait_for_timeout(200)
                ctx.close()
    browser.close()
print(f"{count} screenshots")
for x in dict.fromkeys(problems): print(x)
sys.exit(1 if problems else 0)
