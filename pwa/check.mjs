// Headless-browser check of the web build: loads each backend at desktop and
// phone sizes, twice: the root (the title screen; screenshot `<backend>-<viewport>-title.png`)
// and `?level=37` (the deep link straight into the game: the dev map), waits for the game to
// start, saves screenshots, and reports the backend actually used, console errors, the
// frame-rate log and service-worker status. Each visit is a fresh context (empty storage).
//
//   pwa/serve.sh &   # in another shell
//   PLAYWRIGHT_DIR=<dir containing node_modules/playwright> node pwa/check.mjs [outdir]
//
// Optional env: BACKENDS="webgpu webgl2", WAIT_MS, URL, THROTTLE=fast4g (CDP Fast 4G
// before navigation), VIEWPORTS="desktop phone phone-dpr3" (filter), DPR=3 (Chrome
// --force-device-scale-factor=3; runs only the phone-dpr3 viewport, whose emulated factor is 3),
// PAGES="title level" (filter), LEVEL (37).
// Both visits record firstFrameMs, transferBytes and models; `errors` includes console errors,
// unknown materials and models != 25 glb loaded. The level visit also records target,
// targetAfterRotate, layout, layoutAfterRotate (the last `hud: layout …` line before and after
// the rotate step), and its `errors` add target != viewport and a HUD layout other than
// expected (desktop at 1440×900 and rotated, phone-portrait at 390×844, phone-landscape after
// rotating it).
//
// Uses the installed Google Chrome (channel "chrome"), which has WebGPU on macOS.
import { createRequire } from "node:module";
import { mkdirSync } from "node:fs";
import path from "node:path";

const require = createRequire(import.meta.url);
const pw = require(process.env.PLAYWRIGHT_DIR ? path.join(process.env.PLAYWRIGHT_DIR, "node_modules/playwright") : "playwright");
const base = process.env.URL || "http://127.0.0.1:8080/";
const out = process.argv[2] || "pwa/dist-shots";
mkdirSync(out, { recursive: true });

// deviceScaleFactor is 1 normally; for DPR 3 use DPR=3 (phone-dpr3), where the emulated
// factor equals --force-device-scale-factor. Playwright's emulation changes devicePixelRatio
// but not the ResizeObserver's devicePixelContentBoxSize that winit sizes the canvas from
// (that follows Chrome's real or forced factor), so an emulated factor that differs from
// Chrome's gives Bevy an inconsistent window and a wrong scale.
// `layouts`: the HUD layout expected before and after the rotate step (hud/mod.rs layout_for).
const viewports = [
  { name: "desktop", viewport: { width: 1440, height: 900 }, deviceScaleFactor: 1, layouts: ["desktop", "desktop"] },
  { name: "phone", viewport: { width: 390, height: 844 }, deviceScaleFactor: 1, isMobile: true, hasTouch: true, layouts: ["phone-portrait", "phone-landscape"] },
];
if (process.env.DPR === "3") {
  // Chrome's forced factor (launch arg below) applies to every context, so only viewports
  // that emulate the same factor give a consistent window; the others are dropped. (Left
  // unset, Playwright emulates 1 and winit sees devicePixelRatio 1, scale 1.)
  viewports.push({ name: "phone-dpr3", viewport: { width: 390, height: 844 }, deviceScaleFactor: 3, isMobile: true, hasTouch: true, layouts: ["phone-portrait", "phone-landscape"] });
  for (let i = viewports.length - 1; i >= 0; i--) if (viewports[i].deviceScaleFactor !== 3) viewports.splice(i, 1);
}
if (process.env.VIEWPORTS) {
  const only = process.env.VIEWPORTS.split(" ");
  for (let i = viewports.length - 1; i >= 0; i--) if (!only.includes(viewports[i].name)) viewports.splice(i, 1);
}
const wait = Number(process.env.WAIT_MS || 12000);

