// Scripted play-through through HUD/board taps only. Reads positions from the game's
// `?probe` log lines; never calls the game directly. Needs a probe bundle
// (`ANTIYOY_PROBE=1 pwa/build.sh`) served by pwa/serve.sh.
//
//   PLAYWRIGHT_DIR=<dir with node_modules/playwright> LAYOUT=desktop|phone|landscape node pwa/tools/play.mjs
//   PLAYWRIGHT_DIR=… CAMPAIGN=1-5 node pwa/tools/play.mjs     # campaign mode (below)
//
// Level mode (default): plays campaign level LEVEL (default 37, the dev map: Java 71, 7 fractions) through the
// `?level=` deep link, which starts it fresh. On level 37 the rivals play `?ai=easy` unless AI is set: the
// level's own header is Balancer, but the M4 acceptance and the M5 runs played this board against Random/Easy
// (and Normal), so the acceptance run stays like-for-like with them (M6 ruling 7). Other levels play their own
// difficulty unless AI is set. On RESUME_ROUND the page is closed and the root reopened: the title must offer
// CONTINUE, which resumes the autosave (same board).
// Campaign mode (CAMPAIGN=<from>-<to>, e.g. 1-5): fresh storage, the root (title) → CAMPAIGN → cell <from> →
// play to a win → NEXT → reload the root → CAMPAIGN (level select screenshot; the next cell must start a
// game, a locked cell two ahead must not) → the next level … through <to>, each at its own header difficulty,
// with the mid-level reload + CONTINUE on RESUME_ROUND. Stops at the first level not won (reported as is).
// Ends with the level select in phone emulation (`levels-phone.png`, the same storage).
//
// Optional env: BACKEND=webgpu|webgl2 (default webgpu), URL (default http://127.0.0.1:8080/),
// OUT (default pwa/dist-shots/m4), MAX_ROUNDS (80, per level), RESUME_ROUND (2), AI (a difficulty name for
// `?ai=`; empty = the level's own), INSTANT=1 (`?ai=instant`; the campaign mode's default, INSTANT=0 paces it),
// MODELS=1 (level mode, desktop: model close-ups instead of a full game). Writes <OUT>/<LAYOUT>-{play,resumed,end}.png
// and <LAYOUT>-play.json (or models.json); campaign mode writes level-<n>-{play,resumed,end}.png,
// levels-start.png, levels-after-<n>.png, levels-phone.png and campaign.json. The game is deterministic (seeded
// level and AI, deterministic driver), so every run of a layout plays the same game.
import { createRequire } from "node:module";
import { mkdirSync, writeFileSync } from "node:fs";
import path from "node:path";
const require = createRequire(import.meta.url);
const pw = require(process.env.PLAYWRIGHT_DIR ? path.join(process.env.PLAYWRIGHT_DIR, "node_modules/playwright") : "playwright");
const BASE = process.env.URL || "http://127.0.0.1:8080/";
const LAYOUT = process.env.LAYOUT || "desktop";
const BACKEND = process.env.BACKEND || "webgpu";
const OUT = process.env.OUT || "pwa/dist-shots/m4";
const MAX_ROUNDS = Number(process.env.MAX_ROUNDS || 80);
const RESUME_ROUND = Number(process.env.RESUME_ROUND || 2);
const LEVEL = Number(process.env.LEVEL || 37);
const CAMPAIGN = process.env.CAMPAIGN ? process.env.CAMPAIGN.split("-").map(Number) : null;
// Level 37 plays easy rivals by default (ruling 7, above); campaign levels their own difficulty.
const AI = process.env.AI ?? (!CAMPAIGN && LEVEL === 37 ? "easy" : "");
const INSTANT = process.env.INSTANT ? process.env.INSTANT === "1" : !!CAMPAIGN;
mkdirSync(OUT, { recursive: true });
const sizes = { desktop: [1440, 900], phone: [390, 844], landscape: [844, 390] };
const [W, H] = sizes[LAYOUT];
let touch = LAYOUT !== "desktop";
// Board area clear of every HUD widget per layout (x0, y0, x1, y1).
const SAFE = { desktop: [60, 130, 1380, 730], phone: [30, 95, 360, 600], landscape: [60, 72, 784, 290] }[LAYOUT];
const NEUTRAL = 7, HUMAN = 0;

