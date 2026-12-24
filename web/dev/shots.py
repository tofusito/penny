"""Screenshots of every view and state, failing on console errors, overflow or clipped figures.
Run with dev/server.mjs up: python -I dev/shots.py http://127.0.0.1:PORT OUT_DIR [390-dark [0/3]]"""
import re, sys, pathlib
from playwright.sync_api import sync_playwright

base, out = sys.argv[1], pathlib.Path(sys.argv[2]); out.mkdir(parents=True, exist_ok=True)
problems, count = [], 0
VIEWS = {"mes": "#/mes", "bolsillos": "#/bolsillos", "bolsillo-super": "#/bolsillos/super", "historial": "#/historial", "ano": "#/ano", "ano-super": "#/ano/super", "inversiones": "#/inversiones", "ahorro": "#/ahorro", "revisar": "#/revisar", "ajustes": "#/ajustes"}
STATES = [("normal", v) for v in VIEWS] + [("vacio", v) for v in VIEWS if v != "bolsillo-super"] + [("largo", v) for v in VIEWS if v != "revisar"] + [("error", v) for v in ("mes", "historial", "ano", "inversiones", "ahorro", "revisar")] + [
    ("negativo", "mes"), ("negativo", "bolsillos"), ("negativo", "ano"), ("negativo", "ahorro"), ("reparto", "mes"), ("sintarjetas", "mes"), ("sintarjetas", "revisar"), ("juntos", "revisar"), ("apretado", "revisar"), ("sintarjetas", "ajustes"), ("devuelto", "mes"), ("devuelto", "bolsillos"), ("devuelto", "ano"), ("caducada", "mes"), ("clave", "mes"), ("undia", "ahorro"), ("uno", "ahorro"), ("corto", "ahorro"), ("singoles", "ahorro"), ("uno", "inversiones"), ("cobros", "mes"), ("cobros", "historial"), ("cobros", "revisar")]
ONLY = sys.argv[3].split(",") if len(sys.argv) > 3 else []  # one width and theme, and one share of the states, so parts can run at the same time
if len(sys.argv) > 4: nth, parts = map(int, sys.argv[4].split("/")); STATES = STATES[nth::parts]

OVERFLOW = """() => { const w = document.documentElement.clientWidth, bad = [];
  if (document.documentElement.scrollWidth > w) bad.push('page ' + document.documentElement.scrollWidth + '>' + w);
  for (const e of document.querySelectorAll('body *')) { const r = e.getBoundingClientRect();
    if (r.width > 1 && !e.closest('.sr, .strip-cats li, .strip-cats button') && (r.right > w + 1 || r.left < -1)) { bad.push(e.tagName + '.' + e.className + ' ' + Math.round(r.right)); break; } }
  for (const e of document.querySelectorAll('.amount > span[aria-hidden], .pocket b, .bubble b, .bubble-name, .coin > span, .unused li span, .row-money, .split b, .account-value, .goal-free b, .purpose > b, dd, td, .share-money, .twin strong, .case strong, .slip-money, .big-money, .mini'))
    if (e.scrollWidth > e.clientWidth + 1 && getComputedStyle(e).display !== 'inline') bad.push('clipped ' + e.tagName + '.' + e.className + ' ' + e.textContent.slice(0, 30));
  // Round things: the text stays inside and no word breaks in two.
  for (const b of document.querySelectorAll('.bubble')) { const c = b.getBoundingClientRect(), r = c.width / 2;
    for (const t of b.querySelectorAll('b, .bubble-name')) { const x = t.getBoundingClientRect();
      if ([[x.left, x.top], [x.right, x.top], [x.left, x.bottom], [x.right, x.bottom]].some(([px, py]) => Math.hypot(px - c.left - r, py - c.top - r) > r + 1)) bad.push('leaves its circle ' + t.textContent); } }
  for (const e of document.querySelectorAll('.bubble-name, .coin > span')) for (const n of e.childNodes) if (n.nodeType === 3)
    for (const m of n.textContent.matchAll(/\\S+/g)) { const q = document.createRange(); q.setStart(n, m.index); q.setEnd(n, m.index + m[0].length);
      if (new Set([...q.getClientRects()].map(x => Math.round(x.top))).size > 1) bad.push('broken word ' + m[0]); }
  return bad.slice(0, 4); }"""

