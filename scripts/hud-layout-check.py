"""Checks that the HUD keeps its controls in place across states at the Windows text sizes.

Needs Python Playwright (pip install playwright; playwright install chromium) and a Vite
server: npx vite --port 5192 --strictPort. Then: python scripts/hud-layout-check.py
Optional arguments: a base URL (default http://localhost:5192) and the text sizes to check
(default 100,110,125,135,150,175,200,225). Exits 1 when a check fails.

Each state is opened in the 340 px wide HUD preview with ?textscale=<n> (src/dev/textScale.ts):
- the header has one height in every link and belt state, in the whole panel, the strip and
  the running strip (#420);
- ENGAGE has one place in the strip whatever its stat slot shows: TODAY, a program's rest, a
  folded ATROPHY_WARNING or the STASIS clock (#436);
- after a refused press on the strip, its note stays under the header and beside ENGAGE, and
  ENGAGE stays where it was (#435).
- the strip and the running strip never scroll sideways, every button stays inside the panel
  and keeps its words inside itself, and the program line hides whole lines, never half of
  one (#443);
- the size button, the panel's turned-down top-right corner, holds a 24 px square of clickable
  area after the clip-path in the whole panel and both strips, the status word and the logo end
  left of its hit box, and the header keeps the height and status baseline it had with the
  bordered button;
- a deck that is off (standby) hides the HUD in every view;
- at 100 % and 150 %, every row of siblings built as a lineup (src/components/lineup.css: the
  transport row, the steppers, NEXT / PASS / END, the RUN PROGRAM tiles, card action rows, the
  running strip's buttons, the stat cells) keeps its siblings on one top and one height, each of
  their lines on one baseline, and every sibling's words inside it (#522), and so does every
  wrap row, each of its rows meeting both its edges;
- at 100 % and 150 %, in a bottom corner, the belt controls keep their place while the link drops
  and comes back, a status line comes and goes, and the program walks, pauses, waits or ends;
  and in a bottom and a top corner they keep it when a deck note shows.
It is not a project dependency, like scripts/screenshots.py.
"""
import sys
from playwright.sync_api import sync_playwright

BASE = sys.argv[1] if len(sys.argv) > 1 else "http://localhost:5192"
SCALES = [int(v) for v in sys.argv[2].split(",")] if len(sys.argv) > 2 else [100, 110, 125, 135, 150, 175, 200, 225]

# Every word the header's chip takes in the preview.
HEADER_STATES = {
    "RUNNING": "",
    "SPIN-UP": "status=countdown",
    "SPIN-DOWN": "status=stopping",
    "STASIS": "program=paused",
    "GO wait": "program=ready",
    "STANDBY": "idle",
    "STATE ?9": "status=9",
    "RELINK": "link=reconnecting",
    "LINKING": "link=connecting",
    "NO_CARRIER": "link=failed",
    "NO SIGNAL": "link=nodata",
    "SCANNING": "link=scanning",
    "BT OFF": "link=bt-off",
}
VIEWS = {"panel": "", "strip": "&stasis=strip", "running strip": "&minified"}

# A deck that is off hides the HUD in every view, so its header has no height to compare.
DECK_OFF = "status=standby"