const browser = await pw.chromium.launch({ channel: "chrome", headless: true, args: ["--enable-unsafe-webgpu", "--enable-features=WebGPU", "--ignore-gpu-blocklist"] });
const ctx = await browser.newContext({ viewport: { width: W, height: H }, deviceScaleFactor: 1, isMobile: touch, hasTouch: touch });
let page, cdp;
let logs = [];
const errors = [];
const newStats = (level) => ({ level, layout: LAYOUT, backend: BACKEND, ai: [AI, INSTANT ? "instant" : ""].filter(Boolean).join("+") || "level's own, paced", attacksByMove: 0, purchaseAttacks: 0, recruits: 0, towers: 0, endTurns: 0, resumed: null, rounds: 0, status: null, timeline: [], hudButtons: {} });
let stats = newStats(LEVEL);

// Opens the page (`params`: extra query, e.g. `{ level: 37 }`; none = the root, the title) and waits for the
// probe's first screen and HUD lines.
async function open(params = {}, context = ctx) {
  page = await context.newPage();
  logs = [];
  page.on("console", (m) => {
    const t = m.text().replace(/ color:.*$/s, "");
    logs.push(t);
    if (/^(error)/.test(m.type()) || /panicked|ERROR/.test(t)) errors.push(t.slice(0, 300));
  });
  page.on("pageerror", (e) => errors.push(`pageerror: ${e.message}`));
  page.on("requestfailed", (r) => errors.push(`requestfailed ${r.url()} ${r.failure()?.errorText} (round ${stats.timeline.length}, logs ${logs.length})`));
  const url = new URL(BASE);
  url.searchParams.set("backend", BACKEND);
  url.searchParams.set("probe", "");
  if (AI) url.searchParams.append("ai", AI);
  if (INSTANT) url.searchParams.append("ai", "instant");
  for (const [k, v] of Object.entries(params)) url.searchParams.set(k, String(v));
  await page.goto(url.href);
  await page.waitForFunction(() => window.__antiyoy && window.__antiyoy.started, null, { timeout: 60000 });
  cdp = await context.newCDPSession(page);
  await waitFor(() => last("probe: screen") && last("probe: ui") && last("probe: view") && last("probe: state"), 20000);
  await page.waitForTimeout(1500);
}
// Reload: close the tab, open the root (the title).
async function reopen() {
  await page.close();
  await open();
}
const screenIs = (name, level) => () => {
  const s = last("probe: screen");
  return s && s.screen === name && (level == null || s.level === level) ? s : null;
};
// Playing `level`, with a board state logged after `mark` (a new game moves the version; `fresh = false`
// accepts the current one, for a resume of the game the title already holds).
async function waitPlaying(level, mark, fresh = true) {
  const ok = await waitFor(() => screenIs("playing", level)() && (!fresh || (lastLine("probe: state")?.i ?? -1) > mark), 20000);
  await sleep(1500);
  return !!ok;
}

const sleep = (ms) => page.waitForTimeout(ms);
function lastLine(prefix) {
  for (let i = logs.length - 1; i >= 0; i--) {
    const k = logs[i].indexOf(prefix);
    if (k >= 0) return { i, body: logs[i].slice(k + prefix.length).trim() };
  }
  return null;
}
function last(prefix) {
  const l = lastLine(prefix);
  if (!l) return null;
  if (prefix === "probe: view") {
    const [o, x, z] = l.body.split(" ").map((p) => p.split(",").map(Number));
    return { o, x, z, i: l.i };
  }
  try { return { ...JSON.parse(l.body), _i: l.i }; } catch { return null; }
}
async function waitFor(fn, timeout = 2500) {
  const t0 = Date.now();
  while (Date.now() - t0 < timeout) {
    const v = fn();
    if (v) return v;
    await page.waitForTimeout(40);
  }
  return null;
}

