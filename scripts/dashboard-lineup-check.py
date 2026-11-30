"""Checks that the dashboard's rows of siblings keep their shared lines and columns (#522).

Needs Python Playwright (pip install playwright; playwright install chromium) and a Vite
server: npx vite --port 5192 --strictPort. Then: python scripts/dashboard-lineup-check.py
Optional arguments: a base URL (default http://localhost:5192) and the text sizes to check
(default 100,150). Exits 1 when a check fails.

Each page is opened in the 760x600 dashboard preview with ?textscale=<n> (src/dev/textScale.ts):
- every lineup (src/components/lineup.css) on Live, Programs and History keeps its siblings on one
  top and one height and each of their lines on one baseline, the same check
  scripts/hud-layout-check.py makes on the HUD (its LINEUPS script, read from that file);
- Live's stats: in each column every number ends at one x and every unit starts at one x, and each
  HUD pin is centred on its number's line;
- History's session list: the time, km, duration, kcal and km/h start or end at one x in every
  row, the actions end at one x, and on a row's first line the time and stats share a baseline;
- System's switches sit on their codename's line, and opening a More leaves its switch in place;
- no page scrolls sideways.
It is not a project dependency, like scripts/screenshots.py.
"""

import pathlib
import re
import sys
from playwright.sync_api import sync_playwright

BASE = sys.argv[1] if len(sys.argv) > 1 else "http://localhost:5192"
SCALES = [int(s) for s in (sys.argv[2] if len(sys.argv) > 2 else "100,150").split(",")]

HUD_CHECK = (pathlib.Path(__file__).parent / "hud-layout-check.py").read_text(encoding="utf-8")
LINEUPS = re.search(r'LINEUPS = """(.*?)"""', HUD_CHECK, re.S).group(1)

# Half a CSS px in the page's px, plus a device px at a fractional zoom for glyph snapping.
TOL = """const z = parseFloat(document.documentElement.style.zoom || '1');
  const tol = 0.5 * z + (Number.isInteger(z) ? 0 : 1);
  const spread = (vs) => Math.max(...vs) - Math.min(...vs);
  const mid = (e) => { const b = e.getBoundingClientRect(); return (b.top + b.bottom) / 2; };"""

OVERFLOW = """() => {
  const bad = [];
  for (const e of [document.scrollingElement, ...document.querySelectorAll('main, [data-page-scroll], .overflow-y-auto')]) {
    if (e && e.scrollWidth > e.clientWidth + 1) bad.push(`sideways scroll: ${e.tagName}.${String(e.className).slice(0, 30)} ${e.scrollWidth} > ${e.clientWidth}`);
  }
  return bad;
}"""

LIVE_STATS = """() => {
  %s
  const bad = [];
  for (const col of document.querySelectorAll('[data-testid=live-stats] > div')) {
    const rows = [...col.querySelectorAll('[data-stat]')];
    const reads = rows.map((r) => [...r.querySelectorAll('[data-testid=stat-reading] > span')]);
    const ends = reads.map((s) => s[0].getBoundingClientRect().right);
    const units = reads.map((s) => s[1].getBoundingClientRect().left);
    if (spread(ends) > tol) bad.push(`live stats: number edges ${ends.map((v) => v.toFixed(1)).join(', ')}`);
    if (spread(units) > tol) bad.push(`live stats: unit starts ${units.map((v) => v.toFixed(1)).join(', ')}`);
    rows.forEach((r, i) => {
      const pin = r.querySelector('button');
      if (pin && Math.abs(mid(pin) - mid(reads[i][0])) > 1.5 * z) bad.push(`live stats: ${r.dataset.stat} pin ${mid(pin).toFixed(1)} off its number ${mid(reads[i][0]).toFixed(1)}`);
    });
  }
  return bad;
}""" % TOL

