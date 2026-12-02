"""Checks that the dashboard's rows of siblings keep their shared lines and columns (#522).

Needs Python Playwright (pip install playwright; playwright install chromium) and a Vite
server: npx vite --port 5192 --strictPort. Then: python scripts/dashboard-lineup-check.py
Optional arguments: a base URL (default http://localhost:5192) and the text sizes to check
(default 100,150). Exits 1 when a check fails.

Each page is opened in the 760x600 dashboard preview with ?textscale=<n> (src/dev/textScale.ts):
- every lineup and wrap row (src/components/lineup.css) on Live, Programs and History keeps the
  siblings of each row on one top and one height, each of their lines on one baseline and their
  words inside them, and every row of a wrap row meets both its edges, the same check
  scripts/hud-layout-check.py makes on the HUD (its LINEUPS script, read from that file);
- Live's stats: in each column every number ends at one x and every unit starts at one x, and each
  HUD pin is centred on its number's line;
- History's session list: the time, km, duration, kcal, km/h and climb start or end at one x in
  every row, the actions end at one x, and on a row's first line the time and stats (with the climb
  at 100 %) share a baseline;
- System's switches sit on their codename's line, and opening a More leaves its switch in place;
- the HUD settings page's widget lists: names, HUD labels and buttons start or end at one x in the
  header and every row, and a HUD label sits on its codename's baseline;
- System: the limit fields of a row start each line (label, input, status, hint) at one y; a
  codename header's trailing action (Forget all, LOCKED ON TOP, START FRESH) sits on the first
  line's baseline; GROUND_TRUTH's points start each column at one x, share each card's label and
  value baselines and end RUN at one x; shortcut rows (keys, ADD) and permission rows (OPEN
  SETTINGS) sit on the name's baseline, and ADD ends at one x;
- the nav rail (with labels, 100 %): every label and the link's plain line start at one x;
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
  for (const [sel, side] of [['.sr-time', 'left'], ['.sr-km', 'right'], ['.sr-dur', 'right'], ['.sr-kcal', 'right'], ['.sr-kmh', 'right'], ['.sr-climb', 'right'], ['.sr-act', 'right']]) {
    const xs = edge(sel, side);
    if (spread(xs) > tol) bad.push(`history: ${sel} ${side} edges ${xs.map((v) => v.toFixed(1)).join(', ')}`);
  }
  const base = (e) => { const r = document.createRange(); const t = e.querySelector('.font-digital') || e; r.selectNodeContents(t); return r.getBoundingClientRect().bottom; };
  for (const r of rows) {
    // Roomy (the list 560 px wide or more, 100 %% text): ALTITUDE_GAIN shares the stats' first line.
    const roomy = document.querySelector('.session-list').getBoundingClientRect().width >= 560 * z;
    const line1 = ['.sr-km', '.sr-dur', '.sr-kcal', '.sr-kmh', ...(roomy ? ['.sr-climb'] : [])].map((s) => r.querySelector(s)).filter(Boolean);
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

# A text's baseline: a zero-size inline-block probe put before its first character sits on it.
BL = """const bl = (el) => {
    const w = document.createTreeWalker(el, NodeFilter.SHOW_TEXT, { acceptNode: (n) => (n.textContent.trim() ? 1 : 3) });
    const t = w.nextNode();
    if (!t) return null;
    const s = document.createElement('span');
    t.parentNode.insertBefore(s, t);
    s.appendChild(t);
    const p = document.createElement('span');
    p.style.cssText = 'display:inline-block;width:0;height:0;vertical-align:baseline';
    s.insertBefore(p, s.firstChild);
    const y = p.getBoundingClientRect().top;
    p.remove();
    s.replaceWith(t);
    return y;
  };
  const fmt = (vs) => vs.map((v) => v.toFixed(1)).join(', ');
  const edge = (els, side) => els.filter(Boolean).map((e) => e.getBoundingClientRect()[side]);"""

HUD_LISTS = """() => {
  %s
  %s
  const bad = [];
  for (const id of ['hud-list-pinned', 'hud-list-available']) {
    const list = document.querySelector(`[data-testid=${id}]`);
    if (!list) { bad.push(`hud: no ${id}`); continue; }
    const head = list.firstElementChild;
    const rows = [...list.querySelectorAll('li')].map((li) => li.querySelector('button.grid') ?? li);
    const names = rows.map((r) => r.querySelector('.uppercase'));
    const shorts = rows.map((r) => r.querySelector('[data-testid=hud-short]'));
    const lefts = edge([head.children[0], ...names], 'left');
    if (spread(lefts) > tol) bad.push(`hud ${id}: name starts ${fmt(lefts)}`);
    const rights = edge([head.children[1], ...shorts.filter((s) => s.textContent)], 'right');
    if (spread(rights) > tol) bad.push(`hud ${id}: HUD label ends ${fmt(rights)}`);
    rows.forEach((r, i) => {
      if (!shorts[i].textContent) return;
      if (Math.abs(bl(names[i]) - bl(shorts[i])) > tol) bad.push(`hud ${id}: ${names[i].textContent} label off its codename's baseline`);
    });
    if (id === 'hud-list-pinned') {
      const groups = rows.map((r) => r.querySelector('[aria-label=Remove]')?.parentElement);
      const ends = edge(groups, 'right');
      if (spread(ends) > tol) bad.push(`hud ${id}: buttons end ${fmt(ends)}`);
      groups.forEach((g, i) => {
        if (g && Math.abs(mid(g) - (bl(names[i]) - 4 * z)) > 3 * z) bad.push(`hud ${id}: ${names[i].textContent} buttons off its codename's line`);
      });
    }
  }
  return bad;
}""" % (TOL, BL)

# DECK: the limits and GROUND_TRUTH's points (details opened).
DECK = """async () => {
  %s
  %s
  const bad = [];
  [...document.querySelectorAll('button')].find((b) => /GROUND_TRUTH details/.test(b.textContent) && b.getAttribute('aria-expanded') === 'false')?.click();
  await new Promise((r) => setTimeout(r, 300));
  for (const lineup of document.querySelectorAll('[data-testid=treadmill-limits]')) {
    const items = [...lineup.children];
    for (let line = 0; line < 4; line++) {
      const tops = items.map((it) => it.children[line]).filter((e) => e.getBoundingClientRect().height > 0).map((e) => e.getBoundingClientRect().top);
      if (tops.length === items.length && spread(tops) > tol) bad.push(`limits: line ${line + 1} starts at ${fmt(tops)}`);
    }
  }
  const cards = [...document.querySelectorAll('[data-testid=point-card]')];
  if (cards.length < 2) bad.push(`points: only ${cards.length} cards`);
  const tiles = cards.map((c) => [...c.children].filter((t) => t.children.length >= 2 && /^(SPEED|STRIDE|FACTOR|RUNS)$/.test(t.firstElementChild.textContent)));
  for (let col = 0; col < 4; col++) {
    const xs = tiles.map((t) => t[col]).filter(Boolean).map((t) => t.getBoundingClientRect().left);
    if (spread(xs) > tol) bad.push(`points: column ${col + 1} starts at ${fmt(xs)}`);
  }
  tiles.forEach((t) => {
    for (const line of [0, 1]) {
      const bs = t.map((x) => bl(x.children[line]));
      if (spread(bs) > tol) bad.push(`points: a card's line ${line + 1} baselines ${fmt(bs)}`);
    }
  });
  const runs = cards.map((c) => [...c.querySelectorAll('button')].find((b) => /RUN/.test(b.textContent))).filter(Boolean);
  const runEnds = edge(runs, 'right');
  if (spread(runEnds) > tol) bad.push(`points: RUN ends at ${fmt(runEnds)}`);
  return bad;
}""" % (TOL, BL)

# System's codename headers with a trailing action: the action on the first line's baseline.
HEADERS = """() => {
  %s
  %s
  const bad = [];
  if (!document.querySelector('[data-testid=header-with-action]')) bad.push('headers: none with an action');
  for (const h of document.querySelectorAll('[data-testid=header-with-action]')) {
    const action = h.lastElementChild;
    if (action === h.children[1] || getComputedStyle(action).gridColumnStart !== '2') continue;
    if (Math.abs(bl(action) - bl(h.firstElementChild)) > tol) bad.push(`header: ${action.textContent.trim()} off ${h.firstElementChild.textContent.trim()}'s baseline`);
  }
  return bad;
}""" % (TOL, BL)

# CORE on a Mac with a changed shortcut: shortcut and permission rows share their first baseline.
CORE = """() => {
  %s
  %s
  const bad = [];
  const rows = [...document.querySelectorAll('[data-testid=shortcut-row]')];
  if (rows.length < 5) bad.push(`shortcuts: only ${rows.length} rows`);
  for (const r of rows) {
    const name = r.firstElementChild;
    const keys = r.children[1];
    const add = [...r.children].find((c) => c.tagName === 'BUTTON');
    // Narrow (150 %% text), the keys take a line of their own; ADD stays on the name's line.
    const keysOnLine1 = getComputedStyle(keys).gridRowStart === '1';
    for (const e of [keysOnLine1 && keys, add].filter(Boolean)) {
      if (Math.abs(bl(e) - bl(name)) > tol) bad.push(`shortcuts: ${name.textContent} ${e.textContent.trim().slice(0, 12)} off the name's baseline`);
    }
  }
  const adds = edge(rows.map((r) => [...r.children].find((c) => c.tagName === 'BUTTON')), 'right');
  if (spread(adds) > tol) bad.push(`shortcuts: ADD ends at ${fmt(adds)}`);
  for (const r of document.querySelectorAll('[data-testid=permission-row]')) {
    const name = r.querySelector('span');
    const open = [...r.querySelectorAll('button')].find((b) => /open settings/i.test(b.textContent));
    if (Math.abs(bl(open) - bl(name)) > tol) bad.push(`permissions: ${name.textContent} OPEN SETTINGS off the name's baseline`);
  }
  return bad;
}""" % (TOL, BL)

# The rail with labels (100 %): every label and the link's plain line start at one x.
RAIL = """() => {
  %s
  const bad = [];
  const rail = document.querySelector('[data-testid=rail]');
  if (rail.getBoundingClientRect().width < 100) return bad;
  const texts = [...rail.querySelectorAll('.dash-rail-item .dash-rail-text')].filter((t) => getComputedStyle(t).position !== 'absolute' && t.getBoundingClientRect().width > 1);
  const xs = texts.map((t) => t.getBoundingClientRect().left);
  if (texts.length < 7) bad.push(`rail: only ${texts.length} labels`);
  if (spread(xs) > tol) bad.push(`rail: labels start at ${xs.map((v) => v.toFixed(1)).join(', ')}`);
  return bad;
}""" % TOL

PAGES = [
    ("Live", "stepmap=closed&hrspark=steady&quota=5", None, [LINEUPS, LIVE_STATS, RAIL]),
    ("Live", "noprogram", None, [LINEUPS, LIVE_STATS]),
    ("Programs", "", None, [LINEUPS]),
    # The wrap rows: FIT_TO_DECK's rows, and the calibration offer over the Live page.
    ("Programs", "stridefit=4.5", None, [LINEUPS]),
    ("Live", "caloffer&noprogram", None, [LINEUPS]),
    ("History", "stravatoday=ready", "30 days", [LINEUPS, HISTORY_LIST]),
    ("HUD", "", None, [HUD_LISTS]),
    ("System", "", None, [TOGGLES]),
    ("System", "calwizard=oldpoint&guided", None, [DECK, HEADERS]),
    ("System", "mac&shortcuts=changed&deckprofile", "CORE", [CORE, HEADERS]),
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