// ---- geometry
const SQ3 = Math.sqrt(3);
function world(i1, i2) { return [1.5 * i2, -SQ3 * (i1 + i2 / 2)]; }
function screen(i1, i2) {
  const v = last("probe: view");
  const [wx, wz] = world(i1, i2);
  return [v.o[0] + wx * (v.x[0] - v.o[0]) + wz * (v.z[0] - v.o[0]), v.o[1] + wx * (v.x[1] - v.o[1]) + wz * (v.z[1] - v.o[1])];
}
function hexAtScreen(sx, sy) {
  const v = last("probe: view");
  const a = v.x[0] - v.o[0], b = v.z[0] - v.o[0], c = v.x[1] - v.o[1], d = v.z[1] - v.o[1];
  const det = a * d - b * c;
  const dx = sx - v.o[0], dy = sy - v.o[1];
  const wx = (d * dx - b * dy) / det, wz = (-c * dx + a * dy) / det;
  const q = wx / 1.5, r = -wz / SQ3 - q / 2, s = -q - r;
  let rq = Math.round(q), rr = Math.round(r), rs = Math.round(s);
  const dq = Math.abs(rq - q), dr = Math.abs(rr - r), ds = Math.abs(rs - s);
  if (dq > dr && dq > ds) rq = -rr - rs; else if (dr > ds) rr = -rq - rs;
  return [rr, rq];
}
const inSafe = ([x, y]) => x >= SAFE[0] && x <= SAFE[2] && y >= SAFE[1] && y <= SAFE[3];
const dist = (a, b) => { const dq = a[1] - b[1], dr = a[0] - b[0]; return (Math.abs(dq) + Math.abs(dr) + Math.abs(dq + dr)) / 2; };

// ---- input
async function tap(x, y) {
  if (!touch) {
    await page.mouse.move(x, y);
    await page.mouse.down();
    await sleep(40);
    await page.mouse.up();
  } else {
    await cdp.send("Input.dispatchTouchEvent", { type: "touchStart", touchPoints: [{ x, y }] });
    await sleep(60);
    await cdp.send("Input.dispatchTouchEvent", { type: "touchEnd", touchPoints: [] });
  }
  await sleep(90);
}
async function drag(x0, y0, x1, y1) {
  const steps = 12;
  if (!touch) {
    await page.mouse.move(x0, y0);
    await page.mouse.down();
    for (let k = 1; k <= steps; k++) { await page.mouse.move(x0 + ((x1 - x0) * k) / steps, y0 + ((y1 - y0) * k) / steps); await sleep(16); }
    await page.mouse.up();
  } else {
    await cdp.send("Input.dispatchTouchEvent", { type: "touchStart", touchPoints: [{ x: x0, y: y0 }] });
    for (let k = 1; k <= steps; k++) {
      await cdp.send("Input.dispatchTouchEvent", { type: "touchMove", touchPoints: [{ x: x0 + ((x1 - x0) * k) / steps, y: y0 + ((y1 - y0) * k) / steps }] });
      await sleep(16);
    }
    await cdp.send("Input.dispatchTouchEvent", { type: "touchEnd", touchPoints: [] });
  }
  await sleep(200);
}
async function ensureVisible(c) {
  for (let k = 0; k < 4; k++) {
    const p = screen(c[0], c[1]);
    if (inSafe(p)) return p;
    const cx = (SAFE[0] + SAFE[2]) / 2, cy = (SAFE[1] + SAFE[3]) / 2;
    let dx = cx - p[0], dy = cy - p[1];
    // Keep each drag inside the safe area.
    const lim = Math.min(SAFE[2] - SAFE[0], SAFE[3] - SAFE[1]) * 0.45;
    const n = Math.hypot(dx, dy);
    if (n > lim) { dx *= lim / n; dy *= lim / n; }
    const before = last("probe: view").i;
    await drag(cx - dx / 2, cy - dy / 2, cx + dx / 2, cy + dy / 2);
    await waitFor(() => last("probe: view").i !== before, 800);
  }
  const p = screen(c[0], c[1]);
  return p[0] > 0 && p[0] < W && p[1] > 0 && p[1] < H ? p : null;
}
async function tapHex(c) {
  const p = await ensureVisible(c);
  if (!p) return false;
  await tap(p[0], p[1]);
  return true;
}
async function tapButton(name) {
  const ui = await waitFor(() => { const u = last("probe: ui"); return u && u[name] ? u : null; }, 1500);
  if (!ui) return false;
  const [x, y, w, h] = ui[name];
  stats.hudButtons[name] = (stats.hudButtons[name] || 0) + 1;
  await tap(x + w / 2, y + h / 2);
  return true;
}
// A board point that is not land, for cancelling on the phone.
async function tapVoid(land) {
  for (let y = SAFE[1] + 10; y < SAFE[3]; y += 23) for (let x = SAFE[0] + 10; x < SAFE[2]; x += 23) {
    const h = hexAtScreen(x, y);
    if (!land.has(`${h[0]},${h[1]}`)) { await tap(x, y); return true; }
  }
  return false;
}