# The guard's two text sizes: one where every row has room, one where rows wrap.
GUARD_SCALES = [100, 150]
# States that between them show every lineup: the panel's rows, the picker, the cards' rows,
# the running strip's buttons and stat cells with lines under their values.
LINEUP_STATES = {
    "walking": "program=interval",
    "paused": "program=paused",
    "waiting for GO": "program=ready",
    "no program": "noprogram",
    "QUIET on": "noprogram&quietnow",
    "heart zone": "program=interval&hrzone=in&hrspark=climb",
    "eye break": "eyebreak=resume",
    "sit too long": "seated&idle",
    "walk-away": "walkaway=paused",
    "running strip": "minified&program=interval",
}
# Each lineup's siblings and each wrap row's buttons, grouped by the row they sit on: their tops,
# heights and every line's baseline (a line's first text, Swap's unseen wordings left out), and
# for a wrap row that every row meets both its edges. Only the live copy: the program
# block's unseen reserve copy holds height and is never checked.
LINEUPS = """() => {
  const z = parseFloat(document.documentElement.style.zoom || '1');
  // Half a CSS px, in the page's px; at a fractional zoom one device px more for glyph snapping.
  const tol = 0.5 * z + (Number.isInteger(z) ? 0 : 1);
  const ctx = document.createElement('canvas').getContext('2d');
  const shown = (n) => { const p = n.parentElement; return p && !p.closest('[aria-hidden="true"]') && getComputedStyle(p).visibility !== 'hidden'; };
  const firstText = (node) => {
    if (node.nodeType === 3) return node.textContent.trim() ? node : null;
    const w = document.createTreeWalker(node, NodeFilter.SHOW_TEXT);
    let n;
    while ((n = w.nextNode())) if (n.textContent.trim() && shown(n)) return n;
    return null;
  };
  const baseline = (n) => {
    const range = document.createRange(); range.selectNodeContents(n);
    const r = [...range.getClientRects()].find((q) => q.width > 0 && q.height > 0);
    if (!r) return null;
    const cs = getComputedStyle(n.parentElement);
    ctx.font = `${cs.fontStyle} ${cs.fontWeight} ${cs.fontSize} ${cs.fontFamily}`;
    const m = ctx.measureText('Hg');
    return r.top + r.height * m.fontBoundingBoxAscent / (m.fontBoundingBoxAscent + m.fontBoundingBoxDescent);
  };
  const bad = [];
  // Lineups, and wrap rows (lineup.css): a wrap row's buttons sit in groups, and every row of them
  // must also meet both edges of the wrap row.
  const sets = [
    ...[...document.querySelectorAll('.lineup')].map((lu) => [lu, [...lu.children].filter((c) => c.classList.contains('lineup-item'))]),
    ...[...document.querySelectorAll('.wrap-row')].map((w) => [w, [...w.querySelectorAll(':scope > .wrap-item, :scope > .wrap-group > .wrap-item')]]),
  ];
  for (const [lu, all] of sets) {
    if (lu.closest('.hud-reserve')) continue;
    const items = all.filter((c) => c.getBoundingClientRect().height > 0);
    const rows = [];
    for (const it of items) {
      const b = it.getBoundingClientRect();
      const row = rows.find((r) => Math.abs(r.top - b.top) <= tol);
      (row ?? (rows.push({ top: b.top, items: [] }), rows[rows.length - 1])).items.push(it);
    }
    const name = lu.className.split(' ')[0];
    for (const it of items) {
      if (it.scrollWidth > it.clientWidth + 1) bad.push(`${name}: words past the edge of ${it.textContent.trim().slice(0, 10)} (${it.scrollWidth} > ${it.clientWidth})`);
    }
    if (lu.classList.contains('wrap-row') && items.length > 0) {
      const box = lu.getBoundingClientRect();
      for (const row of rows) {
        const left = Math.min(...row.items.map((it) => it.getBoundingClientRect().left));
        const right = Math.max(...row.items.map((it) => it.getBoundingClientRect().right));
        if (Math.abs(left - box.left) > tol || Math.abs(right - box.right) > tol) {
          bad.push(`${name}: a row of ${row.items.map((it) => it.textContent.trim().slice(0, 10)).join(' | ')} spans ${left.toFixed(1)} to ${right.toFixed(1)}, not ${box.left.toFixed(1)} to ${box.right.toFixed(1)}`);
        }
      }
    }
    for (const row of rows) {
      if (row.items.length < 2) continue;
      const words = row.items.map((it) => it.textContent.trim().slice(0, 10));
      const hs = row.items.map((it) => it.getBoundingClientRect().height);
      if (Math.max(...hs) - Math.min(...hs) > tol) bad.push(`${name}: heights ${hs.map((h) => h.toFixed(1)).join(', ')} (${words.join(' | ')})`);
      const lines = row.items.map((it) => [...it.childNodes].filter((n) => n.nodeType === 1 || n.textContent.trim()).map((n) => { const t = firstText(n); return t ? baseline(t) : null; }));
      const count = Math.max(...lines.map((l) => l.length));
      for (let i = 0; i < count; i++) {
        const bs = lines.map((l) => l[i]).filter((v) => v != null);
        if (bs.length > 1 && Math.max(...bs) - Math.min(...bs) > tol) bad.push(`${name}: line ${i + 1} baselines ${bs.map((v) => v.toFixed(1)).join(', ')} (${words.join(' | ')})`);
      }
    }
  }
  return bad;
}"""
# States that come and go over a walk: the belt controls (the transport row's top) stay put in a
# bottom corner, where the panel grows upward.
STAY_PUT = {
    "linked": "program=interval",
    "link lost, counting down": "program=interval&link=reconnecting",
    "link try failed": "program=interval&link=failed",
    "paused, STASIS line": "program=paused",
    "waiting for GO": "program=ready",
    "resting": "program=resting",
    "no program": "noprogram",
    "QUIET line": "noprogram&quietnow",
}
CONTROLS_AT = "() => document.querySelector('.hud-panel:not(.is-strip) .hud-transport').getBoundingClientRect().top / parseFloat(document.documentElement.style.zoom || '1')"
# A deck note is one line in the status row's place, so the belt controls stay where they are when
# it comes, in either corner (#522). Each state without the note, then with it.
NOTE_PAIRS = {
    "walking": ("program=interval", "program=interval&decknote=refused"),
    "waiting for GO": ("program=ready", "program=ready&decknote=adjusted"),
    "no program": ("noprogram", "noprogram&decknote=refused"),
}
NOTE_CORNERS = ["bottom_right", "top_left"]