HISTORY_LIST = """() => {
  %s
  const bad = [];
  const rows = [...document.querySelectorAll('.session-row')];
  if (rows.length < 3) return [`history: only ${rows.length} rows`];
  const edge = (sel, side) => rows.map((r) => r.querySelector(sel)).filter(Boolean).map((e) => e.getBoundingClientRect()[side]);
  for (const [sel, side] of [['.sr-time', 'left'], ['.sr-km', 'right'], ['.sr-dur', 'right'], ['.sr-kcal', 'right'], ['.sr-kmh', 'right'], ['.sr-act', 'right']]) {
    const xs = edge(sel, side);
    if (spread(xs) > tol) bad.push(`history: ${sel} ${side} edges ${xs.map((v) => v.toFixed(1)).join(', ')}`);
  }
  const base = (e) => { const r = document.createRange(); const t = e.querySelector('.font-digital') || e; r.selectNodeContents(t); return r.getBoundingClientRect().bottom; };
  for (const r of rows) {
    const line1 = ['.sr-km', '.sr-dur', '.sr-kcal', '.sr-kmh'].map((s) => r.querySelector(s));
    const tops = line1.map((e) => e.getBoundingClientRect().top);
    if (spread(tops) > tol) bad.push(`history: a row's stats start at ${tops.map((v) => v.toFixed(1)).join(', ')}`);
    const bs = line1.map(base);
    if (spread(bs) > tol) bad.push(`history: a row's stat baselines ${bs.map((v) => v.toFixed(1)).join(', ')}`);
  }
  return bad;
}""" % TOL

TOGGLES = """async () => {
  %s
  const bad = [];
  const sws = [...document.querySelectorAll('[data-testid=toggle] > [role=switch]')];
  if (sws.length === 0) return ['system: no switches'];
  for (const s of sws) {
    const code = s.parentElement.querySelector('.uppercase');
    if (Math.abs(mid(s) - mid(code)) > tol) bad.push(`system: ${s.getAttribute('aria-label')} switch ${mid(s).toFixed(1)} off its codename ${mid(code).toFixed(1)}`);
  }
  const s = sws.find((w) => [...w.parentElement.querySelectorAll('button')].some((b) => /more/i.test(b.textContent)));
  if (s) {
    const at = () => s.getBoundingClientRect().top - s.parentElement.getBoundingClientRect().top;
    const before = at();
    [...s.parentElement.querySelectorAll('button')].find((b) => /more/i.test(b.textContent)).click();
    await new Promise((r) => setTimeout(r, 200));
    if (Math.abs(at() - before) > tol) bad.push(`system: More moved ${s.getAttribute('aria-label')}'s switch from ${before.toFixed(1)} to ${at().toFixed(1)}`);
  }
  return bad;
}""" % TOL

PAGES = [
    ("Live", "stepmap=closed&hrspark=steady&quota=5", None, [LINEUPS, LIVE_STATS]),
    ("Live", "noprogram", None, [LINEUPS, LIVE_STATS]),
    ("Programs", "", None, [LINEUPS]),
    ("History", "stravatoday=ready", "30 days", [LINEUPS, HISTORY_LIST]),
    ("System", "", None, [TOGGLES]),
]

failures = []
with sync_playwright() as p:
    browser = p.chromium.launch()
    for scale in SCALES:
        for nav, query, click, checks in PAGES:
            ctx = browser.new_context(viewport={"width": 760, "height": 600}, device_scale_factor=2)
            page = ctx.new_page()
            page.goto(f"{BASE}/dashboard-preview.html?textscale={scale}&{query}")
            page.wait_for_selector("nav[aria-label='Sections']")
            page.locator("nav[aria-label='Sections'] button", has_text=nav).first.click()
            if click:
                page.locator(f"button:has-text('{click}')").first.click()
            page.evaluate("document.fonts.ready")
            page.wait_for_timeout(400)
            for js in [OVERFLOW, *checks]:
                for msg in page.evaluate(js):
                    failures.append(f"{nav} ?{query} at {scale} %: {msg}")
            ctx.close()
    browser.close()

for f in failures:
    print("FAIL", f)
print(f"{len(failures)} failures across {len(SCALES)} text sizes and {len(PAGES)} page states")
sys.exit(1 if failures else 0)