// ---- state
function readState() {
  const s = last("probe: state");
  const land = new Map();
  for (const [i1, i2, f, obj, str, ready] of s.hexes) land.set(`${i1},${i2}`, { c: [i1, i2], f, obj, str, ready });
  return { ...s, land };
}
function score(st, c) {
  const h = st.land.get(`${c[0]},${c[1]}`);
  let v = 0;
  if (h.f !== NEUTRAL) v += 10;
  if (h.obj === "Town") v += 25;
  if (h.obj === "Tower" || h.obj === "StrongTower") v += 15;
  if (h.str) v += 5 * h.str;
  // Prefer hexes that touch many rival hexes (cuts provinces apart).
  for (const o of st.land.values()) if (o.f !== HUMAN && o.f !== NEUTRAL && dist(o.c, c) === 1) v += 2;
  return v;
}
function enemyDistance(st, c) {
  let best = 1e9;
  for (const o of st.land.values()) if (o.f !== HUMAN) best = Math.min(best, dist(o.c, c));
  return best;
}
const stateChanged = (v) => () => { const s = last("probe: state"); return s && s.version !== v ? s : null; };

async function moveUnits() {
  const skipped = new Set();
  for (let guard = 0; guard < 40; guard++) {
    const st = readState();
    if (st.status !== "Playing" || st.turn !== HUMAN) return;
    const ready = [...st.land.values()].filter((h) => h.f === HUMAN && h.str > 0 && h.ready && !skipped.has(h.c.join()));
    if (!ready.length) return;
    const u = ready[0];
    const selBefore = last("probe: sel")?._i ?? -1;
    await tapHex(u.c);
    const sel = await waitFor(() => { const s = last("probe: sel"); return s && s._i > selBefore && s.unit && s.unit[0] === u.c[0] && s.unit[1] === u.c[1] ? s : null; }, 1500);
    if (!sel) { skipped.add(u.c.join()); continue; }
    const attacks = sel.moves.filter((m) => m[2] === "Attack");
    let target = null;
    if (attacks.length) target = attacks.map((m) => [m[0], m[1]]).sort((a, b) => score(st, b) - score(st, a))[0];
    else {
      const here = enemyDistance(st, u.c);
      const moves = sel.moves.filter((m) => m[2] === "Move").map((m) => [m[0], m[1]]);
      moves.sort((a, b) => enemyDistance(st, a) - enemyDistance(st, b));
      if (moves.length && enemyDistance(st, moves[0]) < here) target = moves[0];
    }
    if (!target) {
      skipped.add(u.c.join());
      await tapHex(u.c); // tap the selected unit again: back to its province (I2)
      continue;
    }
    if (MODELS && attacks.length && !shots["attack-hex"]) {
      // Centred on the target (fx_attack_hex), the selected unit beside it.
      await closeup(target, [["attack-hex", [-260, -200, 260, 160]]]);
      shots["attack-hex"].unit = u.c;
    }
    const v = st.version;
    await tapHex(target);
    const after = await waitFor(stateChanged(v), 2500);
    if (!after) { skipped.add(u.c.join()); continue; }
    if (attacks.length) stats.attacksByMove++;
  }
}

