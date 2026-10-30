// Headless-browser check of the web build: loads each backend at desktop and
// phone sizes, waits for the game to start, saves screenshots, and reports the
// backend actually used, console errors, the frame-rate log and service-worker
// status.
//
//   pwa/serve.sh &   # in another shell
//   PLAYWRIGHT_DIR=<dir containing node_modules/playwright> node pwa/check.mjs [outdir]
//
// Optional env: BACKENDS="webgpu webgl2", WAIT_MS, URL, THROTTLE=fast4g (CDP Fast 4G
// before navigation), VIEWPORTS="desktop phone phone-dpr3" (filter), DPR=3 (Chrome
// --force-device-scale-factor=3; runs only the phone-dpr3 viewport, whose emulated factor is 3).
// Also records firstFrameMs, transferBytes, models, target, targetAfterRotate; `errors`
// includes unknown materials, models != 25 glb loaded, target != viewport, console errors.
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
const viewports = [
  { name: "desktop", viewport: { width: 1440, height: 900 }, deviceScaleFactor: 1 },
  { name: "phone", viewport: { width: 390, height: 844 }, deviceScaleFactor: 1, isMobile: true, hasTouch: true },
];
if (process.env.DPR === "3") {
  // Chrome's forced factor (launch arg below) applies to every context, so only viewports
  // that emulate the same factor give a consistent window; the others are dropped. (Left
  // unset, Playwright emulates 1 and winit sees devicePixelRatio 1, scale 1.)
  viewports.push({ name: "phone-dpr3", viewport: { width: 390, height: 844 }, deviceScaleFactor: 3, isMobile: true, hasTouch: true });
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
for (const backend of (process.env.BACKENDS || "webgpu webgl2").split(" ")) {
  for (const vp of viewports) {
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
    await page.goto(`${base}?backend=${backend}`);
    let started = false;
    try {
      await page.waitForFunction(() => window.__antiyoy && window.__antiyoy.started, null, { timeout: 60000 });
      started = true;
    } catch (_) {}
    const startMs = Date.now() - t0;
    await page.waitForTimeout(wait);
    const lastTarget = () => logs.filter((l) => /target: \d+x\d+ px, scale/.test(l)).pop();
    const target = lastTarget();
    const file = path.join(out, `${backend}-${vp.name}.png`);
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
    // Rotate: swap the viewport and let the game re-fit; the target must follow.
    await page.setViewportSize({ width: vp.viewport.height, height: vp.viewport.width });
    await page.waitForTimeout(1000);
    const targetAfterRotate = lastTarget();
    await page.screenshot({ path: path.join(out, `${backend}-${vp.name}-rotated.png`) });
    const errors = logs.filter((l) => /^(error|pageerror)/.test(l) || /panicked|ERROR/.test(l));
    errors.push(...logs.filter((l) => /unknown material/.test(l)));
    const modelsLine = logs.find((l) => /models: \d+ glb loaded, \d+ placeholders/.test(l));
    if (!modelsLine) errors.push("no `models:` line (a .glb failed to load or the summary never fired)");
    else if (!/models: 25 glb loaded/.test(modelsLine)) errors.push(`models: expected 25 glb loaded, got: ${modelsLine}`);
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
    const fps = logs.filter((l) => l.includes("frames:")).map((l) => l.replace(/.*frames: /, "").replace(/ color:.*/, ""));
    const adapter = logs.find((l) => l.includes("AdapterInfo"));
    const windowLog = logs.filter((l) => l.includes("window: physical")).map((l) => l.replace(/.*window: /, "").replace(/ color:.*/, ""));
    // Bevy logs with %c CSS arguments; keep the message only.
    const bare = (l, from, to = "") => l && l.replace(from, to).replace(/ color:.*/, "");
    results.push({ backend, vp: vp.name, started, startMs, file, ...info, fps, window: windowLog, firstFrameMs: firstFrameAt === null ? null : firstFrameAt - t0, transferBytes, models: bare(modelsLine, /^.*?models: /, "models: "), target: bare(target, /^.*?target: /), targetAfterRotate: bare(targetAfterRotate, /^.*?target: /), errors: errors.slice(0, 8), adapter: adapter && adapter.slice(0, 160) });
    await ctx.close();
  }
}
await browser.close();
console.log(JSON.stringify(results, null, 2));