def shot(page, tag, name):
    global count
    page.wait_for_load_state("networkidle"); page.wait_for_timeout(1100)
    for b in page.evaluate(OVERFLOW): problems.append(f"{tag} {name}: {b}")
    if not name: return
    size = page.viewport_size
    if size["width"] < 900 and not name.startswith("hoja"):  # grow the window instead of stitching, so fixed bars stay at the bottom
        page.set_viewport_size({"width": size["width"], "height": max(size["height"], page.evaluate("Math.ceil(Math.max(document.documentElement.scrollHeight, (e => e ? e.scrollHeight + e.getBoundingClientRect().top : 0)(document.querySelector('.board'))))"))})
        page.wait_for_timeout(150)
    page.screenshot(path=str(out / f"{name}-{tag}.png")); count += 1
    page.set_viewport_size(size)

with sync_playwright() as p:
    browser = p.chromium.launch()
    for width in (390, 1440, 320, 360, 430, 600, 768, 899, 900, 1024, 1920):
        for theme in ("light", "dark") if width in (390, 1440) else ("light",):
            if ONLY and f"{width}-{theme}" not in ONLY: continue
            for scen, view in STATES:
                ctx = browser.new_context(viewport={"width": width, "height": 844 if width < 600 else 900}, color_scheme=theme, locale="es-ES", timezone_id="Europe/Madrid")
                page = ctx.new_page(); tag = f"{width}-{'claro' if theme == 'light' else 'oscuro'}"
                expected = scen in ("error", "caducada", "clave")
                page.on("console", lambda m: m.type in ("error", "warning") and not (expected and "Failed to load resource" in m.text) and problems.append(f"{tag} {scen} console: {m.text}"))
                page.on("pageerror", lambda e: problems.append(f"{tag} {scen} pageerror: {e}"))
                page.goto(f"{base}/?s={scen}{VIEWS[view]}")
                shot(page, tag, f"{view}" if scen == "normal" else f"{scen}-{view}")
                if scen == "normal" and view == "inversiones":
                    for name, tag2 in (("Acciones de chips", "hoja-precio"), ("Plan indexado", "hoja-inversion")):
                        page.locator("button.account", has_text=name).click(); shot(page, tag, tag2); page.keyboard.press("Escape")
                    page.locator("button.account", has_text="Acciones de chips").click(); page.get_by_role("button", name="La acción se ha dividido").click(); shot(page, tag, "hoja-division"); page.keyboard.press("Escape")
                    page.locator("button.account", has_text="Fondo nuevo").click(); shot(page, tag, "hoja-esperando")
                    page.get_by_role("button", name="Cambiar participaciones").click(); shot(page, tag, "hoja-esperando-participaciones"); page.keyboard.press("Escape")
                    page.locator("button.account", has_text="Fondo mundial").click(); page.get_by_role("button", name="Cambiar participaciones").click(); shot(page, tag, "hoja-participaciones"); page.keyboard.press("Escape")
                    page.get_by_role("button", name="Añadir inversión").click(); shot(page, tag, "hoja-inversion-nueva"); page.keyboard.press("Escape")
                if scen == "normal" and view == "mes":
                    page.get_by_role("button", name="Abrir la cartera").click(); shot(page, tag, "mes-abierta"); page.locator(".slip.steel button").click(position={"x": 60, "y": 20}); shot(page, tag, "hoja-tarjeta"); page.keyboard.press("Escape"); page.wait_for_timeout(400); page.keyboard.press("Escape")
                if scen == "normal" and view == "ahorro":
                    page.locator("button.account", has_text="Banco del día").click(); shot(page, tag, "hoja-cuenta")
                    page.get_by_role("button", name="Poner saldo real").click(); shot(page, tag, "hoja-saldo"); page.keyboard.press("Escape")
                    page.locator("button.account", has_text="Banco del día").click(); page.get_by_role("button", name="Editar", exact=True).click(); shot(page, tag, "hoja-editar"); page.keyboard.press("Escape")
                    page.get_by_role("button", name="Añadir cuenta").click(); shot(page, tag, "hoja-cuenta-nueva"); page.keyboard.press("Escape")
                    page.get_by_role("button", name="Añadir objetivo").click(); shot(page, tag, "hoja-objetivo-nuevo"); page.keyboard.press("Escape")
                    page.locator("button.goal").first.click(); shot(page, tag, "hoja-objetivo"); page.keyboard.press("Escape")
                    page.get_by_text("Ver todo junto").click(); shot(page, tag, "ahorro-todo")
                    page.get_by_role("button", name="Ocultar cifras").click()
                    for v2 in ("mes", "bolsillos", "historial", "ano", "inversiones", "ahorro", "revisar", "ajustes"):
                        page.goto(f"{base}/#/{v2}"); shot(page, tag, f"oculto-{v2}")
                if scen == "normal" and view == "ano":
                    page.get_by_text("Cifras de cada mes").click(); page.get_by_role("button", name=re.compile("^Ver los .* comercios")).click(); shot(page, tag, "ano-abierto")
                if scen == "normal" and view == "mes":
                    page.get_by_role("button", name="Añadir pago").first.click(); shot(page, tag, "hoja-alta")
                    page.keyboard.press("Escape"); page.locator(".row:not(.to-review, .share)").first.click(); shot(page, tag, "hoja-detalle")
                if scen == "normal" and view == "revisar":
                    # walk the queue so every kind of question gets a picture
                    for i in range(7):
                        row = page.locator(".waiting .row").nth(i)
                        ask = page.locator("#ask").inner_text()
                        key = {"¿Es el mismo pago?": "duplicado", "¿Cuánto fue?": "importe", "¿Cuánto fue en euros?": "cambio", "¿Con qué pagaste?": "tarjeta", "¿Qué parte de la devolución es tuya?": "devolucion", "¿En qué categoría va?": "categoria"}[ask]
                        shot(page, tag, f"revisar-{key}")
                        if key == "categoria": page.get_by_role("button", name=re.compile("^Ver las otras")).click(); shot(page, tag, "revisar-todas")
                        if not row.count(): break
                        row.click(); page.wait_for_timeout(200)
                    page.locator(".coin").first.or_(page.get_by_role("button", name="Toda es mía")).or_(page.get_by_role("button", name="Efectivo")).first.click(); shot(page, tag, "revisar-respondido")
                if scen == "cobros" and view == "mes":
                    page.get_by_role("button", name="Añadir pago").first.click(); page.get_by_role("button", name="Ha entrado").click(); shot(page, tag, "hoja-cobro")
                    page.get_by_role("radio", name="Me pagan su parte").check(); page.locator("input[name=amount]").fill("30"); shot(page, tag, "hoja-cobro-parte")
                    page.locator(".finder .row").first.click(); shot(page, tag, "hoja-cobro-elegida"); page.locator(".sheet").evaluate("e => e.closest('dialog').scrollTo(0, 9999)"); shot(page, tag, "hoja-cobro-final"); page.keyboard.press("Escape")
                if scen == "cobros" and view == "historial":
                    page.locator(".row", has_text="Alba").first.click(); shot(page, tag, "hoja-detalle-parte"); page.keyboard.press("Escape")
                    page.locator(".row", has_text=re.compile("^Cena en La Terraza")).first.click(); shot(page, tag, "hoja-detalle-cena"); page.keyboard.press("Escape")
                    page.get_by_role("button", name="Lo que ha entrado").click(); shot(page, tag, "cobros-entradas")
                ctx.close()
    browser.close()
print(f"{count} screenshots")
for x in dict.fromkeys(problems): print(x)
sys.exit(1 if problems else 0)