async function selectProvince(st, first) {
  // A hex of the province without a ready unit (a tap there selects the province).
  const p = st.provinces.find((p) => p[3] && p[3][0] === first[0] && p[3][1] === first[1]);
  const mine = [...st.land.values()].filter((h) => h.f === HUMAN);
  // Province membership: flood fill over human hexes from `first`.
  const key = (c) => c.join();
  const set = new Set([key(first)]), queue = [first];
  while (queue.length) {
    const c = queue.pop();
    for (const h of mine) if (!set.has(key(h.c)) && dist(h.c, c) === 1) { set.add(key(h.c)); queue.push(h.c); }
  }
  const hexes = mine.filter((h) => set.has(key(h.c)) && !(h.str && h.ready));
  hexes.sort((a, b) => (a.str ? 1 : 0) - (b.str ? 1 : 0));
  for (const h of hexes.slice(0, 4)) {
    const before = last("probe: sel")?._i ?? -1;
    if (!(await tapHex(h.c))) continue;
    const sel = await waitFor(() => { const s = last("probe: sel"); return s && s._i > before && s.province && set.has(key(s.province)) && !s.unit ? s : null; }, 1200);
    if (sel) return { sel, money: p ? p[1] : 0, set };
  }
  return null;
}

async function enterUnitPlacement(strength) {
  const before = last("probe: sel")._i;
  if (!touch) {
    const s = last("probe: sel");
    if (!(s.placing && s.placing.item === "Unit")) {
      if (!(await tapButton("UNIT"))) return null;
      await waitFor(() => { const s = last("probe: sel"); return s && s.placing && s.placing.item === "Unit" ? s : null; }, 1200);
    }
    if (!(await tapButton(`S${strength}`))) return null;
  } else {
    if (!(await tapButton("UNIT"))) return null;
    if (!(await waitFor(() => last("probe: ui")[`CARD UNIT ${strength}`], 1500))) return null;
    await sleep(150);
    if (!(await tapButton(`CARD UNIT ${strength}`))) return null;
  }
  return waitFor(() => { const s = last("probe: sel"); return s && s._i > before && s.placing && s.placing.item === "Unit" && s.placing.strength === strength ? s : null; }, 1500);
}

async function cancelPlacement(st) {
  const s = last("probe: sel");
  if (!s || (!s.placing && s.sheet == null)) return;
  if (!touch) await page.keyboard.press("Escape");
  else await tapVoid(st.land);
  await sleep(150);
}

async function buyUnits(round) {
  for (let guard = 0; guard < 12; guard++) {
    const st = readState();
    if (st.status !== "Playing" || st.turn !== HUMAN) return;
    const provinces = st.provinces.filter((p) => p[0] === HUMAN && p[1] >= 10).sort((a, b) => b[1] - a[1]);
    let bought = false;
    for (const p of provinces) {
      const picked = await selectProvince(st, p[3]);
      if (!picked) continue;
      const money = p[1];
      for (let s = 1; s <= 4 && s * 10 <= money; s++) {
        const sel = await enterUnitPlacement(s);
        if (!sel) break;
        const attacks = sel.placing.targets.filter((t) => t[2]).map((t) => [t[0], t[1]]);
        let target = null, attack = false;
        const own = sel.placing.targets.filter((t) => !t[2]);
        if (stats.recruits === 0 && s === 1 && own.length) {
          // One plain recruit onto own land (nearest the enemy) before the attacks.
          target = own.map((t) => [t[0], t[1]]).sort((a, b) => enemyDistance(st, a) - enemyDistance(st, b))[0];
        } else if (attacks.length) { target = attacks.sort((a, b) => score(st, b) - score(st, a))[0]; attack = true; }
        if (!target) continue;
        const v = st.version;
        await tapHex(target);
        if (await waitFor(stateChanged(v), 2500)) {
          if (attack) stats.purchaseAttacks++; else stats.recruits++;
          bought = true;
        }
        break;
      }
      await cancelPlacement(st);
      if (bought) break;
    }
    if (!bought) return;
    await moveUnits(); // a bought unit is spent, but a capture can free others
  }
}

