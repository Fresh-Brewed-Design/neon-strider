"""Shows which screens a branch changes: every view rendered from two servers, side by side where they differ.

A report, not a gate: nothing is stored between runs and nothing fails. Run it before showing or
pushing a UI change, to see every screen the change moved, including ones it was not meant to.

Needs Python Playwright and Pillow (pip install playwright pillow; playwright install chromium)
and two Vite servers: one from a checkout of main, one from the branch.
  python scripts/layout-diff.py http://localhost:5191 http://localhost:5192 out-folder [sizes]
Sizes default to 100,150,225 (the Windows text sizes, src/dev/textScale.ts).

Dashboard views are the ones scripts/text-scale-check.py lists, each scrolled through its whole
page; HUD views are the states below. For each view that differs it writes
<out>/<view>-<size>.png (main on the left, the branch on the right, changed rows marked in the
gutter) and lists it in <out>/index.html. Views that match pixel for pixel are only counted.
It is not a project dependency, like scripts/screenshots.py.
"""
import html
import importlib.util
import sys
from io import BytesIO
from pathlib import Path

from PIL import Image, ImageChops
from playwright.sync_api import sync_playwright

if len(sys.argv) < 4:
    sys.exit(__doc__)
MAIN, BRANCH, OUT = sys.argv[1], sys.argv[2], Path(sys.argv[3])
SCALES = [int(v) for v in sys.argv[4].split(",")] if len(sys.argv) > 4 else [100, 150, 225]

# The dashboard's views come from the text-scale check, so the two never list different screens.
_spec = importlib.util.spec_from_file_location("text_scale_check", Path(__file__).with_name("text-scale-check.py"))
_saved_argv, sys.argv = sys.argv, sys.argv[:1]
_tsc = importlib.util.module_from_spec(_spec)
_spec.loader.exec_module(_tsc)
sys.argv = _saved_argv

# (name, hud-preview flags): the panel, both strips and each kind of card.
HUD_VIEWS = [
    ("hud-running", ""),
    ("hud-idle", "idle"),
    ("hud-noprogram", "noprogram"),
    ("hud-program-ready", "program=ready"),
    ("hud-program-resting", "program=resting"),
    ("hud-program-paused", "program=paused"),
    ("hud-minified", "minified"),
    ("hud-minified-resting", "minified&program=resting"),
    ("hud-strip", "stasis=strip"),
    ("hud-strip-paused", "stasis=strip&deck=paused"),
    ("hud-strip-seated", "stasis=strip&seated"),
    ("hud-offline", "offline"),
    ("hud-reconnecting", "link=reconnecting"),
    ("hud-decknote", "decknote=refused"),
    ("hud-toasts", "toasts"),
    ("hud-eyebreak", "eyebreak=break"),
    ("hud-eyebreak-upcoming", "eyebreak=upcoming"),
    ("hud-walkaway", "walkaway=warning"),
    ("hud-weekly", "weekly"),
    ("hud-seated-many", "seated=many"),
    ("hud-hrzone", "hrzone=in"),
    ("hud-update", "update=available"),
]

# Scrolls the page's own scrolling box to a fraction of its range and says how tall that range is.
SCROLL_TO = """(part) => {
  let box = null;
  for (const e of document.querySelectorAll("#root *")) {
    const o = getComputedStyle(e).overflowY;
    if ((o === "auto" || o === "scroll") && e.scrollHeight > e.clientHeight + 4 && (!box || e.clientHeight > box.clientHeight)) box = e;
  }
  if (!box) return 0;
  box.scrollTop = part * (box.scrollHeight - box.clientHeight);
  return box.scrollHeight - box.clientHeight;
}"""


def dashboard_shots(page, base, scale, nav, flags, press):
    """The view's page from top to bottom, one capture per window height of scroll."""
    _tsc.BASE = base
    _tsc.open_view(page, scale, nav, flags, press)
    span = page.evaluate(SCROLL_TO, 0)
    steps = max(1, min(6, round(span / 500) + 1))
    shots = []
    for i in range(steps):
        page.evaluate(SCROLL_TO, i / (steps - 1) if steps > 1 else 0)
        page.wait_for_timeout(150)
        shots.append(Image.open(BytesIO(page.screenshot())).convert("RGB"))
    return shots