const browser = await pw.chromium.launch({
  channel: "chrome",
  headless: true,
  args: ["--enable-unsafe-webgpu", "--enable-features=WebGPU", "--ignore-gpu-blocklist", ...(process.env.DPR === "3" ? ["--force-device-scale-factor=3"] : [])],
});
const results = [];
const level = Number(process.env.LEVEL || 37);
const pages = (process.env.PAGES || "title level").split(" ");
for (const backend of (process.env.BACKENDS || "webgpu webgl2").split(" ")) {
  for (const vp of viewports) {
    for (const kind of pages) {
      // Throttled runs measure a true first load: block service workers, otherwise the SW
      // claims the page within ms and later wasm/glb fetches go through the SW's own network
      // stack, which the page's CDP session neither counts nor throttles.
      const ctx = await browser.newContext({ serviceWorkers: process.env.THROTTLE ? "block" : "allow", viewport: vp.viewport, deviceScaleFactor: vp.deviceScaleFactor, isMobile: vp.isMobile, hasTouch: vp.hasTouch });
      const page = await ctx.newPage();
      const logs = [];
      let firstFrameAt = null;
      page.on("console", (m) => {
        const text = m.text();
        if (firstFrameAt === null && /\bfirst frame\b/.test(text)) firstFrameAt = Date.now();
        logs.push(`${m.type()}: ${text}`);
      });
      let transferBytes = 0;
      const cdp = await ctx.newCDPSession(page);
      await cdp.send("Network.enable");
      cdp.on("Network.loadingFinished", (e) => (transferBytes += e.encodedDataLength || 0));
      if (process.env.THROTTLE === "fast4g") {
        await cdp.send("Network.emulateNetworkConditions", {
          offline: false,
          latency: 20,
          downloadThroughput: 4_000_000 / 8,
          uploadThroughput: 3_000_000 / 8,
        });
      }
      page.on("pageerror", (e) => logs.push(`pageerror: ${e.message}`));
      const t0 = Date.now();
      // Rival turns play at once (`?ai=instant`), so the check never waits on pacing.
      await page.goto(`${base}?backend=${backend}${kind === "level" ? `&level=${level}` : ""}&ai=instant`);
      let started = false;
      try {
        await page.waitForFunction(() => window.__antiyoy && window.__antiyoy.started, null, { timeout: 60000 });
        started = true;
      } catch (_) {}
      const startMs = Date.now() - t0;
      await page.waitForTimeout(wait);
      const lastTarget = () => logs.filter((l) => /target: \d+x\d+ px, scale/.test(l)).pop();
      const lastLayout = () => logs.filter((l) => /hud: layout \S+ \d+x\d+/.test(l)).pop();
      const target = lastTarget();
      const layoutLine = lastLayout();
      const file = path.join(out, `${backend}-${vp.name}${kind === "title" ? "-title" : ""}.png`);
      await page.screenshot({ path: file });
      const info = await page.evaluate(async () => ({
        gpu: !!navigator.gpu,
        app: window.__antiyoy,
        sw: !!(await navigator.serviceWorker.getRegistration()),
        canvas: (() => {
          const c = document.getElementById("game");
          return c ? `${c.width}x${c.height} css ${c.clientWidth}x${c.clientHeight}` : null;
        })(),
      }));
      let targetAfterRotate = null;
      let layoutAfterRotateLine = null;
      if (kind === "level") {
        // Rotate: swap the viewport and let the game re-fit; the target must follow.
        await page.setViewportSize({ width: vp.viewport.height, height: vp.viewport.width });
        await page.waitForTimeout(1000);
        targetAfterRotate = lastTarget();
        layoutAfterRotateLine = lastLayout();
        await page.screenshot({ path: path.join(out, `${backend}-${vp.name}-rotated.png`) });
      }
      const errors = logs.filter((l) => /^(error|pageerror)/.test(l) || /panicked|ERROR/.test(l));
      errors.push(...logs.filter((l) => /unknown material/.test(l)));
      if (!started) errors.push("the game never started (window.__antiyoy.started)");
      const modelsLine = logs.find((l) => /models: \d+ glb loaded, \d+ placeholders/.test(l));
      if (!modelsLine) errors.push("no `models:` line (a .glb failed to load or the summary never fired)");
      else if (!/models: 25 glb loaded/.test(modelsLine)) errors.push(`models: expected 25 glb loaded, got: ${modelsLine}`);
      if (kind === "level") {
        const logical = (l) => {
          const m = l && l.match(/logical ([\d.]+)x([\d.]+)/);
          return m ? [Number(m[1]), Number(m[2])] : null;
        };
        const checkTarget = (label, line, w, h) => {
          const t = logical(line);
          if (!t) errors.push(`no \`target:\` line ${label}`);
          else if (Math.abs(t[0] - w) > 1 || Math.abs(t[1] - h) > 1) errors.push(`target ${label} logical ${t[0]}x${t[1]} != viewport ${w}x${h}`);
        };
        checkTarget("before rotate", target, vp.viewport.width, vp.viewport.height);
        // The render buffer must be capped (DPR cap 2): scale <= 2 and physical <= 2x logical + 1.
        for (const [label, line] of [["before rotate", target], ["after rotate", targetAfterRotate]]) {
          const m = line && line.match(/target: (\d+)x(\d+) px, scale ([\d.]+), logical ([\d.]+)x([\d.]+)/);
          if (m && (Number(m[3]) > 2 || Number(m[1]) > 2 * Number(m[4]) + 1 || Number(m[2]) > 2 * Number(m[5]) + 1)) {
            errors.push(`render buffer not capped ${label}: ${line.replace(/^.*?target: /, "")}`);
          }
        }
        checkTarget("after rotate", targetAfterRotate, vp.viewport.height, vp.viewport.width);
        // The HUD layout: the last `hud: layout <name> <w>x<h>` line must name the expected
        // layout (a missed rebuild leaves the old one last). The game logs only when the
        // layout or the safe area changes, so the size in the line can be an earlier one
        // (WebGL2 starts at 1280×720; the rotated desktop stays desktop) and is not compared.
        const checkLayout = (label, line, want) => {
          const m = line && line.match(/hud: layout (\S+) \d+x\d+/);
          if (!m) errors.push(`no \`hud: layout\` line ${label}`);
          else if (m[1] !== want) errors.push(`hud layout ${label}: ${m[1]}, expected ${want}`);
        };
        checkLayout("before rotate", layoutLine, vp.layouts[0]);
        checkLayout("after rotate", layoutAfterRotateLine, vp.layouts[1]);
      }
      const fps = logs.filter((l) => l.includes("frames:")).map((l) => l.replace(/.*frames: /, "").replace(/ color:.*/, ""));
      const adapter = logs.find((l) => l.includes("AdapterInfo"));
      const windowLog = logs.filter((l) => l.includes("window: physical")).map((l) => l.replace(/.*window: /, "").replace(/ color:.*/, ""));
      // Bevy logs with %c CSS arguments; keep the message only.
      const bare = (l, from, to = "") => l && l.replace(from, to).replace(/ color:.*/, "");
      results.push({ backend, vp: vp.name, page: kind, started, startMs, file, ...info, fps, window: windowLog, firstFrameMs: firstFrameAt === null ? null : firstFrameAt - t0, transferBytes, models: bare(modelsLine, /^.*?models: /, "models: "), target: bare(target, /^.*?target: /), targetAfterRotate: bare(targetAfterRotate, /^.*?target: /), layout: bare(layoutLine, /^.*?hud: layout /), layoutAfterRotate: bare(layoutAfterRotateLine, /^.*?hud: layout /), errors: errors.slice(0, 8), adapter: adapter && adapter.slice(0, 160) });
      await ctx.close();
    }
  }
}
await browser.close();
console.log(JSON.stringify(results, null, 2));