async function buildTower() {
  const st = readState();
  const p = st.provinces.filter((p) => p[0] === HUMAN && p[1] >= 15).sort((a, b) => b[1] - a[1])[0];
  if (!p) return;
  const picked = await selectProvince(st, p[3]);
  if (!picked) return;
  const before = last("probe: sel")._i;
  if (!(await tapButton("TOWER"))) return;
  const sel = await waitFor(() => { const s = last("probe: sel"); return s && s._i > before && s.placing && s.placing.item === "Tower" ? s : null; }, 1500);
  if (!sel || !sel.placing.targets.length) { await cancelPlacement(st); return; }
  // Next to rival land, so its tent shows OFFLINE faces.
  const rivalNeighbours = (c) => [...st.land.values()].filter((o) => o.f !== HUMAN && dist(o.c, c) === 1).length;
  const t = sel.placing.targets.map((t) => [t[0], t[1]]).sort((a, b) => rivalNeighbours(b) - rivalNeighbours(a))[0];
  const v = st.version;
  await tapHex(t);
  if (await waitFor(stateChanged(v), 2500)) { stats.towers++; stats.towerAt = t; }
  await cancelPlacement(st);
}

async function endTurn() {
  const st = readState();
  const v = st.version;
  if (!(await tapButton("END TURN"))) { errors.push("END TURN not found"); return false; }
  stats.endTurns++;
  const done = await waitFor(() => { const s = last("probe: state"); return s && s.version !== v && (s.turn === HUMAN || s.status !== "Playing") ? s : null; }, 15000);
  return !!done;
}

function census(st) {
  const c = {};
  for (const h of st.land.values()) c[h.f] = (c[h.f] || 0) + 1;
  return c;
}

// ---- model close-ups (MODELS=1, desktop)
const MODELS = process.env.MODELS === "1";
const shots = {};
const scale = () => { const v = last("probe: view"); return Math.hypot(v.x[0] - v.o[0], v.x[1] - v.o[1]); };
async function zoomTo(target, at) {
  for (let k = 0; k < 30; k++) {
    const sc = scale();
    if (Math.abs(sc - target) < 2) return;
    const before = last("probe: view").i;
    await page.mouse.move(at[0], at[1]);
    await page.mouse.wheel(0, sc < target ? -120 : 120);
    await waitFor(() => last("probe: view").i !== before, 600);
  }
}
async function centre(c) {
  const cx = W / 2, cy = H / 2 + 60;
  for (let k = 0; k < 5; k++) {
    const p = screen(c[0], c[1]);
    const dx = cx - p[0], dy = cy - p[1];
    if (Math.hypot(dx, dy) < 12) return;
    const n = Math.hypot(dx, dy), lim = 300;
    const f = n > lim ? lim / n : 1;
    const before = last("probe: view").i;
    await drag(cx - (dx * f) / 2, cy - (dy * f) / 2, cx + (dx * f) / 2, cy + (dy * f) / 2);
    await waitFor(() => last("probe: view").i !== before, 800);
  }
}
async function closeup(c, crops) {
  await centre(c);
  let p = screen(c[0], c[1]);
  await zoomTo(46 * 1.6, p);
  await centre(c);
  p = screen(c[0], c[1]);
  // Park the pointer on END TURN (HUD: no hover info over the board).
  const ui = last("probe: ui");
  if (ui && ui["END TURN"]) await page.mouse.move(ui["END TURN"][0] + 20, ui["END TURN"][1] + 20);
  await sleep(700);
  for (const [name, [x0, y0, x1, y1]] of crops) {
    const file = path.join(OUT, `model-${name}.png`);
    await page.screenshot({ path: file, clip: { x: p[0] + x0, y: p[1] + y0, width: x1 - x0, height: y1 - y0 } });
    shots[name] = { hex: c, file };
  }
  await zoomTo(46, [W / 2, H / 2]);
}
const TENT = [-200, -330, 200, 110];
const APEX = [-110, -330, 110, -170];