def hud_shots(page, base, scale, flags):
    page.goto(f"{base}/hud-preview.html?textscale={scale}&{flags}")
    page.wait_for_selector("#root", state="attached")
    page.evaluate("document.fonts.ready")
    page.wait_for_timeout(700)
    return [Image.open(BytesIO(page.screenshot())).convert("RGB")]


def side_by_side(a, b):
    """Main left, branch right; a red tick in the gutter beside every row of pixels that differs."""
    h = max(a.height, b.height)
    gutter = 24
    sheet = Image.new("RGB", (a.width + gutter + b.width, h), (24, 24, 24))
    sheet.paste(a, (0, 0))
    sheet.paste(b, (a.width + gutter, 0))
    if a.size == b.size:
        diff = ImageChops.difference(a, b).convert("L").point(lambda v: 255 if v > 8 else 0)
        rows = diff.resize((1, h), Image.Resampling.BOX).load()
        for y in range(h):
            if rows[0, y]:
                for x in range(a.width + 4, a.width + gutter - 4):
                    sheet.putpixel((x, y), (255, 40, 40))
    return sheet


def differs(a, b):
    if a.size != b.size:
        return True
    # Ignore anti-aliasing noise: a pair differs when some pixel moves by more than 8 levels.
    return ImageChops.difference(a, b).convert("L").point(lambda v: 255 if v > 8 else 0).getbbox() is not None


def main():
    sys.stdout.reconfigure(encoding="utf-8")
    OUT.mkdir(parents=True, exist_ok=True)
    changed, same = [], 0
    with sync_playwright() as p:
        browser = p.chromium.launch()
        dash = browser.new_context(viewport={"width": 760, "height": 600}, device_scale_factor=2).new_page()
        # The HUD preview at the overlay's own width; tall enough for the panel with a card over it.
        hud = browser.new_context(viewport={"width": 340, "height": 760}, device_scale_factor=2).new_page()
        jobs = [(name, lambda base, s, nav=nav, flags=flags, press=press: dashboard_shots(dash, base, s, nav, flags, press)) for name, nav, flags, press in _tsc.VIEWS]
        jobs += [(name, lambda base, s, flags=flags: hud_shots(hud, base, s, flags)) for name, flags in HUD_VIEWS]
        for scale in SCALES:
            for name, shoot in jobs:
                before, after = shoot(MAIN, scale), shoot(BRANCH, scale)
                pairs = list(zip(before, after))
                if len(before) != len(after) or any(differs(a, b) for a, b in pairs):
                    for i, (a, b) in enumerate(pairs):
                        if len(before) != len(after) or differs(a, b):
                            file = f"{name}-{scale}{'' if len(pairs) == 1 else f'-{i + 1}'}.png"
                            side_by_side(a, b).save(OUT / file)
                            changed.append((name, scale, file))
                    print(f"{scale:>3} % {name:<24} CHANGED")
                else:
                    same += 1
                    print(f"{scale:>3} % {name:<24} same")
        browser.close()
    rows = "\n".join(
        f'<h2>{html.escape(name)} at {scale} %</h2><p>main on the left, the branch on the right</p><img src="{html.escape(file)}" style="max-width:100%">'
        for name, scale, file in changed
    )
    (OUT / "index.html").write_text(
        f"<!doctype html><meta charset=utf-8><title>Layout diff</title><body style='background:#111;color:#ddd;font-family:sans-serif'>"
        f"<h1>{len({(n, s) for n, s, _ in changed})} views changed, {same} the same</h1>{rows}</body>",
        encoding="utf-8",
    )
    print(f"{len({(n, s) for n, s, _ in changed})} view(s) changed, {same} the same; open {OUT / 'index.html'}")


if __name__ == "__main__":
    main()
