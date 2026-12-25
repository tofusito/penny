"""Focused review walkthrough with screenshots against the local mock server."""
import sys
from pathlib import Path

from playwright.sync_api import expect, sync_playwright

base, output, phase = sys.argv[1:]
out = Path(output)
out.mkdir(parents=True, exist_ok=True)
problems = []

with sync_playwright() as playwright:
    browser = playwright.chromium.launch()
    for width, theme in [(320, "light"), (390, "light"), (390, "dark"), (1440, "light"), (1440, "dark")]:
        context = browser.new_context(
            viewport={"width": width, "height": 844 if width < 900 else 900},
            color_scheme=theme,
            reduced_motion="reduce",
            locale="es-ES",
            timezone_id="Europe/Madrid",
        )
        page = context.new_page()
        page.set_default_timeout(5000)

        def expected_save_error():
            return "pass=save-error" in page.url

        def console_message(message):
            expected = expected_save_error() and "503" in message.text and "Failed to load resource" in message.text
            if message.type in ("warning", "error") and not expected:
                problems.append(message.text)

        def response_received(response):
            expected = expected_save_error() and response.status == 503 and response.url.endswith("/resolve")
            if response.status >= 400 and not expected:
                problems.append(f"{response.status} {response.url}")

        page.on("pageerror", lambda error: problems.append(str(error)))
        page.on("console", console_message)
        page.on("response", response_received)
        page.on("requestfailed", lambda request: problems.append(f"{request.failure} {request.url}"))

        def shot(name):
            page.evaluate("""async () => {
                await document.fonts.ready;
                await Promise.allSettled(document.getAnimations()
                    .filter(animation => Number.isFinite(animation.effect?.getComputedTiming().endTime))
                    .map(animation => animation.finished));
            }""")
            assert page.evaluate("document.documentElement.scrollWidth <= innerWidth"), (name, width, theme)
            page.screenshot(path=str(out / f"{name}-{width}-{theme}.png"), animations="disabled")

        page.goto(f"{base}/?s=normal#/mes")
        entry = page.locator(".to-review")
        expect(entry).to_be_visible()
        expect(page.get_by_role("button", name="Abrir la cartera")).to_be_visible()
        shot("mes")
        entry.focus()
        page.keyboard.press("Enter")
        expect(page.get_by_role("heading", name="Por revisar")).to_be_focused()
        question = page.locator("#ask")
        expect(question).to_be_visible()
        shot("revisar")
        page.locator(".waiting .row", has_text="Papelería Norte").click()
        expect(question).to_be_focused()
        expect(question).to_have_text("¿En qué categoría va?")
        expect(page.locator(".proposal")).to_be_visible()
        shot("propuesta")

        if phase == "despues":
            posts = []
            page.on("request", lambda request: posts.append(request.post_data_json) if request.url.endswith("/resolve") else None)
            remember = page.get_by_role("button", name="Guardar y recordar para este comercio")
            remember.focus()
            page.keyboard.press("Enter")
            expect(page.locator(".last")).to_contain_text("Papelería Norte")
            expect(question).to_be_focused()
            assert question.evaluate("e => e.getBoundingClientRect().top >= document.querySelector('.bar').getBoundingClientRect().bottom")
            assert posts == [{"issue": "category", "category": "compras", "remember": True}], posts
            remembered = page.get_by_role("button", name="Siempre Papelería Norte en Compras")
            expect(remembered).to_have_attribute("aria-pressed", "true")
            expect(remembered).to_have_text("Regla guardada")
            assert remembered.evaluate("""e => getComputedStyle(e).backgroundColor
                === getComputedStyle(document.querySelector(".case .btn.pri")).backgroundColor""")
            shot("resuelto")
            page.goto(f"{base}/?s=normal&pass=once-only#/revisar")
            page.locator(".waiting .row", has_text="Papelería Norte").click()
            page.locator(".proposal").click()
            expect(page.locator(".last")).to_contain_text("Papelería Norte")
            expect(page.get_by_role("button", name="Siempre Papelería Norte en Compras")).to_have_attribute("aria-pressed", "false")
            assert posts[-1] == {"issue": "category", "category": "compras", "remember": False}, posts

        if width == 390 and theme == "light":
            page.goto(f"{base}/?s=normal&pass=save-error#/revisar")
            page.locator(".waiting .row", has_text="Papelería Norte").click()
            page.route("**/resolve", lambda route: route.fulfill(status=503, json={"error": "No se ha podido guardar."}))
            page.locator(".proposal").click()
            expect(page.locator(".case [role=alert]")).to_contain_text("No se ha podido guardar")
            expect(question).to_have_text("¿En qué categoría va?")
            shot("error-guardar")
            page.unroute("**/resolve")
            page.locator(".proposal").click()
            expect(page.locator(".last")).to_contain_text("Papelería Norte")

        page.goto(f"{base}/?s=apretado#/revisar")
        expect(question).to_be_visible()
        shot("texto-largo")
        if phase == "despues" and width == 320:
            def large_amount(route):
                response = route.fetch()
                payments = response.json()
                payments[0]["eur_cents"] = 999_999_999
                route.fulfill(response=response, json=payments)

            page.route("**/api/review", large_amount)
            page.reload()
            expect(page.locator(".case-top strong")).to_contain_text("9.999.999,99")
            shot("importe-largo")
            page.get_by_role("button", name="Ocultar cifras").click()
            expect(page.locator(".case-top strong")).not_to_contain_text("9.999.999")
            page.unroute("**/api/review", large_amount)

        page.goto(f"{base}/?s=vacio#/revisar")
        expect(page.get_by_role("heading", name="Todo al día")).to_be_visible()
        shot("vacio")
        context.close()
    browser.close()

assert not problems, problems
print(f"{phase}: review, keyboard and screenshots passed at 320, 390 and 1440 px")