async function buildFortress() {
  const st = readState();
  const p = st.provinces.filter((p) => p[0] === HUMAN && p[1] >= 35).sort((a, b) => b[1] - a[1])[0];
  if (!p) return false;
  const picked = await selectProvince(st, p[3]);
  if (!picked) return false;
  const before = last("probe: sel")._i;
  if (!(await tapButton("FORTRESS"))) return false;
  const sel = await waitFor(() => { const s = last("probe: sel"); return s && s._i > before && s.placing && s.placing.item === "Fortress" ? s : null; }, 1500);
  if (!sel || !sel.placing.targets.length) { await cancelPlacement(st); return false; }
  const other = (c) => [...st.land.values()].filter((o) => o.f !== HUMAN && dist(o.c, c) === 1).length;
  const t = sel.placing.targets.map((t) => [t[0], t[1]]).sort((a, b) => other(b) - other(a))[0];
  const v = st.version;
  await tapHex(t);
  const ok = await waitFor(stateChanged(v), 2500);
  await cancelPlacement(st);
  if (ok) { stats.fortressAt = t; stats.fortressNonOwnNeighbours = other(t); }
  return !!ok;
}

// ---- play
// One game from the current playing screen to its end or MAX_ROUNDS; `tag` prefixes the screenshots.
async function playGame(tag) {
  let resumedDone = false;
  for (let round = 0; round < MAX_ROUNDS; round++) {
    let st = readState();
    if (st.status !== "Playing") break;
    await moveUnits();
    if (stats.towers === 0 && round >= 1) {
      await buildTower();
      if (MODELS && stats.towerAt) await closeup(stats.towerAt, [["tent-crystal", APEX], ["tent-offline", TENT]]);
    }
    if (MODELS && stats.towers && !stats.fortressAt && (await buildFortress())) {
      await closeup(stats.fortressAt, [["tent-crystal-fort", APEX], ["tent-offline-fort", TENT]]);
    }
    // Save up for the fortress in the close-up run.
    if (!(MODELS && stats.towers && !stats.fortressAt && round >= 2)) await buyUnits(round);
    await moveUnits();
    st = readState();
    stats.timeline.push({ round: st.round, census: census(st), money: st.provinces.filter((p) => p[0] === HUMAN).map((p) => p[1]) });
    if (MODELS && stats.fortressAt && shots["attack-hex"]) break;
    if (round === 3 && !MODELS) await page.screenshot({ path: path.join(OUT, `${tag}-play.png`) });
    if (!resumedDone && round === RESUME_ROUND && !MODELS) {
      // Close the tab mid-turn and reopen the root: the title offers CONTINUE, which resumes this turn.
      const before = JSON.stringify(readState().hexes);
      await reopen();
      const title = last("probe: screen");
      const resumedLine = logs.find((l) => /save: resumed/.test(l));
      const cont = await tapButton("CONTINUE");
      const playing = cont && (await waitPlaying(stats.level, 0, false));
      const after = JSON.stringify(readState().hexes);
      stats.resumed = { title: title && title.screen, continueTapped: cont, playing, line: resumedLine || null, sameBoard: before === after, round: readState().round, turn: readState().turn };
      await page.screenshot({ path: path.join(OUT, `${tag}-resumed.png`) });
      resumedDone = true;
    }
    if (readState().status !== "Playing") break;
    if (!(await endTurn())) { errors.push(`level ${stats.level}: end turn ${round} did not come back`); break; }
    stats.rounds = round + 1;
  }
  const fin = readState();
  stats.status = fin.status;
  stats.finalCensus = census(fin);
  stats.finalRound = fin.round;
  stats.hexes = fin.land.size;
  await sleep(1500);
  if (!MODELS) await page.screenshot({ path: path.join(OUT, `${tag}-end.png`) });
}