STRIP_STATES = {
    "TODAY": "stasis=strip&idle",
    "TODAY 88.88": "stasis=strip&idle&daily=88.88&dailytime=659",
    "rest": "stasis=strip&program=resting",
    "ATROPHY_WARNING": "stasis=strip&idle&seated=folded",
    "STASIS clock": "stasis=strip&deck=paused&stasisclock=3909",
}

FIT_STATES = {
    "strip": "stasis=strip&idle",
    "strip rest": "stasis=strip&program=resting",
    "strip STASIS clock": "stasis=strip&deck=paused&stasisclock=3909",
    "running strip": "minified",
    "running strip program": "minified&program=running",
    "running strip paused": "minified&program=paused",
}
# Sideways scroll, a button past the panel or its words past the button, a text line cut across the
# program box's foot. Returns the problems found.
FIT = """() => {
  const bad = [];
  const body = document.querySelector('.hud-body');
  if (body.scrollWidth > body.clientWidth + 0.5) bad.push('body scrolls sideways ' + body.scrollWidth + ' > ' + body.clientWidth);
  const panel = document.querySelector('.hud-panel').getBoundingClientRect();
  for (const b of document.querySelectorAll('.hud-strip .hud-btn')) {
    const r = b.getBoundingClientRect();
    const name = b.textContent.trim().slice(0, 14);
    if (r.left < panel.left - 0.5 || r.right > panel.right + 0.5) bad.push('button ' + name + ' leaves the panel');
    for (const t of b.querySelectorAll('.is-shown')) {
      const q = t.getBoundingClientRect();
      if (q.left < r.left - 0.5 || q.right > r.right + 0.5 || t.scrollWidth > t.clientWidth + 1) bad.push('button ' + name + ' clips its words');
    }
  }
  const prog = document.querySelector('.hud-run-program');
  if (prog) {
    const box = prog.getBoundingClientRect();
    for (const el of prog.querySelectorAll('.hud-label, .hud-run-seg, .hud-run-clock')) {
      const q = el.getBoundingClientRect();
      if (q.height > 0 && q.top < box.bottom - 1 && q.bottom > box.bottom + 1) bad.push('program line cut: ' + el.textContent.trim().slice(0, 12));
    }
  }
  return bad;
}"""

HEADER = "() => Math.round(document.querySelector('.hud-header').getBoundingClientRect().height)"

# The size button is the panel's top-right corner turned down (hud.css, .hud-btn-minify). In the
# whole panel and both strips, with the deck word, the link chip and the button off (GO wait):
CORNER_STATES = {"RUNNING": "", "NO_CARRIER": "link=failed", "GO wait (off)": "program=ready"}
CORNER_VIEWS = {"panel": "", "strip": "&stasis=strip&idle", "running strip": "&minified"}
# The header's height and the status word's baseline from its top, in CSS px, as they were with
# the bordered button (measured on 6b65f0ff): the fold must not move either at any text size.
HEADER_PINS = {100: (31, 19.0), 110: (53, 41.08), 125: (53, 41.4), 135: (53, 41.06), 150: (53, 41.33),
               175: (67, 55.0), 200: (67, 55.25), 225: (67, 55.22)}