// The title → CAMPAIGN → the level select; returns whether it got there.
async function toLevels(shot) {
  if (!(await tapButton("CAMPAIGN"))) return false;
  const ok = await waitFor(screenIs("levels"), 5000);
  await sleep(700);
  if (shot) await page.screenshot({ path: path.join(OUT, shot) });
  return !!ok;
}
// Taps a level cell; true when that level starts.
async function startCell(n) {
  const mark = logs.length;
  if (!(await tapButton(`LEVEL ${n}`))) return false;
  return waitPlaying(n, mark);
}

const TIER_FIRSTS = [1, 5, 11, 32];
if (CAMPAIGN) {
  const [from, to] = CAMPAIGN;
  const games = [];
  const run = { from, to, backend: BACKEND, layout: LAYOUT, ai: stats.ai, steps: [] };
  const step = (s) => { run.steps.push(s); console.log(JSON.stringify(s)); };
  await open();
  const ui0 = last("probe: ui");
  step({ at: "start", screen: last("probe: screen"), continueOffered: !!ui0.CONTINUE });
  await page.screenshot({ path: path.join(OUT, "campaign-title.png") });
  step({ at: "levels-start", ok: await toLevels("levels-start.png") });
  step({ at: `cell ${from}`, started: await startCell(from) });
  for (let n = from; n <= to; n++) {
    stats = newStats(n);
    await playGame(`level-${n}`);
    stats.progressLine = logs.find((l) => l.includes(`progress: level ${n} complete`)) || null;
    games.push(stats);
    step({ at: `level ${n}`, status: stats.status, rounds: stats.rounds, finalRound: stats.finalRound, hexes: stats.hexes, census: stats.finalCensus, resumed: stats.resumed, progress: !!stats.progressLine });
    if (stats.status !== "Won") break;
    if (n < to) {
      // NEXT on the VICTORY overlay starts the next level in place.
      const mark = logs.length;
      const tapped = await tapButton("NEXT");
      step({ at: `NEXT after ${n}`, tapped, playing: tapped && (await waitPlaying(n + 1, mark)) });
    }
    // Reload: progress must survive it; the level select must open the next level.
    await reopen();
    const ui = last("probe: ui");
    const levels = await toLevels(`levels-after-${n}.png`);
    const check = { at: `levels after ${n}`, screen: last("probe: screen"), continueOffered: !!ui.CONTINUE, levels };
    const locked = n + 2;
    if (n < to && !TIER_FIRSTS.includes(locked) && last("probe: ui")[`LEVEL ${locked}`]) {
      // A locked cell (two ahead) must not start anything.
      const mark = logs.length;
      await tapButton(`LEVEL ${locked}`);
      await sleep(1000);
      check.lockedCell = { level: locked, stayed: !!screenIs("levels")(), started: logs.slice(mark).some((l) => l.includes('"screen":"playing"')) };
    }
    if (n < to) check.nextStarted = await startCell(n + 1);
    step(check);
    if (n < to && !check.nextStarted) break;
  }
  // The level select in phone emulation, on the same storage (progress).
  const phone = await browser.newContext({ storageState: await ctx.storageState(), viewport: { width: 390, height: 844 }, deviceScaleFactor: 1, isMobile: true, hasTouch: true });
  await page.close();
  touch = true;
  await open({}, phone);
  step({ at: "levels-phone", ok: await toLevels("levels-phone.png") });
  run.games = games.map((g) => ({ ...g, timeline: g.timeline.slice(-3) }));
  run.errors = errors.slice(0, 10);
  writeFileSync(path.join(OUT, "campaign.json"), JSON.stringify({ ...run, games }, null, 2));
  console.log(JSON.stringify({ ...run, steps: undefined }, null, 2));
} else {
  await open({ level: LEVEL });
  stats.started = !!screenIs("playing", LEVEL)();
  await playGame(LAYOUT);
  stats.errors = errors.slice(0, 10);
  stats.logTail = logs.filter((l) => /ui: |save: |hud: layout|progress: /.test(l)).slice(-12);
  stats.shots = shots;
  writeFileSync(path.join(OUT, MODELS ? "models.json" : `${LAYOUT}-play.json`), JSON.stringify(stats, null, 2));
  console.log(JSON.stringify({ ...stats, timeline: stats.timeline.slice(-5) }, null, 2));
}
await browser.close();