# Half a CSS px for the baseline: glyph snapping at a fractional zoom moves it by less.
BASELINE_TOL = 0.5
# WCAG 2.2's minimum target size (2.5.8): the clickable area must hold a 24 px square.
MIN_TARGET = 24
# The hit shape is sampled every quarter CSS px (elementFromPoint honours the clip-path), over the
# header's right end: wider than the 40 px hit box, as tall as the header.
CORNER = """(minTarget) => {
  const z = parseFloat(document.documentElement.style.zoom || '1');
  const header = document.querySelector('.hud-panel .hud-header');
  const btn = header.querySelector('.hud-btn-minify');
  if (!btn) return { bad: ['no size button'] };
  const p = document.querySelector('.hud-panel').getBoundingClientRect();
  const h = header.getBoundingClientRect();
  const st = header.querySelector('.hud-status-slot > .hud-status:not(.hud-status-sizer)');
  const probe = document.createElement('span');
  probe.style.cssText = 'display:inline-block;width:0;height:0;vertical-align:baseline';
  st.appendChild(probe);
  const baseline = (probe.getBoundingClientRect().top - h.top) / z;
  probe.remove();
  const q = 0.25, W = 48, H = Math.ceil((h.bottom - p.top) / z);
  const cols = W / q, rows = H / q;
  let best = 0, hitLeft = Infinity, hitBottom = -Infinity;
  let prev = new Array(cols).fill(0);
  for (let j = 0; j < rows; j++) {
    const cur = new Array(cols).fill(0);
    for (let i = 0; i < cols; i++) {
      const x = p.right - (W - (i + 0.5) * q) * z, y = p.top + (j + 0.5) * q * z;
      const e = document.elementFromPoint(x, y);
      if (!(e && e.closest('.hud-btn-minify'))) continue;
      hitLeft = Math.min(hitLeft, x - 0.5 * q * z);
      hitBottom = Math.max(hitBottom, y + 0.5 * q * z);
      cur[i] = i && j ? 1 + Math.min(prev[i], cur[i - 1], prev[i - 1]) : 1;
      best = Math.max(best, cur[i]);
    }
    prev = cur;
  }
  const square = best * q;
  const bad = [];
  if (square < minTarget) bad.push(`clickable area holds a ${square} px square, under ${minTarget}`);
  // The status word (the relink chip's whole box while it is one) and the logo must not reach
  // under the hit box: a word on a lower line may pass its left edge, below its foot.
  for (const [what, el] of [['status word', st], ['logo', header.querySelector('.hud-title')]]) {
    const r = el.getBoundingClientRect();
    if (r.right > hitLeft + 0.5 && r.top < hitBottom - 0.5) bad.push(`${what} ends ${((r.right - hitLeft) / z).toFixed(1)} px into the hit box`);
  }
  return { bad, height: header.offsetHeight, baseline: Math.round(baseline * 100) / 100, square };
}"""
ENGAGE = """() => {
  // A press focuses ENGAGE, which may scroll the body sideways where the row is too narrow for it.
  document.querySelector('.hud-body').scrollLeft = 0;
  const p = document.querySelector('.hud-panel').getBoundingClientRect();
  const e = document.querySelector('.hud-strip .hud-btn-main').getBoundingClientRect();
  return [Math.round(e.left - p.left), Math.round(e.top - p.top)];
}"""
NOTE = """() => {
  const h = document.querySelector('.hud-header').getBoundingClientRect();
  const n = document.querySelector('.hud-note-pop');
  const e = document.querySelector('.hud-strip .hud-btn-main').getBoundingClientRect();
  if (!n) return null;
  const r = n.getBoundingClientRect();
  return { underHeader: r.top >= h.bottom - 0.5, besideEngage: r.right <= e.left + 0.5 || r.bottom <= e.top + 0.5 };
}"""


def open_view(page, scale, query, shown=True):
    page.goto(f"{BASE}/hud-preview.html?textscale={scale}&{query}")
    if shown:
        page.wait_for_selector(".hud-header")
    else:
        page.wait_for_selector("#root", state="attached")
        page.wait_for_timeout(600)
    page.evaluate("document.fonts.ready")
    page.wait_for_timeout(300)


def main():
    sys.stdout.reconfigure(encoding="utf-8")
    failed = 0
    with sync_playwright() as p:
        browser = p.chromium.launch()
        page = browser.new_page(viewport={"width": 340, "height": 900})
        for scale in SCALES:
            for view, extra in VIEWS.items():
                heights = {}
                for name, query in HEADER_STATES.items():
                    open_view(page, scale, query + extra)
                    heights[name] = page.evaluate(HEADER)
                ok = len(set(heights.values())) == 1
                failed += 0 if ok else 1
                print(f"{scale:>3} % header ({view}): {'ok' if ok else 'FAIL'} {sorted(set(heights.values()))}")
                if not ok:
                    print(f"        {heights}")

            pin_h, pin_base = HEADER_PINS.get(scale, (None, None))
            for view, extra in CORNER_VIEWS.items():
                for name, query in CORNER_STATES.items():
                    open_view(page, scale, query + extra)
                    got = page.evaluate(CORNER, MIN_TARGET)
                    bad = list(got["bad"])
                    if pin_h is not None and got.get("height") != pin_h:
                        bad.append(f"header {got.get('height')} px, was {pin_h}")
                    if pin_base is not None and "baseline" in got and abs(got["baseline"] - pin_base) > BASELINE_TOL:
                        bad.append(f"status baseline {got['baseline']} px, was {pin_base}")
                    failed += 0 if not bad else 1
                    print(f"{scale:>3} % corner ({view}, {name}): {'ok' if not bad else 'FAIL'} square {got.get('square')} px {bad or ''}")

            places = {}
            for name, query in STRIP_STATES.items():
                open_view(page, scale, query)
                places[name] = tuple(page.evaluate(ENGAGE))
            ok = len(set(places.values())) == 1
            failed += 0 if ok else 1
            print(f"{scale:>3} % strip ENGAGE: {'ok' if ok else 'FAIL'} {sorted(set(places.values()))}")
            if not ok:
                print(f"        {places}")

            for name, query in FIT_STATES.items():
                open_view(page, scale, query)
                bad = page.evaluate(FIT)
                failed += 0 if not bad else 1
                print(f"{scale:>3} % fit ({name}): {'ok' if not bad else 'FAIL'} {bad or ''}")

            hidden = []
            for view, extra in VIEWS.items():
                open_view(page, scale, DECK_OFF + extra, shown=False)
                if page.evaluate("() => !!document.querySelector('.hud-panel')"):
                    hidden.append(view)
            failed += 0 if not hidden else 1
            print(f"{scale:>3} % deck off hides the HUD: {'ok' if not hidden else 'FAIL shown in ' + ', '.join(hidden)}")

            open_view(page, scale, STRIP_STATES["TODAY"] + "&reject")
            before = page.evaluate(ENGAGE)
            page.locator(".hud-strip .hud-btn-main").first.click()
            page.wait_for_timeout(400)
            # The longest note a refusal gives (useHudSend's MAX_CHARS).
            page.evaluate("() => { const t = document.querySelector('.hud-note-text'); if (t) t.textContent = 'SYS // ' + 'WAKE THE DECK FIRST AT THE TREADMILL OR REMOTE TO GO ON'; }")
            page.wait_for_timeout(100)
            note = page.evaluate(NOTE)
            ok = note is not None and note["underHeader"] and note["besideEngage"] and page.evaluate(ENGAGE) == before
            failed += 0 if ok else 1
            print(f"{scale:>3} % strip note: {'ok' if ok else 'FAIL'} {note}")

            if scale not in GUARD_SCALES:
                continue
            for name, query in LINEUP_STATES.items():
                open_view(page, scale, query)
                bad = page.evaluate(LINEUPS)
                failed += 0 if not bad else 1
                print(f"{scale:>3} % lineups ({name}): {'ok' if not bad else 'FAIL'}")
                for b in bad:
                    print(f"        {b}")
            tops = {}
            for name, query in STAY_PUT.items():
                open_view(page, scale, query + "&anchor=bottom_right")
                tops[name] = round(page.evaluate(CONTROLS_AT), 1)
            ok = max(tops.values()) - min(tops.values()) <= 0.5
            failed += 0 if ok else 1
            print(f"{scale:>3} % controls stay put: {'ok' if ok else 'FAIL'} {sorted(set(tops.values()))}")
            if not ok:
                print(f"        {tops}")
            for corner in NOTE_CORNERS:
                for name, (plain, noted) in NOTE_PAIRS.items():
                    at = []
                    for query in (plain, noted):
                        open_view(page, scale, f"{query}&anchor={corner}")
                        at.append(round(page.evaluate(CONTROLS_AT), 1))
                    ok = abs(at[0] - at[1]) <= 0.5
                    failed += 0 if ok else 1
                    print(f"{scale:>3} % controls with a deck note ({name}, {corner}): {'ok' if ok else 'FAIL'} {at}")
        browser.close()
    print(f"{failed} check(s) failed")
    sys.exit(1 if failed else 0)


if __name__ == "__main__":
    main()
